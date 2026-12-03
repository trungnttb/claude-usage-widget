//! The single struct the frontend renders. Changing anything here means
//! changing the frontend in the same commit.

use serde::{Deserialize, Serialize};

use crate::provider::ProviderId;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    /// Every provider shown anywhere — widget or tray — in `ProviderId::ALL`
    /// order. Which of them the widget draws is the widget's own setting.
    pub providers: Vec<ProviderSnapshot>,
    pub scanned_at: i64,
}

impl Snapshot {
    pub fn provider(&self, id: ProviderId) -> Option<&ProviderSnapshot> {
        self.providers.iter().find(|provider| provider.id == id)
    }
}

/// Everything known about one provider.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderSnapshot {
    pub id: ProviderId,
    /// Product name, identical in every language.
    pub name: String,
    /// False when there is no price table: figures are then tokens, and
    /// `avg_7d` and the day bars are measured in tokens rather than dollars.
    pub priced: bool,
    /// False until the provider's data directory has been found and read.
    pub has_data: bool,

    /// None until limits have been read at least once.
    pub limits: Option<Limits>,
    /// Unix seconds the limits describe, so the UI can mark an old reading
    /// instead of showing it as current.
    pub limits_read_at: Option<i64>,
    /// The reading is older than this provider's source is expected to be.
    pub limits_stale: bool,
    pub limits_error: Option<LimitsError>,
    /// Whether limits can be re-read on demand. Claude's come from a command
    /// the app runs; Codex's are whatever Codex last wrote.
    pub can_retry: bool,

    pub today: DayTotals,
    /// Most recent 14 days, oldest first.
    pub days: Vec<DayTotals>,
    /// Mean of the seven days before today, ignoring days with no usage, in
    /// dollars when `priced`, otherwise in tokens.
    pub avg_7d: f64,
    /// Today as a multiple of `avg_7d`. None when there is no average to
    /// compare against.
    pub today_vs_avg: Option<f64>,

    pub by_model: Vec<ModelTotals>,
    pub by_project: Vec<ProjectTotals>,
    pub current_session: Option<SessionTotals>,
    pub cache_hit_rate: f64,

    /// True when at least one record used a model absent from the price table.
    pub has_estimated_pricing: bool,
}

/// Why the limits could not be read.
///
/// A code rather than a sentence: the wording belongs to whichever language
/// the user picked, and that choice lives in the frontend.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum LimitsErrorCode {
    /// The command ran and reported success, but printed a cost summary in
    /// place of the limits — nobody is signed in, or there is no subscription.
    NotLoggedIn,
    /// It ran, but no line matched. Most likely the report was reworded.
    ReportChanged,
    CommandNotFound,
    TimedOut,
    CommandFailed,
    UnreadableOutput,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LimitsError {
    pub code: LimitsErrorCode,
    /// Raw text from the command, shown under the message as supporting
    /// evidence. Never translated — it is quoting another program.
    pub detail: Option<String>,
}

impl LimitsError {
    pub fn new(code: LimitsErrorCode) -> Self {
        Self { code, detail: None }
    }

    pub fn with_detail(code: LimitsErrorCode, detail: impl Into<String>) -> Self {
        Self {
            code,
            detail: Some(detail.into()),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Limits {
    pub session: Option<Window>,
    pub week_all: Option<Window>,
    /// Per-model weekly limit. The model name varies, so it is carried as text.
    pub week_model: Option<NamedWindow>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Window {
    pub percent_used: f64,
    /// Unix seconds; 0 when unknown.
    pub resets_at: i64,
    /// Original CLI reset text when no unambiguous timestamp could be parsed.
    #[serde(default)]
    pub reset_unparsed: Option<String>,
    /// Length of the allowance. None when the source does not say, and the
    /// usual length for that kind of window is assumed.
    pub window_seconds: Option<i64>,
    pub forecast: Option<Forecast>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NamedWindow {
    pub model_name: String,
    #[serde(flatten)]
    pub window: Window,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Forecast {
    /// Percent the current rate reaches by reset time.
    pub projected_percent: f64,
    /// Unix seconds at which 100% is reached, when that happens before reset.
    pub exhausted_at: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DayTotals {
    /// Local date as YYYY-MM-DD.
    pub date: String,
    pub cost_usd: f64,
    pub tokens: TokenTotals,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TokenTotals {
    /// Input not served from cache.
    pub input: u64,
    pub output: u64,
    pub cache_read: u64,
    pub cache_write: u64,
    /// Sum of the four above.
    pub total: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelTotals {
    pub model: String,
    pub cost_usd: f64,
    pub tokens: TokenTotals,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectTotals {
    pub project: String,
    pub cost_usd: f64,
    pub tokens: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionTotals {
    pub session_id: String,
    pub project: String,
    pub cost_usd: f64,
    pub tokens: TokenTotals,
    pub started_at: i64,
}
