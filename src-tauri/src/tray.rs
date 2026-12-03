//! Tray icons, their menu, and the number each one shows.
//!
//! One icon per provider chosen for the tray, each carrying that provider's
//! own number. Separate icons rather than several figures packed into one: a
//! 32 pixel icon holds three legible digits, and on macOS each item can carry
//! its own text.

use std::collections::BTreeMap;
use std::sync::Mutex;

#[cfg(not(target_os = "macos"))]
use tauri::image::Image;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::Manager;

use crate::i18n;
use crate::provider::ProviderId;
use crate::settings::{Language, Settings, TrayMetric};
use crate::snapshot::ProviderSnapshot;
use crate::snapshot::Snapshot;
#[cfg(not(target_os = "macos"))]
use crate::tray_icon;
use crate::tray_icon::Level;
use crate::window::WIDGET_LABEL;

/// The text currently shown on each icon, so an unchanged number costs no work.
static LAST_LABELS: Mutex<BTreeMap<String, String>> = Mutex::new(BTreeMap::new());

pub const SHOW_WIDGET: &str = "show-widget";
pub const OPEN_SETTINGS: &str = "open-settings";
pub const REFRESH_NOW: &str = "refresh-now";
pub const QUIT: &str = "quit";

/// The icon left when no provider is chosen for the tray. Without it the app
/// would have nothing to click: the widget can be hidden, and the menu lives
/// on the tray icon.
const PLAIN_ID: &str = "main";

fn tray_id(id: ProviderId) -> String {
    format!("tray-{}", id.key())
}

/// Every icon id this app may create.
fn all_ids() -> Vec<String> {
    let mut ids: Vec<String> = ProviderId::ALL.into_iter().map(tray_id).collect();
    ids.push(PLAIN_ID.to_string());
    ids
}

/// Icon ids the settings call for, in display order.
fn wanted_ids(settings: &Settings) -> Vec<String> {
    if settings.tray_providers.is_empty() {
        vec![PLAIN_ID.to_string()]
    } else {
        settings
            .tray_providers
            .iter()
            .copied()
            .map(tray_id)
            .collect()
    }
}

fn menu_for(app: &tauri::AppHandle, language: Language) -> tauri::Result<Menu<tauri::Wry>> {
    let words = i18n::strings(language);
    Menu::with_items(
        app,
        &[
            &MenuItem::with_id(app, SHOW_WIDGET, words.show_widget, true, None::<&str>)?,
            &MenuItem::with_id(app, OPEN_SETTINGS, words.open_settings, true, None::<&str>)?,
            &MenuItem::with_id(app, REFRESH_NOW, words.refresh_now, true, None::<&str>)?,
            &MenuItem::with_id(app, QUIT, words.quit, true, None::<&str>)?,
        ],
    )
}

/// Rebuilds every menu in the chosen language.
///
/// Menu labels live in the shell, not in a document, so changing language has
/// to hand each icon a new menu rather than re-render one.
pub fn set_language(app: &tauri::AppHandle, language: Language) {
    for id in all_ids() {
        let (Some(tray), Ok(menu)) = (app.tray_by_id(&id), menu_for(app, language)) else {
            continue;
        };
        let _ = tray.set_menu(Some(menu));
    }
}

/// Creates and removes icons so there is exactly one per chosen provider.
pub fn sync(app: &tauri::AppHandle, settings: &Settings) -> tauri::Result<()> {
    let wanted = wanted_ids(settings);
    for id in all_ids() {
        if !wanted.contains(&id) && app.remove_tray_by_id(&id).is_some() {
            LAST_LABELS.lock().expect("tray label lock").remove(&id);
        }
    }
    // macOS places each new item to the left of the previous one, so creating
    // in reverse leaves them in display order from left to right.
    for id in wanted.iter().rev() {
        if app.tray_by_id(id).is_none() {
            create(app, id, settings.language)?;
        }
    }
    Ok(())
}

fn create(app: &tauri::AppHandle, id: &str, language: Language) -> tauri::Result<()> {
    let menu = menu_for(app, language)?;
    let tooltip = ProviderId::ALL
        .into_iter()
        .find(|provider| tray_id(*provider) == id)
        .map_or(crate::APP_NAME, ProviderId::display_name);

    TrayIconBuilder::with_id(id)
        .icon(app.default_window_icon().cloned().expect("bundled icon"))
        .tooltip(tooltip)
        .menu(&menu)
        // Left click belongs to showing the widget, so the menu is right-click
        // only. The default on Windows would open the menu on both.
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            SHOW_WIDGET => show_widget(app),
            OPEN_SETTINGS => crate::open_settings_from_tray(app),
            REFRESH_NOW => crate::refresh_from_tray(app),
            QUIT => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                toggle_widget(tray.app_handle());
            }
        })
        .build(app)?;
    Ok(())
}

/// Session above, week below, when that is what is configured.
///
/// Both are needed: showing one of a pair would read as the wrong figure.
pub fn stacked(provider: &ProviderSnapshot, settings: &Settings) -> Option<[(String, Level); 2]> {
    if settings.tray_metric != TrayMetric::SessionAndWeek {
        return None;
    }
    let limits = provider.limits.as_ref()?;
    let session = limits.session.as_ref()?;
    let week = limits.week_all.as_ref()?;
    Some([
        percent_label(session.percent_used),
        percent_label(week.percent_used),
    ])
}

/// What one provider's icon shows, and the level that colours it.
///
/// Returns None when the chosen metric has no value yet, so the icon is left
/// as it was rather than flashing a placeholder.
pub fn label(provider: &ProviderSnapshot, settings: &Settings) -> Option<(String, Level)> {
    match settings.tray_metric {
        TrayMetric::SessionPercent => {
            let window = provider.limits.as_ref()?.session.as_ref()?;
            Some(percent_label(window.percent_used))
        }
        TrayMetric::SessionAndWeek => None,
        TrayMetric::WeekPercent => {
            let window = provider.limits.as_ref()?.week_all.as_ref()?;
            Some(percent_label(window.percent_used))
        }
        // A provider without prices has no cost to show; its tokens are the
        // nearest figure that still means something.
        TrayMetric::TodayCost if provider.priced => {
            let cost = provider.today.cost_usd;
            let text = if cost >= 1000.0 {
                format!("{:.1}k", cost / 1000.0)
            } else {
                format!("{}", cost.round() as i64)
            };
            // Cost has no ceiling to measure against, so it carries no level.
            Some((text, Level::Ok))
        }
        TrayMetric::TodayCost | TrayMetric::TodayTokens => {
            let tokens = provider.today.tokens.output + provider.today.tokens.cache_read;
            Some((format_tokens(tokens), Level::Ok))
        }
    }
}

fn format_tokens(tokens: u64) -> String {
    if tokens >= 1_000_000 {
        format!("{:.1}M", tokens as f64 / 1_000_000.0)
    } else {
        format!("{}k", tokens / 1000)
    }
}

/// The rows an icon draws, or None when there is nothing to show yet.
fn rows(provider: &ProviderSnapshot, settings: &Settings) -> Option<Vec<(String, Level)>> {
    match stacked(provider, settings) {
        Some([top, bottom]) => Some(vec![top, bottom]),
        None => label(provider, settings).map(|single| vec![single]),
    }
}

/// Menu bar text: the provider's prefix, then its number. Side by side, bare
/// numbers would not say whose they are; an empty prefix shows the number
/// alone, for whoever keeps a single provider in the bar.
fn title(id: ProviderId, rows: &[(String, Level)], settings: &Settings) -> String {
    let figures = rows
        .iter()
        .map(|(figure, _)| figure.as_str())
        .collect::<Vec<_>>()
        .join("/");
    match settings.tray_prefixes.get(id) {
        "" => figures,
        prefix => format!("{prefix} {figures}"),
    }
}

/// Characters that still render legibly in a 32 pixel icon. The limit belongs
/// to the bitmap alone: as menu bar text there is room for the whole figure,
/// and cutting it there would turn `12.3M` into `12.`.
#[cfg(not(target_os = "macos"))]
const MAX_GLYPHS: usize = 3;

#[cfg(not(target_os = "macos"))]
fn within_icon(text: &str) -> &str {
    match text.char_indices().nth(MAX_GLYPHS) {
        Some((end, _)) => &text[..end],
        None => text,
    }
}

fn percent_label(percent: f64) -> (String, Level) {
    (
        format!("{}", percent.round() as i64),
        Level::from_percent(percent),
    )
}

/// Forces the next update to redraw every icon, even if its number is
/// unchanged.
///
/// Switching which metric is shown can land on the same text, and the cache
/// would then keep the old icon.
pub fn forget_labels() {
    LAST_LABELS.lock().expect("tray label lock").clear();
}

/// Redraws each provider's icon when its number changed.
///
/// The transcript loop publishes every few seconds; rasterizing and handing the
/// shell a new icon each time would be work nobody sees.
pub fn update(app: &tauri::AppHandle, snapshot: &Snapshot, settings: &Settings) {
    for &id in &settings.tray_providers {
        let key = tray_id(id);
        let Some(tray) = app.tray_by_id(&key) else {
            continue;
        };
        let Some(provider) = snapshot.provider(id) else {
            continue;
        };
        let Some(rows) = rows(provider, settings) else {
            continue;
        };
        let text = title(id, &rows, settings);

        {
            let mut last = LAST_LABELS.lock().expect("tray label lock");
            if last.get(&key) == Some(&text) {
                continue;
            }
            last.insert(key, text.clone());
        }

        // The bitmap exists only because Windows ignores set_title. macOS
        // draws that text beside the icon, so rasterizing the number there as
        // well puts it on screen twice.
        #[cfg(not(target_os = "macos"))]
        {
            let lines: Vec<(&str, Level)> = rows
                .iter()
                .map(|(figure, level)| (within_icon(figure), *level))
                .collect();
            let accent = (settings.tray_providers.len() > 1).then(|| id.accent());
            let pixels = tray_icon::render_rows(&lines, accent);
            let image = Image::new_owned(pixels, tray_icon::SIZE, tray_icon::SIZE);
            let _ = tray.set_icon(Some(image));
        }

        // The menu bar carries the number as text, so the icon beside it would
        // be one more thing to read. It is dropped here rather than never set:
        // until the first figure arrives the loop skips this item, and an item
        // with neither icon nor text is a gap nobody can click.
        #[cfg(target_os = "macos")]
        let _ = tray.set_icon(None);

        let _ = tray.set_tooltip(Some(tooltip(provider, settings.language)));

        // Linux and macOS show text beside the icon; Windows ignores this.
        let _ = tray.set_title(Some(&text));
    }
}

fn tooltip(provider: &ProviderSnapshot, language: Language) -> String {
    let words = i18n::strings(language);
    let today = if provider.priced {
        format!(
            "{} ${:.2} · {}",
            words.today, provider.today.cost_usd, words.at_api_rates
        )
    } else {
        format!(
            "{} {} {}",
            words.today,
            format_tokens(provider.today.tokens.total),
            words.tokens
        )
    };
    let mut parts = vec![provider.name.clone(), today];
    if let Some(limits) = &provider.limits {
        if let Some(session) = &limits.session {
            parts.push(format!(
                "{} {}%",
                words.session,
                session.percent_used.round()
            ));
        }
        if let Some(week) = &limits.week_all {
            parts.push(format!("{} {}%", words.week, week.percent_used.round()));
        }
    }
    parts.join("\n")
}

/// Left click hides the widget if it is showing, and brings it back if not.
fn toggle_widget(app: &tauri::AppHandle) {
    let Some(win) = app.get_webview_window(WIDGET_LABEL) else {
        return;
    };
    if win.is_visible().unwrap_or(false) {
        let _ = win.hide();
    } else {
        show_widget(app);
    }
}

/// Brings the widget up regardless of its current state.
///
/// Without a Dock icon the menu is the only other way back to a hidden
/// widget, so this does not depend on the left-click event arriving.
pub fn show_widget(app: &tauri::AppHandle) {
    let Some(win) = app.get_webview_window(WIDGET_LABEL) else {
        return;
    };
    // Cmd+H hides the whole app, and showing a window does not undo that.
    // Without a Dock icon nothing else would unhide it.
    #[cfg(target_os = "macos")]
    let _ = app.show();
    let _ = win.unminimize();
    let _ = win.show();
    let _ = win.set_focus();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::snapshot::{Limits, Window};

    fn provider(id: ProviderId, session: Option<f64>, week: Option<f64>) -> ProviderSnapshot {
        let window = |percent| Window {
            percent_used: percent,
            resets_at: 1,
            reset_unparsed: None,
            window_seconds: None,
            forecast: None,
        };
        ProviderSnapshot {
            id,
            name: id.display_name().into(),
            priced: id.priced(),
            has_data: true,
            limits: Some(Limits {
                session: session.map(window),
                week_all: week.map(window),
                week_model: None,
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

    fn claude(session: Option<f64>, week: Option<f64>) -> ProviderSnapshot {
        provider(ProviderId::Claude, session, week)
    }

    fn with(metric: TrayMetric) -> Settings {
        Settings {
            tray_metric: metric,
            ..Default::default()
        }
    }

    fn with_tokens(id: ProviderId, output: u64) -> ProviderSnapshot {
        let mut snapshot = provider(id, None, None);
        snapshot.today.tokens.output = output;
        snapshot
    }

    #[test]
    fn a_figure_longer_than_the_icon_holds_survives_as_text() {
        let single = label(
            &with_tokens(ProviderId::Claude, 12_300_000),
            &with(TrayMetric::TodayTokens),
        );

        assert_eq!(single, Some(("12.3M".to_string(), Level::Ok)));
    }

    /// Codex has no prices; asking for cost must not show a zero.
    #[test]
    fn an_unpriced_provider_shows_tokens_in_place_of_cost() {
        let single = label(
            &with_tokens(ProviderId::Codex, 2_500_000),
            &with(TrayMetric::TodayCost),
        );
        assert_eq!(single, Some(("2.5M".to_string(), Level::Ok)));
    }

    #[test]
    #[cfg(not(target_os = "macos"))]
    fn the_icon_takes_only_what_it_can_draw() {
        assert_eq!(within_icon("12.3M"), "12.");
        assert_eq!(within_icon("85"), "85");
        assert_eq!(within_icon("100"), "100");
    }

    #[test]
    fn the_stacked_metric_returns_both_figures_with_their_own_levels() {
        let pair = stacked(
            &claude(Some(85.0), Some(27.0)),
            &with(TrayMetric::SessionAndWeek),
        )
        .expect("pair");
        assert_eq!(pair[0], ("85".to_string(), Level::Danger));
        assert_eq!(pair[1], ("27".to_string(), Level::Ok));
    }

    /// Half a pair would be read as the wrong figure entirely.
    #[test]
    fn the_stacked_metric_needs_both_windows() {
        let settings = with(TrayMetric::SessionAndWeek);
        assert!(stacked(&claude(Some(85.0), None), &settings).is_none());
        assert!(stacked(&claude(None, Some(27.0)), &settings).is_none());
    }

    #[test]
    fn the_other_metrics_stay_single_line() {
        assert!(stacked(
            &claude(Some(85.0), Some(27.0)),
            &with(TrayMetric::SessionPercent)
        )
        .is_none());
        let single = label(
            &claude(Some(85.0), Some(27.0)),
            &with(TrayMetric::SessionPercent),
        );
        assert_eq!(single, Some(("85".to_string(), Level::Danger)));
    }

    /// The stacked metric has no single-line reading, so the caller must not
    /// fall back to one.
    #[test]
    fn the_stacked_metric_has_no_single_line_form() {
        assert!(label(
            &claude(Some(85.0), Some(27.0)),
            &with(TrayMetric::SessionAndWeek)
        )
        .is_none());
    }

    /// Two numbers side by side in the menu bar must say whose they are.
    #[test]
    fn menu_bar_text_is_the_configured_prefix_then_the_number() {
        let rows = vec![("41".to_string(), Level::Ok)];
        assert_eq!(
            title(ProviderId::Codex, &rows, &Settings::default()),
            "CX 41"
        );

        let mut custom = Settings::default();
        custom.tray_prefixes.claude = "✳".into();
        custom.tray_prefixes.codex = String::new();
        assert_eq!(title(ProviderId::Claude, &rows, &custom), "✳ 41");
        assert_eq!(title(ProviderId::Codex, &rows, &custom), "41");
    }

    #[test]
    fn each_provider_gets_its_own_icon_and_none_means_one_plain_icon() {
        assert_eq!(
            wanted_ids(&Settings::default()),
            vec!["tray-claude".to_string(), "tray-codex".to_string()]
        );
        let none = Settings {
            tray_providers: vec![],
            ..Default::default()
        };
        assert_eq!(wanted_ids(&none), vec![PLAIN_ID.to_string()]);
    }
}
