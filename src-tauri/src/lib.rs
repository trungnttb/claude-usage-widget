pub mod aggregate;
pub mod alerts;
pub mod codex;
pub mod collector;
pub mod forecast;
pub mod i18n;
pub mod pricing;
pub mod provider;
pub mod settings;
pub mod snapshot;
pub mod tail;
pub mod transcript;
pub mod tray;
pub mod tray_icon;
pub mod usage_cli;
mod usage_reset;
pub mod window;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use alerts::Alerts;
use collector::Collector;
use settings::Settings;
use snapshot::Snapshot;
use tauri::{Emitter, Manager};

/// The product name, which shells show in tooltips and window titles.
pub const APP_NAME: &str = "AI Usage";

/// The product name before the rename, under which the previous build
/// registered itself to start at login.
const LEGACY_APP_NAME: &str = "Claude Usage";

/// Backend owns the state; the frontend only renders what it is handed.
pub struct AppState {
    pub snapshot: Mutex<Snapshot>,
    pub settings: Mutex<Settings>,
    pub settings_path: PathBuf,
    pub collector: Arc<Collector>,
    pub alerts: Mutex<Alerts>,
}

#[tauri::command]
fn get_snapshot(state: tauri::State<'_, AppState>) -> Snapshot {
    state.snapshot.lock().expect("snapshot lock").clone()
}

#[tauri::command]
fn get_settings(state: tauri::State<'_, AppState>) -> Settings {
    state.settings.lock().expect("settings lock").clone()
}

/// Rebuilds the snapshot from every source and pushes it to every window.
pub fn publish(app: &tauri::AppHandle) {
    let state = app.state::<AppState>();
    let settings = state.settings.lock().expect("settings lock").clone();
    let next = state.collector.snapshot(&settings, collector::now());

    #[cfg(debug_assertions)]
    {
        let previous = state.snapshot.lock().expect("snapshot lock");
        for provider in &next.providers {
            let before = previous.provider(provider.id);
            let changed = before.is_none_or(|before| {
                before.today.tokens.total != provider.today.tokens.total
                    || before.limits.is_some() != provider.limits.is_some()
            });
            if changed {
                eprintln!(
                    "[snapshot] {} today=${:.2} tokens={} limits={} error={:?}",
                    provider.id.key(),
                    provider.today.cost_usd,
                    provider.today.tokens.total,
                    provider.limits.is_some(),
                    provider.limits_error
                );
            }
        }
    }

    for alert in state
        .alerts
        .lock()
        .expect("alerts lock")
        .check(&next, &settings)
    {
        use tauri_plugin_notification::NotificationExt;
        // The alert carries values; the wording is picked here, in whichever
        // language is configured.
        let words = i18n::strings(settings.language);
        let which = match alert.window {
            alerts::AlertWindow::Session => words.session,
            alerts::AlertWindow::Week => words.week,
        };
        let body = if alert.will_run_out {
            words.will_run_out
        } else {
            words.past_threshold
        };
        let _ = app
            .notification()
            .builder()
            .title(format!(
                "{} · {which} {}%",
                alert.provider.display_name(),
                alert.percent.round()
            ))
            .body(body)
            .show();
    }

    tray::update(app, &next, &settings);
    #[cfg(not(target_os = "macos"))]
    if let Some(win) = app.get_webview_window(window::WIDGET_LABEL) {
        window::update_taskbar(&win, &next, &settings);
    }
    *state.snapshot.lock().expect("snapshot lock") = next.clone();
    let _ = app.emit("snapshot", next);
}

/// Reads appended transcript bytes on a short cadence. Codex's limits arrive
/// in the same files, so this loop refreshes them too.
fn spawn_transcript_loop(app: tauri::AppHandle) {
    std::thread::spawn(move || loop {
        let (settings, sources) = {
            let state = app.state::<AppState>();
            let settings = state.settings.lock().expect("settings lock").clone();
            (settings, Arc::clone(&state.collector))
        };

        sources.refresh_transcripts(&settings, collector::now());
        publish(&app);

        std::thread::sleep(Duration::from_secs(settings.transcript_interval_seconds));
    });
}

/// Polls `claude -p "/usage"`. Kept apart from the transcript loop because one
/// poll costs about three seconds, and a slow or broken CLI must not hold up
/// the cost figures.
fn spawn_limits_loop(app: tauri::AppHandle) {
    std::thread::spawn(move || loop {
        let (settings, sources) = {
            let state = app.state::<AppState>();
            let settings = state.settings.lock().expect("settings lock").clone();
            (settings, Arc::clone(&state.collector))
        };

        let claude_shown = settings
            .active_providers()
            .contains(&provider::ProviderId::Claude);
        let wait = if settings.usage_enabled && claude_shown {
            sources.refresh_limits(collector::now())
        } else {
            // Off, or Claude is shown nowhere, so the command is never run;
            // the loop only wakes to notice the setting change.
            Duration::from_secs(settings.usage_interval_seconds)
        };
        publish(&app);

        std::thread::sleep(wait);
    });
}

pub const SETTINGS_LABEL: &str = "settings";

/// Pushes settings into the places that hold their own copy.
///
/// The polling loops read the settings afresh each pass, so intervals and the
/// usage toggle need nothing here; window properties and the backoff base do.
fn apply_settings(app: &tauri::AppHandle, settings: &Settings) {
    if let Some(win) = app.get_webview_window(window::WIDGET_LABEL) {
        let _ = win.set_always_on_top(settings.always_on_top);

        #[cfg(not(target_os = "macos"))]
        let _ = win.set_skip_taskbar(settings.skip_taskbar);
    }

    // Registering with the OS is a side effect outside the process, so it is
    // driven from the stored preference rather than assumed to match it.
    {
        use tauri_plugin_autostart::ManagerExt;
        let launcher = app.autolaunch();
        let enabled = launcher.is_enabled().unwrap_or(false);
        let outcome = if settings.autostart && !enabled {
            Some(launcher.enable())
        } else if !settings.autostart && enabled {
            Some(launcher.disable())
        } else {
            None
        };
        if let Some(Err(error)) = outcome {
            eprintln!("[autostart] {error}");
        }
    }

    if let Err(error) = tray::sync(app, settings) {
        eprintln!("[tray] {error}");
    }
    tray::set_language(app, settings.language);
    if let Some(win) = app.get_webview_window(SETTINGS_LABEL) {
        let _ = win.set_title(&format!(
            "{APP_NAME} — {}",
            i18n::strings(settings.language).settings_title
        ));
    }

    let state = app.state::<AppState>();
    let mut limits = state.collector.limits.lock().expect("limits lock");
    limits.set_interval(Duration::from_secs(settings.usage_interval_seconds));
    limits.set_claude_path(settings.claude_path.as_deref().map(PathBuf::from));
}

/// Stores the settings and returns what was actually stored.
///
/// The returned value is what the form redraws from, so a value the backend
/// clamped shows up in the window instead of silently differing from it.
#[tauri::command]
fn save_settings(app: tauri::AppHandle, next: Settings) -> Settings {
    let stored = next.sanitized();
    let state = app.state::<AppState>();

    *state.settings.lock().expect("settings lock") = stored.clone();
    if let Err(error) = stored.save(&state.settings_path) {
        eprintln!("[settings] could not save: {error}");
    }

    apply_settings(&app, &stored);
    // The widget holds its own copy to decide which cards to draw.
    let _ = app.emit("settings", stored.clone());
    tray::forget_labels();
    publish(&app);
    stored
}

/// The tray menu reaches the same two actions the widget exposes.
pub fn open_settings_from_tray(app: &tauri::AppHandle) {
    open_settings(app.clone());
}

/// Re-reads every source now: transcripts for both providers, which carry
/// Codex's limits, and Claude's `/usage` when that source is in use.
pub fn refresh_from_tray(app: &tauri::AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        let state = app.state::<AppState>();
        let settings = state.settings.lock().expect("settings lock").clone();
        let sources = Arc::clone(&state.collector);
        sources.refresh_transcripts(&settings, collector::now());
        publish(&app);
        let claude_shown = settings
            .active_providers()
            .contains(&provider::ProviderId::Claude);
        if settings.usage_enabled && claude_shown {
            sources.refresh_limits(collector::now());
            publish(&app);
        }
    });
}

fn settings_title(app: &tauri::AppHandle) -> String {
    let language = app
        .state::<AppState>()
        .settings
        .lock()
        .expect("settings lock")
        .language;
    format!("{APP_NAME} — {}", i18n::strings(language).settings_title)
}

#[tauri::command]
fn open_settings(app: tauri::AppHandle) {
    // Undoes Cmd+H, which nothing else can without a Dock icon; see tray::show_widget.
    #[cfg(target_os = "macos")]
    let _ = app.show();

    if let Some(existing) = app.get_webview_window(SETTINGS_LABEL) {
        let _ = existing.show();
        let _ = existing.set_focus();
        return;
    }

    let built = tauri::WebviewWindowBuilder::new(
        &app,
        SETTINGS_LABEL,
        tauri::WebviewUrl::App("settings.html".into()),
    )
    .title(settings_title(&app))
    .inner_size(380.0, 700.0)
    .resizable(true)
    .build();

    if let Err(error) = built {
        eprintln!("[settings] could not open window: {error}");
    }
}

/// Polls `/usage` now instead of waiting out the interval, which after
/// repeated failures has widened to as much as thirty minutes.
#[tauri::command]
fn retry_usage(app: tauri::AppHandle) {
    std::thread::spawn(move || {
        let sources = Arc::clone(&app.state::<AppState>().collector);
        sources.refresh_limits(collector::now());
        publish(&app);
    });
}

/// The widget sizes itself to whichever cards are switched on, so the window
/// follows the rendered height rather than a fixed one.
#[tauri::command]
fn resize_widget(app: tauri::AppHandle, width: f64, height: f64) {
    if let Some(win) = app.get_webview_window(window::WIDGET_LABEL) {
        window::resize_to_content(&win, width, height);
    }
}

/// Removes the login item registered under the previous product name.
///
/// The migrated settings carry the autostart choice over, and `apply_settings`
/// registers the app under its new name. The old entry would otherwise keep
/// launching the old build — or, once it is uninstalled, point at nothing.
fn remove_legacy_autostart() {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let mut builder = auto_launch::AutoLaunchBuilder::new();
    builder.set_app_name(LEGACY_APP_NAME);
    // Required by the builder, unused by `disable`, which goes by name.
    builder.set_app_path(&exe.display().to_string());
    #[cfg(target_os = "macos")]
    builder.set_use_launch_agent(true);
    let Ok(launcher) = builder.build() else {
        return;
    };
    if launcher.is_enabled().unwrap_or(false) {
        if let Err(error) = launcher.disable() {
            eprintln!("[autostart] could not remove the old login item: {error}");
        }
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let position_writer = Arc::new(Mutex::new(window::PositionWriter::new()));
    let on_move = Arc::clone(&position_writer);

    tauri::Builder::default()
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            None,
        ))
        .invoke_handler(tauri::generate_handler![
            get_snapshot,
            get_settings,
            resize_widget,
            retry_usage,
            save_settings,
            open_settings
        ])
        .on_window_event(move |win, event| match event {
            tauri::WindowEvent::Moved(position) => {
                if win.label() == window::WIDGET_LABEL {
                    on_move
                        .lock()
                        .expect("position lock")
                        .moved(win.app_handle(), *position);
                }
            }
            tauri::WindowEvent::CloseRequested { api, .. } => {
                // The app lives in the tray, so closing the widget hides it
                // rather than ending the process.
                if win.label() == window::WIDGET_LABEL {
                    api.prevent_close();
                    let _ = win.hide();
                }
            }
            tauri::WindowEvent::Destroyed => {
                on_move
                    .lock()
                    .expect("position lock")
                    .flush(win.app_handle());
            }
            _ => {}
        })
        .setup(|app| {
            // A menu bar utility still needs activatable widget and settings windows.
            #[cfg(target_os = "macos")]
            app.handle()
                .set_activation_policy(tauri::ActivationPolicy::Accessory)?;

            let settings_path =
                settings::default_path().unwrap_or_else(|| PathBuf::from(settings::FILE_NAME));
            let (settings, migrated) =
                Settings::load_or_migrate(&settings_path, settings::legacy_path().as_deref());
            if migrated {
                remove_legacy_autostart();
            }
            let collector = Arc::new(Collector::new(&settings));

            if let Some(win) = app.get_webview_window(window::WIDGET_LABEL) {
                window::restore(&win, &settings);
            }

            app.manage(AppState {
                snapshot: Mutex::new(Snapshot::default()),
                settings: Mutex::new(settings),
                settings_path,
                collector,
                alerts: Mutex::new(Alerts::new()),
            });

            // Creates the tray icons and enforces the stored autostart
            // preference, which lives in the OS and can be changed from
            // outside the app.
            let stored = app
                .state::<AppState>()
                .settings
                .lock()
                .expect("settings lock")
                .clone();
            apply_settings(app.handle(), &stored);

            spawn_transcript_loop(app.handle().clone());
            spawn_limits_loop(app.handle().clone());
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running application");
}
