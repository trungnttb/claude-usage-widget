//! User settings, persisted as JSON.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::provider::ProviderId;

pub const FILE_NAME: &str = "settings.json";
/// Directory under the platform config dir.
pub const DIR_NAME: &str = "ai-usage-widget";
/// Where the app kept its settings while it was called Claude Usage.
pub const LEGACY_DIR_NAME: &str = "claude-usage-widget";

/// Interface language.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum Language {
    #[default]
    Vi,
    En,
}

/// How the widget places one provider's cards next to another's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum Layout {
    /// Side by side, one column per provider.
    #[default]
    Columns,
    /// One provider under the other, keeping the widget narrow.
    Rows,
}

/// Which number each provider's tray icon and menu bar item show.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum TrayMetric {
    #[default]
    SessionPercent,
    WeekPercent,
    /// Both, stacked in one icon: session above, week below.
    SessionAndWeek,
    TodayCost,
    TodayTokens,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Cards {
    pub session: bool,
    pub forecast: bool,
    pub week_all: bool,
    pub week_model: bool,
    pub cost_today: bool,
    pub chart: bool,
    pub models: bool,
    pub cache_hit_rate: bool,
    pub top_project: bool,
    pub current_session: bool,
}

impl Default for Cards {
    fn default() -> Self {
        Self {
            session: true,
            forecast: true,
            week_all: true,
            week_model: true,
            cost_today: true,
            chart: true,
            models: true,
            // Off by default: useful, but not every day.
            cache_hit_rate: false,
            top_project: false,
            current_session: false,
        }
    }
}

/// Text put before each provider's number in the menu bar, e.g. `CC 41`.
/// Empty shows the number alone. The Windows tray draws no text beside its
/// icon, so there the providers are told apart by the colour strip instead.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TrayPrefixes {
    pub claude: String,
    pub codex: String,
}

impl Default for TrayPrefixes {
    fn default() -> Self {
        Self {
            claude: ProviderId::Claude.default_prefix().into(),
            codex: ProviderId::Codex.default_prefix().into(),
        }
    }
}

impl TrayPrefixes {
    pub fn get(&self, id: ProviderId) -> &str {
        match id {
            ProviderId::Claude => &self.claude,
            ProviderId::Codex => &self.codex,
        }
    }
}

/// Longest prefix kept. The menu bar is shared with every other app, and on a
/// laptop with a camera notch items past the notch are hidden.
pub const MAX_PREFIX_CHARS: usize = 8;

fn clean_prefix(text: &str) -> String {
    text.trim().chars().take(MAX_PREFIX_CHARS).collect()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Currency {
    /// `USD`, or `VND` to convert at `vnd_rate`.
    pub code: String,
    pub vnd_rate: f64,
}

impl Default for Currency {
    fn default() -> Self {
        Self {
            code: "USD".into(),
            vnd_rate: 25_000.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub language: Language,
    pub tray_metric: TrayMetric,
    /// Providers drawn in the widget.
    #[serde(deserialize_with = "known_providers")]
    pub widget_providers: Vec<ProviderId>,
    /// Providers that get their own tray icon / menu bar item. Empty leaves a
    /// single plain icon, so the menu stays reachable.
    #[serde(deserialize_with = "known_providers")]
    pub tray_providers: Vec<ProviderId>,
    pub tray_prefixes: TrayPrefixes,
    pub layout: Layout,
    pub cards: Cards,
    pub currency: Currency,

    /// Whether Claude's limits are read with `claude -p "/usage"`. Transcripts
    /// are read whenever the provider is shown at all.
    pub usage_enabled: bool,
    /// Path to the `claude` executable. `None` means "search for it", which is
    /// what a standard install wants; naming one covers an install the search
    /// does not know about.
    pub claude_path: Option<String>,
    pub transcript_interval_seconds: u64,
    pub usage_interval_seconds: u64,

    pub notifications_enabled: bool,
    pub session_alert_percent: f64,
    pub week_alert_percent: f64,

    pub always_on_top: bool,
    /// Widget background opacity, 0.0 to 1.0.
    pub opacity: f64,
    pub skip_taskbar: bool,
    pub autostart: bool,
    pub window_position: Option<(i32, i32)>,

    /// Keys this version does not know about. Kept so that settings written by
    /// a newer build survive being loaded and saved by an older one.
    #[serde(flatten)]
    pub(crate) unknown: serde_json::Map<String, serde_json::Value>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: Language::default(),
            tray_metric: TrayMetric::default(),
            widget_providers: ProviderId::ALL.to_vec(),
            tray_providers: ProviderId::ALL.to_vec(),
            tray_prefixes: TrayPrefixes::default(),
            layout: Layout::default(),
            cards: Cards::default(),
            currency: Currency::default(),
            usage_enabled: true,
            claude_path: None,
            transcript_interval_seconds: 3,
            // A poll costs ~3s of CLI startup, so this is minutes, not seconds.
            usage_interval_seconds: 180,
            notifications_enabled: true,
            session_alert_percent: 80.0,
            week_alert_percent: 85.0,
            always_on_top: true,
            opacity: 0.88,
            skip_taskbar: false,
            autostart: false,
            window_position: None,
            unknown: serde_json::Map::new(),
        }
    }
}

/// The lowest the `/usage` interval may be set to. Below this the CLI spends
/// more time starting up than the widget spends idle.
pub const MIN_USAGE_INTERVAL_SECONDS: u64 = 60;
pub const MIN_TRANSCRIPT_INTERVAL_SECONDS: u64 = 1;

impl Settings {
    /// Reads settings, falling back to defaults for anything unusable.
    ///
    /// A missing file is the normal first run. A corrupt one is reported and
    /// then ignored, but never deleted: overwriting it would destroy whatever
    /// the user had configured, and the file is the only copy.
    pub fn load(path: &Path) -> Self {
        let Ok(text) = std::fs::read_to_string(path) else {
            return Self::default();
        };
        // Notepad and PowerShell both write a byte order mark, and this file is
        // meant to be hand-editable. serde rejects one as a stray character, so
        // the whole file would be discarded over an invisible three bytes.
        let text = text.strip_prefix('\u{feff}').unwrap_or(&text);

        match serde_json::from_str::<Self>(text) {
            Ok(settings) => settings.sanitized(),
            Err(error) => {
                eprintln!(
                    "[settings] {} is unreadable, using defaults: {error}",
                    path.display()
                );
                Self::default()
            }
        }
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let text = serde_json::to_string_pretty(self)
            .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))?;
        std::fs::write(path, text)
    }

    /// Reads settings from `path`, first copying them over from `legacy` when
    /// only the old location has a file. The old file is left in place: the
    /// previous build may still be installed and reading it.
    ///
    /// Returns whether a copy was made, so the caller can clean up what the old
    /// name left registered with the OS.
    pub fn load_or_migrate(path: &Path, legacy: Option<&Path>) -> (Self, bool) {
        let migrated = match legacy {
            Some(legacy) if !path.exists() && legacy.is_file() => {
                let copied = path
                    .parent()
                    .map_or(Ok(()), std::fs::create_dir_all)
                    .and_then(|()| std::fs::copy(legacy, path));
                match copied {
                    Ok(_) => true,
                    Err(error) => {
                        eprintln!("[settings] could not migrate {}: {error}", legacy.display());
                        false
                    }
                }
            }
            _ => false,
        };
        (Self::load(path), migrated)
    }

    /// Providers shown anywhere, in display order. Only these are read.
    pub fn active_providers(&self) -> Vec<ProviderId> {
        ProviderId::ALL
            .into_iter()
            .filter(|id| self.widget_providers.contains(id) || self.tray_providers.contains(id))
            .collect()
    }

    /// Clamps values that would make the app misbehave if hand-edited.
    pub fn sanitized(mut self) -> Self {
        self.widget_providers = in_display_order(&self.widget_providers);
        self.tray_providers = in_display_order(&self.tray_providers);
        self.tray_prefixes.claude = clean_prefix(&self.tray_prefixes.claude);
        self.tray_prefixes.codex = clean_prefix(&self.tray_prefixes.codex);
        self.usage_interval_seconds = self.usage_interval_seconds.max(MIN_USAGE_INTERVAL_SECONDS);
        self.transcript_interval_seconds = self
            .transcript_interval_seconds
            .max(MIN_TRANSCRIPT_INTERVAL_SECONDS);
        self.opacity = self.opacity.clamp(0.1, 1.0);
        self.session_alert_percent = self.session_alert_percent.clamp(1.0, 100.0);
        self.week_alert_percent = self.week_alert_percent.clamp(1.0, 100.0);
        if !self.currency.vnd_rate.is_finite() || self.currency.vnd_rate <= 0.0 {
            self.currency.vnd_rate = Currency::default().vnd_rate;
        }
        // The form sends a cleared box as an empty string, which as a program
        // name would fail every poll instead of falling back to the search.
        self.claude_path = self
            .claude_path
            .take()
            .map(|path| path.trim().to_string())
            .filter(|path| !path.is_empty());
        self
    }
}

/// Drops provider names this build does not know. A newer build may add one,
/// and failing on it would discard the whole file for a single entry.
fn known_providers<'de, D>(deserializer: D) -> Result<Vec<ProviderId>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let raw = Vec::<serde_json::Value>::deserialize(deserializer)?;
    Ok(raw
        .into_iter()
        .filter_map(|value| serde_json::from_value(value).ok())
        .collect())
}

/// One of each, in `ProviderId::ALL` order, whatever a hand edit left.
fn in_display_order(ids: &[ProviderId]) -> Vec<ProviderId> {
    ProviderId::ALL
        .into_iter()
        .filter(|id| ids.contains(id))
        .collect()
}

/// `<config dir>/ai-usage-widget/settings.json`.
pub fn default_path() -> Option<PathBuf> {
    Some(config_dir()?.join(DIR_NAME).join(FILE_NAME))
}

/// `<config dir>/claude-usage-widget/settings.json`, the pre-rename location.
pub fn legacy_path() -> Option<PathBuf> {
    Some(config_dir()?.join(LEGACY_DIR_NAME).join(FILE_NAME))
}

/// Tauri can resolve this too, but taking it from the environment keeps this
/// module usable without an app handle, including in tests.
fn config_dir() -> Option<PathBuf> {
    let base = if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else if cfg!(target_os = "macos") {
        std::env::var_os("HOME")
            .map(PathBuf::from)
            .map(|home| home.join("Library").join("Application Support"))
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
    }?;
    Some(base)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("nested").join(FILE_NAME);
        (dir, path)
    }

    #[test]
    fn a_missing_file_yields_defaults() {
        let (_dir, path) = temp();
        assert_eq!(Settings::load(&path), Settings::default());
    }

    #[test]
    fn settings_survive_a_round_trip() {
        let (_dir, path) = temp();
        let settings = Settings {
            tray_metric: TrayMetric::TodayCost,
            cards: Cards {
                cache_hit_rate: true,
                ..Default::default()
            },
            window_position: Some((120, 40)),
            ..Default::default()
        };

        settings.save(&path).expect("save");
        assert_eq!(Settings::load(&path), settings);
    }

    /// A corrupt file must not cost the user their configuration.
    #[test]
    fn a_corrupt_file_falls_back_without_being_overwritten() {
        let (_dir, path) = temp();
        std::fs::create_dir_all(path.parent().unwrap()).expect("mkdir");
        std::fs::write(&path, "{ this is not json").expect("write");

        assert_eq!(Settings::load(&path), Settings::default());
        assert_eq!(
            std::fs::read_to_string(&path).expect("still there"),
            "{ this is not json"
        );
    }

    #[test]
    fn a_partial_file_fills_the_rest_from_defaults() {
        let (_dir, path) = temp();
        std::fs::create_dir_all(path.parent().unwrap()).expect("mkdir");
        std::fs::write(&path, r#"{"opacity":0.5}"#).expect("write");

        let settings = Settings::load(&path);
        assert_eq!(settings.opacity, 0.5);
        assert_eq!(settings.usage_interval_seconds, 180);
    }

    /// Settings written by a newer build must not be stripped by an older one.
    #[test]
    fn unknown_keys_are_written_back() {
        let (_dir, path) = temp();
        std::fs::create_dir_all(path.parent().unwrap()).expect("mkdir");
        std::fs::write(&path, r#"{"opacity":0.5,"futureSetting":{"a":1}}"#).expect("write");

        let settings = Settings::load(&path);
        settings.save(&path).expect("save");

        let written: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&path).expect("read")).expect("json");
        assert_eq!(written["futureSetting"]["a"], 1);
        assert_eq!(written["opacity"], 0.5);
    }

    /// Editing the file in Notepad or writing it from PowerShell adds a byte
    /// order mark, which would otherwise cost the user every setting they had.
    #[test]
    fn a_byte_order_mark_does_not_discard_the_file() {
        let (_dir, path) = temp();
        std::fs::create_dir_all(path.parent().unwrap()).expect("mkdir");
        std::fs::write(&path, "\u{feff}{\"opacity\":0.4,\"autostart\":true}").expect("write");

        let settings = Settings::load(&path);
        assert_eq!(settings.opacity, 0.4);
        assert!(settings.autostart);
    }

    #[test]
    fn a_hand_edited_poll_interval_is_clamped() {
        let (_dir, path) = temp();
        std::fs::create_dir_all(path.parent().unwrap()).expect("mkdir");
        std::fs::write(&path, r#"{"usageIntervalSeconds":1,"opacity":9}"#).expect("write");

        let settings = Settings::load(&path);
        assert_eq!(settings.usage_interval_seconds, MIN_USAGE_INTERVAL_SECONDS);
        assert_eq!(settings.opacity, 1.0);
    }

    #[test]
    fn a_nonsense_exchange_rate_reverts_to_the_default() {
        let (_dir, path) = temp();
        std::fs::create_dir_all(path.parent().unwrap()).expect("mkdir");
        std::fs::write(&path, r#"{"currency":{"code":"VND","vndRate":0}}"#).expect("write");

        assert_eq!(Settings::load(&path).currency.vnd_rate, 25_000.0);
    }

    #[test]
    fn settings_from_before_the_rename_are_carried_over() {
        let dir = tempfile::tempdir().expect("tempdir");
        let legacy = dir.path().join(LEGACY_DIR_NAME).join(FILE_NAME);
        let current = dir.path().join(DIR_NAME).join(FILE_NAME);
        std::fs::create_dir_all(legacy.parent().unwrap()).expect("mkdir");
        std::fs::write(&legacy, r#"{"opacity":0.42,"autostart":true}"#).expect("write");

        let (settings, migrated) = Settings::load_or_migrate(&current, Some(&legacy));
        assert!(migrated);
        assert_eq!(settings.opacity, 0.42);
        assert!(settings.autostart);
        assert!(legacy.exists(), "the old build may still read it");
        // A file written before providers existed shows both.
        assert_eq!(settings.widget_providers, ProviderId::ALL.to_vec());
    }

    #[test]
    fn an_existing_file_is_never_overwritten_by_the_old_one() {
        let dir = tempfile::tempdir().expect("tempdir");
        let legacy = dir.path().join("old.json");
        let current = dir.path().join("new.json");
        std::fs::write(&legacy, r#"{"opacity":0.3}"#).expect("write old");
        std::fs::write(&current, r#"{"opacity":0.7}"#).expect("write new");

        let (settings, migrated) = Settings::load_or_migrate(&current, Some(&legacy));
        assert!(!migrated);
        assert_eq!(settings.opacity, 0.7);
    }

    #[test]
    fn provider_lists_are_deduplicated_into_display_order() {
        let (_dir, path) = temp();
        std::fs::create_dir_all(path.parent().unwrap()).expect("mkdir");
        std::fs::write(
            &path,
            r#"{"widgetProviders":["codex","claude","codex"],"trayProviders":[]}"#,
        )
        .expect("write");

        let settings = Settings::load(&path);
        assert_eq!(
            settings.widget_providers,
            vec![ProviderId::Claude, ProviderId::Codex]
        );
        assert!(settings.tray_providers.is_empty());
        assert_eq!(settings.active_providers(), ProviderId::ALL.to_vec());
    }

    #[test]
    fn a_provider_from_a_newer_build_does_not_discard_the_file() {
        let (_dir, path) = temp();
        std::fs::create_dir_all(path.parent().unwrap()).expect("mkdir");
        std::fs::write(
            &path,
            r#"{"opacity":0.5,"trayProviders":["gemini","codex"]}"#,
        )
        .expect("write");

        let settings = Settings::load(&path);
        assert_eq!(settings.opacity, 0.5);
        assert_eq!(settings.tray_providers, vec![ProviderId::Codex]);
    }

    #[test]
    fn prefixes_are_trimmed_and_kept_short() {
        let (_dir, path) = temp();
        std::fs::create_dir_all(path.parent().unwrap()).expect("mkdir");
        std::fs::write(
            &path,
            r#"{"trayPrefixes":{"claude":"  Claude  ","codex":"Codex-is-too-long"}}"#,
        )
        .expect("write");

        let prefixes = Settings::load(&path).tray_prefixes;
        assert_eq!(prefixes.claude, "Claude");
        assert_eq!(prefixes.codex.chars().count(), MAX_PREFIX_CHARS);
    }

    /// Clearing one prefix must not bring back the default for the other.
    #[test]
    fn a_cleared_prefix_stays_empty() {
        let (_dir, path) = temp();
        std::fs::create_dir_all(path.parent().unwrap()).expect("mkdir");
        std::fs::write(&path, r#"{"trayPrefixes":{"claude":""}}"#).expect("write");

        let prefixes = Settings::load(&path).tray_prefixes;
        assert_eq!(prefixes.claude, "");
        assert_eq!(prefixes.codex, "CX");
    }

    #[test]
    fn saving_creates_the_directory() {
        let (_dir, path) = temp();
        Settings::default().save(&path).expect("save");
        assert!(path.exists());
    }
}
