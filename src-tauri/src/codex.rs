//! Reads Codex rollout files: token usage and the rate limits Codex records
//! alongside it.
//!
//! `$CODEX_HOME/sessions/YYYY/MM/DD/rollout-*.jsonl`, one file per thread. The
//! first line is `session_meta` (carries `cwd`), `turn_context` lines carry the
//! model, and after every model response Codex writes an `event_msg` of type
//! `token_count` holding the thread's running total, the response's own usage,
//! and the account's rate-limit windows as the server last reported them.
//!
//! Field semantics differ from Claude's: `input_tokens` already includes
//! `cached_input_tokens`, and `output_tokens` already includes
//! `reasoning_output_tokens` (input + output = total in every event measured).
//!
//! `~/.codex/auth.json` sits next to these files and holds account tokens. It is
//! never opened; this module reads `sessions/` only.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::pricing::{self, TokenCounts};
use crate::snapshot::{Limits, Window};
use crate::tail::TailReader;
use crate::transcript::{parse_rfc3339, project_name, UsageRecord};

/// `$CODEX_HOME/sessions`, defaulting to `~/.codex/sessions`.
pub fn default_sessions_dir() -> Option<PathBuf> {
    if let Some(home) = std::env::var_os("CODEX_HOME").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(home).join("sessions"));
    }
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)?;
    Some(home.join(".codex").join("sessions"))
}

/// Windows up to a day long are the short "session" allowance; anything longer
/// is the weekly one. Codex has reported a 300-minute and a 10080-minute window,
/// and on some plans only the weekly one, in the `primary` slot — so slots are
/// assigned by length, never by position.
const SESSION_WINDOW_MAX_MINUTES: i64 = 24 * 60;

/// The rate-limit block of the most recent `token_count` event.
#[derive(Debug, Clone, PartialEq)]
pub struct RateLimitReading {
    /// Unix seconds of the event that carried it.
    pub read_at: i64,
    windows: Vec<RawWindow>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct RawWindow {
    used_percent: f64,
    window_minutes: i64,
    resets_at: i64,
}

impl RateLimitReading {
    /// The reading as of `now`. A window whose reset has passed is reported
    /// empty with an unknown reset: Codex only rewrites these figures when it
    /// runs, so after a quiet stretch the last reading describes a window that
    /// no longer exists.
    pub fn limits(&self, now: i64) -> Limits {
        let mut limits = Limits::default();
        for raw in &self.windows {
            let expired = raw.resets_at > 0 && raw.resets_at <= now;
            let window = Window {
                percent_used: if expired { 0.0 } else { raw.used_percent },
                resets_at: if expired { 0 } else { raw.resets_at },
                reset_unparsed: None,
                window_seconds: Some(raw.window_minutes * 60),
                forecast: None,
            };
            let slot = if raw.window_minutes <= SESSION_WINDOW_MAX_MINUTES {
                &mut limits.session
            } else {
                &mut limits.week_all
            };
            if slot.is_none() {
                *slot = Some(window);
            }
        }
        limits
    }
}

/// What has been learned from the lines of one file read so far.
#[derive(Debug, Default)]
struct FileState {
    session_id: String,
    project: String,
    model: String,
}

pub struct CodexScanner {
    root: PathBuf,
    tail: TailReader,
    files: HashMap<PathBuf, FileState>,
    /// `session:running total` of every event counted. The running total only
    /// grows within a thread, so the pair names one response; an event that
    /// repeats the previous total (measured: 20 of 1159) carries no new usage,
    /// and a file read again from the start produces no second count.
    seen: HashSet<String>,
    records: Vec<UsageRecord>,
    limits: Option<RateLimitReading>,
    malformed_lines: usize,
}

impl CodexScanner {
    pub fn new(root: PathBuf) -> Self {
        Self {
            root,
            tail: TailReader::new(),
            files: HashMap::new(),
            seen: HashSet::new(),
            records: Vec::new(),
            limits: None,
            malformed_lines: 0,
        }
    }

    pub fn has_data(&self) -> bool {
        !self.tail.is_empty()
    }

    pub fn records(&self) -> &[UsageRecord] {
        &self.records
    }

    pub fn rate_limits(&self) -> Option<&RateLimitReading> {
        self.limits.as_ref()
    }

    pub fn malformed_lines(&self) -> usize {
        self.malformed_lines
    }

    pub fn scan(&mut self) {
        let pass = self.tail.read(&self.root);
        for path in &pass.removed {
            self.files.remove(path);
        }
        for chunk in pass.chunks {
            let state = self.files.entry(chunk.path.clone()).or_default();
            if chunk.restarted {
                *state = FileState::default();
            }
            read_lines(
                &chunk.text,
                &chunk.path,
                state,
                &mut self.seen,
                &mut self.records,
                &mut self.limits,
                &mut self.malformed_lines,
            );
        }
    }

    /// Same contract as the Claude scanner: old records go, their keys stay.
    pub fn prune_before(&mut self, cutoff: i64) {
        self.records
            .retain(|record| record.timestamp == 0 || record.timestamp >= cutoff);
    }
}

/// Walks `root` once. For tests and the live-directory measurement.
pub fn scan_dir(root: &Path) -> CodexScanner {
    let mut scanner = CodexScanner::new(root.to_path_buf());
    scanner.scan();
    scanner
}

fn read_lines(
    text: &str,
    path: &Path,
    state: &mut FileState,
    seen: &mut HashSet<String>,
    records: &mut Vec<UsageRecord>,
    limits: &mut Option<RateLimitReading>,
    malformed: &mut usize,
) {
    for line in text.lines() {
        // Only three kinds of line matter. Response items carry the
        // conversation itself and make up most of the bytes; filtering on the
        // raw text keeps them away from the parser.
        let kind = if line.contains(r#""type":"token_count""#) {
            Kind::TokenCount
        } else if line.contains(r#""type":"turn_context""#) {
            Kind::TurnContext
        } else if line.contains(r#""type":"session_meta""#) {
            Kind::SessionMeta
        } else {
            continue;
        };

        let parsed: Line = match serde_json::from_str(line) {
            Ok(value) => value,
            Err(_) => {
                *malformed += 1;
                continue;
            }
        };
        let Some(payload) = parsed.payload else {
            continue;
        };

        match kind {
            Kind::SessionMeta if parsed.kind.as_deref() == Some("session_meta") => {
                if let Some(id) = payload.id {
                    state.session_id = id;
                }
                if let Some(cwd) = payload.cwd.as_deref() {
                    state.project = project_name(cwd);
                }
            }
            Kind::TurnContext if parsed.kind.as_deref() == Some("turn_context") => {
                if let Some(model) = payload.model {
                    state.model = model;
                }
            }
            Kind::TokenCount if payload.kind.as_deref() == Some("token_count") => {
                let timestamp = parsed
                    .timestamp
                    .as_deref()
                    .and_then(parse_rfc3339)
                    .unwrap_or(0);
                if let Some(reading) = payload
                    .rate_limits
                    .as_ref()
                    .and_then(|r| r.reading(timestamp))
                {
                    let newer = limits
                        .as_ref()
                        .is_none_or(|held| reading.read_at >= held.read_at);
                    if newer {
                        *limits = Some(reading);
                    }
                }
                if let Some(info) = payload.info {
                    count(info, timestamp, path, state, seen, records);
                }
            }
            _ => {}
        }
    }
}

fn count(
    info: Info,
    timestamp: i64,
    path: &Path,
    state: &FileState,
    seen: &mut HashSet<String>,
    records: &mut Vec<UsageRecord>,
) {
    let (Some(total), Some(last)) = (info.total_token_usage, info.last_token_usage) else {
        return;
    };
    if last.total_tokens == 0 {
        return;
    }
    // A file without session_meta still needs a key that is its own.
    let session = if state.session_id.is_empty() {
        path.to_string_lossy().into_owned()
    } else {
        state.session_id.clone()
    };
    if !seen.insert(format!("{session}:{}", total.total_tokens)) {
        return;
    }

    let model = pricing::normalize_model_id(&state.model).unwrap_or_default();
    records.push(UsageRecord {
        timestamp,
        model,
        tokens: last.token_counts(),
        // No price table for these models; see `ProviderId::priced`.
        cost_usd: 0.0,
        exact_pricing: true,
        project: state.project.clone(),
        session_id: session,
    });
}

enum Kind {
    SessionMeta,
    TurnContext,
    TokenCount,
}

#[derive(Deserialize)]
struct Line {
    timestamp: Option<String>,
    #[serde(rename = "type")]
    kind: Option<String>,
    payload: Option<Payload>,
}

/// Union of the three payload shapes; each kind fills in its own fields.
#[derive(Deserialize)]
struct Payload {
    #[serde(rename = "type")]
    kind: Option<String>,
    id: Option<String>,
    cwd: Option<String>,
    model: Option<String>,
    info: Option<Info>,
    rate_limits: Option<RateLimits>,
}

#[derive(Deserialize)]
struct Info {
    total_token_usage: Option<Usage>,
    last_token_usage: Option<Usage>,
}

#[derive(Deserialize)]
struct Usage {
    #[serde(default)]
    input_tokens: u64,
    #[serde(default)]
    cached_input_tokens: u64,
    #[serde(default)]
    cache_write_input_tokens: u64,
    #[serde(default)]
    output_tokens: u64,
    #[serde(default)]
    total_tokens: u64,
}

impl Usage {
    fn token_counts(&self) -> TokenCounts {
        // Some events carry only `total_tokens`, every part zero (measured: 19
        // events, 0.55% of all tokens). Dropping them makes the counted
        // responses fall short of Codex's own running total, so the total is
        // kept, as uncached input since the split is unknown.
        if self.input_tokens == 0 && self.output_tokens == 0 {
            return TokenCounts {
                input: self.total_tokens,
                ..Default::default()
            };
        }
        // `input_tokens` includes the cached part. Cache writes have been zero
        // in every event seen so far; they are assumed to be included the same
        // way, which is unverified.
        let fresh = self
            .input_tokens
            .saturating_sub(self.cached_input_tokens)
            .saturating_sub(self.cache_write_input_tokens);
        TokenCounts {
            input: fresh,
            output: self.output_tokens,
            cache_read: self.cached_input_tokens,
            cache_write_5m: self.cache_write_input_tokens,
            cache_write_1h: 0,
        }
    }
}

#[derive(Deserialize)]
struct RateLimits {
    primary: Option<RateWindow>,
    secondary: Option<RateWindow>,
}

#[derive(Deserialize)]
struct RateWindow {
    used_percent: Option<f64>,
    window_minutes: Option<i64>,
    resets_at: Option<i64>,
}

impl RateLimits {
    /// None when neither slot holds a window, as in the `premium` blocks Codex
    /// also writes: an empty reading must not replace a real one.
    fn reading(&self, read_at: i64) -> Option<RateLimitReading> {
        let windows: Vec<RawWindow> = [&self.primary, &self.secondary]
            .into_iter()
            .flatten()
            .filter_map(|w| {
                Some(RawWindow {
                    used_percent: w.used_percent?,
                    window_minutes: w.window_minutes?,
                    resets_at: w.resets_at.unwrap_or(0),
                })
            })
            .collect();
        (!windows.is_empty()).then_some(RateLimitReading { read_at, windows })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    const FIXTURE: &str = include_str!("../tests/fixtures/codex-rollout.jsonl");

    fn scan_text(text: &str) -> CodexScanner {
        let dir = tempfile::tempdir().expect("tempdir");
        let day = dir.path().join("2026").join("12").join("01");
        fs::create_dir_all(&day).expect("mkdir");
        fs::write(day.join("rollout-a.jsonl"), text).expect("write");
        scan_dir(dir.path())
    }

    #[test]
    fn reads_each_response_once_with_model_and_project() {
        let scanner = scan_text(FIXTURE);
        let records = scanner.records();
        // Four token_count events with info: one repeats the previous total.
        assert_eq!(records.len(), 3);
        assert!(records.iter().all(|r| r.model == "gpt-6-astra"));
        assert!(records.iter().all(|r| r.project == "demo-app"));
        assert!(records.iter().all(|r| r.session_id == "thread-1"));
        assert!(records.iter().all(|r| r.cost_usd == 0.0));
    }

    /// The defining arithmetic: per-response usage must add up to the
    /// thread's own running total, or tokens are being lost or doubled.
    #[test]
    fn counted_responses_add_up_to_the_running_total() {
        let scanner = scan_text(FIXTURE);
        let sum: u64 = scanner
            .records()
            .iter()
            .map(|r| r.tokens.input + r.tokens.cache_read + r.tokens.output)
            .sum();
        assert_eq!(sum, 61_100);
    }

    #[test]
    fn cached_input_is_split_out_of_input() {
        let scanner = scan_text(FIXTURE);
        let first = &scanner.records()[0];
        assert_eq!(first.tokens.input, 20_000 - 12_000);
        assert_eq!(first.tokens.cache_read, 12_000);
        assert_eq!(first.tokens.output, 300);
    }

    #[test]
    fn an_event_with_only_a_total_still_counts() {
        let line = r#"{"timestamp":"2026-12-01T10:00:00Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":0,"cached_input_tokens":0,"output_tokens":0,"total_tokens":6428},"last_token_usage":{"input_tokens":0,"cached_input_tokens":0,"output_tokens":0,"total_tokens":6428}},"rate_limits":null}}"#;
        let scanner = scan_text(line);
        assert_eq!(scanner.records()[0].tokens.total(), 6_428);
    }

    #[test]
    fn a_model_change_mid_thread_is_followed() {
        let text = FIXTURE.replacen(r#""model":"gpt-6-astra""#, r#""model":"gpt-5.6-sol""#, 1);
        let scanner = scan_text(&text);
        assert_eq!(scanner.records()[0].model, "gpt-5.6-sol");
    }

    #[test]
    fn the_latest_rate_limits_win() {
        let scanner = scan_text(FIXTURE);
        let reading = scanner.rate_limits().expect("limits");
        let limits = reading.limits(reading.read_at);
        let session = limits.session.expect("session");
        let week = limits.week_all.expect("week");
        assert_eq!(session.percent_used, 41.0);
        assert_eq!(session.window_seconds, Some(300 * 60));
        assert_eq!(week.percent_used, 22.0);
        assert_eq!(week.window_seconds, Some(10080 * 60));
    }

    /// Some plans report only the weekly window, and put it in `primary`.
    #[test]
    fn a_lone_weekly_window_is_not_mistaken_for_the_session() {
        let line = r#"{"timestamp":"2026-12-01T10:00:00Z","type":"event_msg","payload":{"type":"token_count","info":null,"rate_limits":{"limit_id":"codex","primary":{"used_percent":64.0,"window_minutes":10080,"resets_at":1796655737},"secondary":null}}}"#;
        let scanner = scan_text(line);
        let limits = scanner.rate_limits().expect("limits").limits(0);
        assert!(limits.session.is_none());
        assert_eq!(limits.week_all.expect("week").percent_used, 64.0);
    }

    #[test]
    fn an_empty_limit_block_does_not_replace_a_real_one() {
        let empty = r#"{"timestamp":"2026-12-01T23:00:00Z","type":"event_msg","payload":{"type":"token_count","info":null,"rate_limits":{"limit_id":"premium","primary":null,"secondary":null}}}"#;
        let scanner = scan_text(&format!("{FIXTURE}\n{empty}\n"));
        assert!(scanner.rate_limits().is_some());
    }

    #[test]
    fn a_window_past_its_reset_reads_as_empty() {
        let scanner = scan_text(FIXTURE);
        let limits = scanner.rate_limits().expect("limits").limits(i64::MAX);
        let session = limits.session.expect("session");
        assert_eq!(session.percent_used, 0.0);
        assert_eq!(session.resets_at, 0);
    }

    #[test]
    fn a_file_read_again_from_the_start_is_not_counted_twice() {
        let dir = tempfile::tempdir().expect("tempdir");
        let file = dir.path().join("rollout-a.jsonl");
        fs::write(&file, FIXTURE).expect("write");
        let mut scanner = CodexScanner::new(dir.path().to_path_buf());
        scanner.scan();
        assert_eq!(scanner.records().len(), 3);

        // Rewritten shorter: the cursor restarts and re-reads known events.
        let first_lines: String = FIXTURE.lines().take(4).collect::<Vec<_>>().join("\n");
        fs::write(&file, first_lines).expect("rewrite");
        scanner.scan();
        assert_eq!(scanner.records().len(), 3);
    }

    #[test]
    fn conversation_lines_are_never_parsed() {
        let content = r#"{"timestamp":"2026-12-01T10:00:00Z","type":"response_item","payload":{"type":"message","content":"broken {"}}"#;
        let scanner = scan_text(&format!("{content}\n{FIXTURE}"));
        assert_eq!(scanner.malformed_lines(), 0);
        assert_eq!(scanner.records().len(), 3);
    }

    /// Runs against the developer's own Codex sessions. Invoke with
    /// `cargo test -- --ignored real_codex_directory --nocapture`.
    #[test]
    #[ignore = "reads the live ~/.codex/sessions directory"]
    fn real_codex_directory_scans_within_the_refresh_interval() {
        let root = default_sessions_dir().expect("home");
        assert!(root.exists(), "{} does not exist", root.display());

        let started = std::time::Instant::now();
        let scanner = scan_dir(&root);
        let elapsed = started.elapsed();

        let tokens: u64 = scanner.records().iter().map(|r| r.tokens.total()).sum();
        println!(
            "files={} records={} malformed={} tokens={} limits={:?} elapsed={:?}",
            scanner.tail.file_count(),
            scanner.records().len(),
            scanner.malformed_lines(),
            tokens,
            scanner.rate_limits().map(|r| r.read_at),
            elapsed
        );
        assert!(!scanner.records().is_empty());
        assert!(elapsed < std::time::Duration::from_secs(1));
    }
}
