//! Runs every source on its own cadence and assembles the snapshot.

use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;

use chrono::Local;

use crate::aggregate::{self, Measure};
use crate::codex::CodexScanner;
use crate::forecast;
use crate::provider::ProviderId;
use crate::settings::Settings;
use crate::snapshot::{Limits, LimitsError, ProviderSnapshot, Snapshot};
use crate::transcript::Scanner;
use crate::usage_cli::LimitsSource;

/// How much history is kept in memory. Wider than the chart so the seven-day
/// average survives a run that spans midnight.
const RETAIN_DAYS: i64 = 32;

/// Codex writes its limits only when it runs, so a reading this old just means
/// Codex has been idle. It is marked rather than hidden: the figure still holds
/// until the window resets, which `RateLimitReading::limits` accounts for.
const CODEX_STALE_SECONDS: i64 = 15 * 60;

/// Holds every source. Each is locked separately so a `/usage` poll, which
/// takes about three seconds, never blocks a transcript refresh.
pub struct Collector {
    pub transcripts: Mutex<Scanner>,
    pub limits: Mutex<LimitsSource>,
    pub codex: Mutex<CodexScanner>,
}

/// Limits as one provider reports them, before they are put in a snapshot.
struct LimitsView {
    limits: Option<Limits>,
    read_at: Option<i64>,
    stale: bool,
    error: Option<LimitsError>,
    can_retry: bool,
}

impl Collector {
    pub fn new(settings: &Settings) -> Self {
        let root = crate::transcript::default_projects_dir().unwrap_or_default();
        let codex_root = crate::codex::default_sessions_dir().unwrap_or_default();
        let mut limits = LimitsSource::new(Duration::from_secs(settings.usage_interval_seconds));
        limits.set_claude_path(settings.claude_path.as_deref().map(PathBuf::from));
        Self {
            transcripts: Mutex::new(Scanner::new(root)),
            limits: Mutex::new(limits),
            codex: Mutex::new(CodexScanner::new(codex_root)),
        }
    }

    /// Reads whatever has been appended since the last pass, for every
    /// provider that is shown somewhere.
    pub fn refresh_transcripts(&self, settings: &Settings, now: i64) {
        let cutoff = now - RETAIN_DAYS * 24 * 60 * 60;
        for id in settings.active_providers() {
            match id {
                ProviderId::Claude => {
                    let mut scanner = self.transcripts.lock().expect("scanner lock");
                    scanner.scan();
                    scanner.prune_before(cutoff);
                }
                ProviderId::Codex => {
                    let mut scanner = self.codex.lock().expect("codex lock");
                    scanner.scan();
                    scanner.prune_before(cutoff);
                }
            }
        }
    }

    /// Runs the usage command. Returns how long to wait before the next call,
    /// which widens while the command keeps failing.
    pub fn refresh_limits(&self, now: i64) -> Duration {
        let mut limits = self.limits.lock().expect("limits lock");
        limits.refresh(now);
        limits.next_interval()
    }

    /// Builds the value the frontend renders.
    ///
    /// Each source is read under its own short lock and released before the
    /// next, so assembling a snapshot cannot stall either poll.
    pub fn snapshot(&self, settings: &Settings, now: i64) -> Snapshot {
        let providers = settings
            .active_providers()
            .into_iter()
            .map(|id| match id {
                ProviderId::Claude => self.claude(settings, now),
                ProviderId::Codex => self.codex(now),
            })
            .collect();
        Snapshot {
            providers,
            scanned_at: now,
        }
    }

    fn claude(&self, settings: &Settings, now: i64) -> ProviderSnapshot {
        let (aggregates, has_data) = {
            let scanner = self.transcripts.lock().expect("scanner lock");
            (
                aggregate::aggregate(scanner.records(), now, Measure::Cost),
                scanner.has_data(),
            )
        };

        let view = if settings.usage_enabled {
            let source = self.limits.lock().expect("limits lock");
            let read_at = source.read_at();
            LimitsView {
                limits: source.limits().cloned(),
                read_at,
                // Two missed polls means something is wrong, not just slow.
                stale: read_at
                    .is_some_and(|at| now - at > 2 * settings.usage_interval_seconds as i64),
                error: source.error().cloned(),
                can_retry: true,
            }
        } else {
            // Turned off, so there is nothing to report and nothing broken.
            LimitsView {
                limits: None,
                read_at: None,
                stale: false,
                error: None,
                can_retry: false,
            }
        };

        assemble(ProviderId::Claude, aggregates, has_data, view, now)
    }

    fn codex(&self, now: i64) -> ProviderSnapshot {
        let scanner = self.codex.lock().expect("codex lock");
        let aggregates = aggregate::aggregate(scanner.records(), now, Measure::Tokens);
        let reading = scanner.rate_limits();
        let view = LimitsView {
            limits: reading.map(|r| r.limits(now)),
            read_at: reading.map(|r| r.read_at),
            stale: reading.is_some_and(|r| now - r.read_at > CODEX_STALE_SECONDS),
            error: None,
            can_retry: false,
        };
        let has_data = scanner.has_data();
        drop(scanner);

        assemble(ProviderId::Codex, aggregates, has_data, view, now)
    }
}

fn assemble(
    id: ProviderId,
    aggregates: aggregate::Aggregates,
    has_data: bool,
    view: LimitsView,
    now: i64,
) -> ProviderSnapshot {
    let limits = view.limits.map(|mut limits| {
        forecast::apply(&mut limits, now);
        limits
    });
    ProviderSnapshot {
        id,
        name: id.display_name().to_string(),
        priced: id.priced(),
        has_data,
        limits,
        limits_read_at: view.read_at,
        limits_stale: view.stale,
        limits_error: view.error,
        can_retry: view.can_retry,
        today: aggregates.today,
        days: aggregates.days,
        avg_7d: aggregates.avg_7d,
        today_vs_avg: aggregates.today_vs_avg,
        by_model: aggregates.by_model,
        by_project: aggregates.by_project,
        current_session: aggregates.current_session,
        cache_hit_rate: aggregates.cache_hit_rate,
        has_estimated_pricing: aggregates.has_estimated_pricing,
    }
}

pub fn now() -> i64 {
    Local::now().timestamp()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::usage_cli::UsageError;

    const REPORT: &str = "Current session: 41% used · resets Sep 10, 2:40pm (Asia/Ho_Chi_Minh)";

    fn collector() -> Collector {
        Collector::new(&Settings::default())
    }

    fn records_of(collector: &Collector, id: ProviderId) -> Vec<crate::transcript::UsageRecord> {
        match id {
            ProviderId::Claude => collector.transcripts.lock().unwrap().records().to_vec(),
            ProviderId::Codex => collector.codex.lock().unwrap().records().to_vec(),
        }
    }

    fn claude(snapshot: &Snapshot) -> &ProviderSnapshot {
        snapshot.provider(ProviderId::Claude).expect("claude")
    }

    #[test]
    fn a_snapshot_without_either_source_is_still_well_formed() {
        let snapshot = collector().snapshot(&Settings::default(), now());
        assert_eq!(snapshot.providers.len(), ProviderId::ALL.len());
        for provider in &snapshot.providers {
            assert_eq!(provider.days.len(), aggregate::CHART_DAYS as usize);
            assert!(provider.cache_hit_rate.is_finite());
        }
        assert!(claude(&snapshot).limits.is_none());
    }

    #[test]
    fn limits_carry_a_forecast_once_they_are_read() {
        let collector = collector();
        // A window half spent, half gone.
        let now = now();
        let report = format!(
            "Current session: 50% used · resets {}",
            reset_text(now + forecast::SESSION_WINDOW / 2)
        );
        collector.limits.lock().unwrap().apply(Ok(report), now);

        let snapshot = collector.snapshot(&Settings::default(), now);
        let session = claude(&snapshot)
            .limits
            .clone()
            .expect("limits")
            .session
            .expect("session");
        assert!(session.forecast.is_some());
    }

    /// Turning the source off must hide it rather than show it as broken.
    #[test]
    fn a_disabled_usage_source_reports_neither_limits_nor_an_error() {
        let collector = collector();
        collector
            .limits
            .lock()
            .unwrap()
            .apply(Err(UsageError::NotFound), now());

        let settings = Settings {
            usage_enabled: false,
            ..Default::default()
        };
        let snapshot = collector.snapshot(&settings, now());
        assert!(claude(&snapshot).limits.is_none());
        assert!(claude(&snapshot).limits_error.is_none());
    }

    /// A broken usage command must not stop the cost figures.
    #[test]
    fn a_failing_usage_source_leaves_the_transcript_figures_intact() {
        let collector = collector();
        collector
            .limits
            .lock()
            .unwrap()
            .apply(Err(UsageError::NotFound), now());

        let snapshot = collector.snapshot(&Settings::default(), now());
        assert!(claude(&snapshot).limits_error.is_some());
        assert_eq!(claude(&snapshot).days.len(), aggregate::CHART_DAYS as usize);
    }

    #[test]
    fn a_stale_reading_is_stamped_with_when_it_was_taken() {
        let collector = collector();
        let taken_at = now() - 600;
        collector
            .limits
            .lock()
            .unwrap()
            .apply(Ok(REPORT.to_string()), taken_at);

        let snapshot = collector.snapshot(&Settings::default(), now());
        assert_eq!(claude(&snapshot).limits_read_at, Some(taken_at));
        // Ten minutes is past two polls at the default three-minute interval.
        assert!(claude(&snapshot).limits_stale);
    }

    #[test]
    fn a_reading_within_two_polls_is_current() {
        let collector = collector();
        let settings = Settings::default();
        let taken_at = now() - 2 * settings.usage_interval_seconds as i64 + 5;
        collector
            .limits
            .lock()
            .unwrap()
            .apply(Ok(REPORT.to_string()), taken_at);

        assert!(!claude(&collector.snapshot(&settings, now())).limits_stale);
    }

    /// A provider shown nowhere is neither read nor reported.
    #[test]
    fn only_providers_shown_somewhere_are_in_the_snapshot() {
        let settings = Settings {
            widget_providers: vec![ProviderId::Codex],
            tray_providers: vec![],
            ..Default::default()
        };
        let snapshot = collector().snapshot(&settings, now());
        let ids: Vec<_> = snapshot.providers.iter().map(|p| p.id).collect();
        assert_eq!(ids, vec![ProviderId::Codex]);
    }

    #[test]
    fn codex_figures_are_tokens_and_its_limits_come_from_its_files() {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::write(
            dir.path().join("rollout-a.jsonl"),
            include_str!("../tests/fixtures/codex-rollout.jsonl"),
        )
        .expect("write");
        let collector = Collector {
            codex: Mutex::new(CodexScanner::new(dir.path().to_path_buf())),
            ..collector()
        };
        let settings = Settings {
            widget_providers: vec![ProviderId::Codex],
            tray_providers: vec![],
            ..Default::default()
        };
        collector.refresh_transcripts(&settings, now());
        assert_eq!(records_of(&collector, ProviderId::Codex).len(), 3);

        // The fixture's reading is from 2026-12-01; read just after it.
        let read_at = collector
            .codex
            .lock()
            .unwrap()
            .rate_limits()
            .unwrap()
            .read_at;
        let snapshot = collector.snapshot(&settings, read_at + 60);
        let codex = snapshot.provider(ProviderId::Codex).expect("codex");
        assert!(!codex.priced);
        assert!(!codex.can_retry);
        assert!(codex.has_data);
        let limits = codex.limits.as_ref().expect("limits");
        assert_eq!(limits.session.as_ref().unwrap().percent_used, 41.0);
        assert!(!codex.limits_stale);
        assert!(collector.snapshot(&settings, read_at + 3600).providers[0].limits_stale);
    }

    fn reset_text(timestamp: i64) -> String {
        use chrono::TimeZone;
        Local
            .timestamp_opt(timestamp, 0)
            .single()
            .expect("local")
            .format("%b %-d, %-I:%M%P")
            .to_string()
    }
}
