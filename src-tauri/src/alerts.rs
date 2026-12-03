//! Decides when a limit is worth interrupting the user for.

use std::collections::HashMap;

use crate::provider::ProviderId;
use crate::settings::Settings;
use crate::snapshot::{Snapshot, Window};

/// Which limit crossed its threshold.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AlertWindow {
    Session,
    Week,
}

/// A crossing worth interrupting for, carrying values rather than sentences:
/// the wording is chosen later, in whichever language the user picked.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Alert {
    pub provider: ProviderId,
    pub window: AlertWindow,
    pub percent: f64,
    /// True when the current rate reaches the limit before the reset.
    pub will_run_out: bool,
}

/// Remembers which windows have already been announced.
///
/// Keyed by provider and window, holding the window's reset time, so a fresh
/// window is a fresh chance to warn while the current one only ever warns once.
#[derive(Default)]
pub struct Alerts {
    announced: HashMap<(ProviderId, AlertWindow), i64>,
    /// The first snapshot only records where things stand.
    primed: bool,
}

impl Alerts {
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns what to notify about, and records it as announced.
    pub fn check(&mut self, snapshot: &Snapshot, settings: &Settings) -> Vec<Alert> {
        let mut alerts = Vec::new();

        let mut candidates: Vec<(ProviderId, AlertWindow, &Window, f64)> = Vec::new();
        for provider in &snapshot.providers {
            let Some(limits) = &provider.limits else {
                continue;
            };
            if let Some(window) = &limits.session {
                candidates.push((
                    provider.id,
                    AlertWindow::Session,
                    window,
                    settings.session_alert_percent,
                ));
            }
            if let Some(window) = &limits.week_all {
                candidates.push((
                    provider.id,
                    AlertWindow::Week,
                    window,
                    settings.week_alert_percent,
                ));
            }
        }

        for (provider, which, window, threshold) in candidates {
            let key = (provider, which);
            if window.percent_used < threshold {
                // Back under the threshold, which only happens after a reset;
                // clearing here lets the next crossing be announced.
                self.announced.remove(&key);
                continue;
            }
            if self.announced.get(&key) == Some(&window.resets_at) {
                continue;
            }
            self.announced.insert(key, window.resets_at);

            // Opening the app when a limit is already passed should not fire a
            // notification for something that happened before it was running.
            if !self.primed || !settings.notifications_enabled {
                continue;
            }
            alerts.push(Alert {
                provider,
                window: which,
                percent: window.percent_used,
                will_run_out: window
                    .forecast
                    .as_ref()
                    .is_some_and(|forecast| forecast.exhausted_at.is_some()),
            });
        }

        self.primed = true;
        alerts
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::snapshot::{Limits, ProviderSnapshot};

    fn provider(id: ProviderId, session_percent: f64, resets_at: i64) -> ProviderSnapshot {
        ProviderSnapshot {
            id,
            name: id.display_name().into(),
            priced: id.priced(),
            has_data: true,
            limits: Some(Limits {
                session: Some(Window {
                    percent_used: session_percent,
                    resets_at,
                    reset_unparsed: None,
                    window_seconds: None,
                    forecast: None,
                }),
                ..Default::default()
            }),
            limits_read_at: None,
            limits_stale: false,
            limits_error: None,
            can_retry: false,
            today: Default::default(),
            days: Vec::new(),
            avg_7d: 0.0,
            today_vs_avg: None,
            by_model: Vec::new(),
            by_project: Vec::new(),
            current_session: None,
            cache_hit_rate: 0.0,
            has_estimated_pricing: false,
        }
    }

    fn snapshot(session_percent: f64, resets_at: i64) -> Snapshot {
        Snapshot {
            providers: vec![provider(ProviderId::Claude, session_percent, resets_at)],
            ..Default::default()
        }
    }

    /// Each provider has its own allowance, so each crossing is its own news.
    #[test]
    fn providers_are_announced_separately() {
        let both = |claude: f64, codex: f64| Snapshot {
            providers: vec![
                provider(ProviderId::Claude, claude, 1000),
                provider(ProviderId::Codex, codex, 1000),
            ],
            ..Default::default()
        };
        let mut alerts = Alerts::new();
        alerts.check(&both(10.0, 10.0), &settings());

        let first = alerts.check(&both(85.0, 10.0), &settings());
        assert_eq!(first.len(), 1);
        assert_eq!(first[0].provider, ProviderId::Claude);

        let second = alerts.check(&both(85.0, 90.0), &settings());
        assert_eq!(second.len(), 1);
        assert_eq!(second[0].provider, ProviderId::Codex);
    }

    fn settings() -> Settings {
        Settings::default()
    }

    /// The first snapshot establishes where things stand. Firing on it would
    /// mean a notification every time the app starts while already over.
    #[test]
    fn the_first_snapshot_never_notifies() {
        let mut alerts = Alerts::new();
        assert!(alerts.check(&snapshot(95.0, 1000), &settings()).is_empty());
    }

    #[test]
    fn crossing_the_threshold_notifies_once() {
        let mut alerts = Alerts::new();
        alerts.check(&snapshot(10.0, 1000), &settings());

        assert_eq!(alerts.check(&snapshot(85.0, 1000), &settings()).len(), 1);
        assert!(alerts.check(&snapshot(86.0, 1000), &settings()).is_empty());
        assert!(alerts.check(&snapshot(99.0, 1000), &settings()).is_empty());
    }

    #[test]
    fn staying_below_the_threshold_notifies_nothing() {
        let mut alerts = Alerts::new();
        alerts.check(&snapshot(10.0, 1000), &settings());
        assert!(alerts.check(&snapshot(79.0, 1000), &settings()).is_empty());
    }

    /// A new window is a new chance to warn.
    #[test]
    fn the_next_window_can_notify_again() {
        let mut alerts = Alerts::new();
        alerts.check(&snapshot(10.0, 1000), &settings());
        assert_eq!(alerts.check(&snapshot(85.0, 1000), &settings()).len(), 1);

        // Reset: the window rolls over and usage starts again.
        alerts.check(&snapshot(5.0, 2000), &settings());
        assert_eq!(alerts.check(&snapshot(85.0, 2000), &settings()).len(), 1);
    }

    #[test]
    fn notifications_can_be_turned_off() {
        let quiet = Settings {
            notifications_enabled: false,
            ..Default::default()
        };
        let mut alerts = Alerts::new();
        alerts.check(&snapshot(10.0, 1000), &quiet);
        assert!(alerts.check(&snapshot(85.0, 1000), &quiet).is_empty());
    }

    #[test]
    fn a_custom_threshold_is_respected() {
        let eager = Settings {
            session_alert_percent: 40.0,
            ..Default::default()
        };
        let mut alerts = Alerts::new();
        alerts.check(&snapshot(10.0, 1000), &eager);
        assert_eq!(alerts.check(&snapshot(45.0, 1000), &eager).len(), 1);
    }

    #[test]
    fn no_limits_means_nothing_to_announce() {
        let mut alerts = Alerts::new();
        alerts.check(&snapshot(10.0, 1000), &settings());
        assert!(alerts.check(&Snapshot::default(), &settings()).is_empty());
    }
}
