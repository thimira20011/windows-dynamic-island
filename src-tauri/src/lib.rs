//! Tauri v2 application bootstrap, typed IPC commands, system tray, and graceful shutdown.

mod media_smtc;
mod startup;
mod stats;
mod window;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use island_core::{
    HitRect, IslandSettings, IslandStore, MediaCommand, MediaSnapshot, MonitorDescriptor,
    SystemTelemetry,
};
use serde::Serialize;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Emitter, Manager, State};
use tokio_util::sync::CancellationToken;

use crate::media_smtc::{MediaBridge, spawn_media_worker};
use crate::stats::{SharedTelemetry, spawn_telemetry_worker};
use crate::window::{OverlayState, SharedOverlayState, init_overlay, list_monitors};

/// Shared Tauri application state. Locks are short-lived and never held across `.await`.
#[derive(Debug)]
struct AppState {
    store: Mutex<IslandStore>,
    overlay: SharedOverlayState,
    media: MediaBridge,
    telemetry: SharedTelemetry,
    cancel: CancellationToken,
}

/// Initial state delivered to the WebView on mount.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct BootstrapPayload {
    settings: IslandSettings,
    media: MediaSnapshot,
    telemetry: SystemTelemetry,
    monitors: Vec<MonitorDescriptor>,
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
fn get_bootstrap_state(state: State<'_, AppState>) -> Result<BootstrapPayload, String> {
    let settings = state
        .store
        .lock()
        .map_err(|_| "settings store lock poisoned".to_owned())?
        .load_settings()
        .map_err(|e| e.to_string())?;

    let media = state.media.snapshot();
    let telemetry = state
        .telemetry
        .lock()
        .map(|guard| guard.clone())
        .unwrap_or_default();
    let monitors = list_monitors();

    Ok(BootstrapPayload {
        settings,
        media,
        telemetry,
        monitors,
    })
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
fn update_settings(
    settings: IslandSettings,
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<IslandSettings, String> {
    let saved = state
        .store
        .lock()
        .map_err(|_| "settings store lock poisoned".to_owned())?
        .save_settings(&settings)
        .map_err(|e| e.to_string())?;

    if let Ok(mut overlay) = state.overlay.lock() {
        overlay.auto_hide_fullscreen = saved.auto_hide_fullscreen;
        if overlay.preferred_monitor != saved.preferred_monitor {
            overlay
                .preferred_monitor
                .clone_from(&saved.preferred_monitor);
            overlay.position_dirty = true;
        }
    }

    if let Err(err) = startup::set_launch_at_login(saved.launch_at_login) {
        tracing::warn!(error = %err, "unable to update Windows startup registry entry");
    }

    let _ = app.emit("island://settings-update", &saved);
    Ok(saved)
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
fn set_hit_region(rect: HitRect, state: State<'_, AppState>) {
    if let Ok(mut overlay) = state.overlay.lock() {
        overlay.hit_rect = rect;
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
fn set_typing_focus(active: bool, state: State<'_, AppState>) {
    if let Ok(mut overlay) = state.overlay.lock() {
        overlay.typing_focus = active;
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
fn send_media_command(command: MediaCommand, state: State<'_, AppState>) {
    state.media.send(command);
}

#[tauri::command]
fn get_monitors() -> Vec<MonitorDescriptor> {
    list_monitors()
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
fn quit_app(state: State<'_, AppState>, app: AppHandle) {
    state.cancel.cancel();
    app.exit(0);
}

fn database_path(app: &AppHandle) -> PathBuf {
    app.path()
        .app_local_data_dir()
        .unwrap_or_else(|_| PathBuf::from("."))
        .join("island.db")
}

fn init_tracing() {
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info"));
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(false)
        .try_init();
}

fn setup_tray(app: &AppHandle, cancel: CancellationToken) -> tauri::Result<()> {
    let toggle_pin = MenuItem::with_id(app, "toggle_pin", "Toggle Pin", true, None::<&str>)?;
    let open_settings =
        MenuItem::with_id(app, "open_settings", "Open Settings", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit Island", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&toggle_pin, &open_settings, &quit])?;

    let mut builder = TrayIconBuilder::with_id("island-tray")
        .menu(&menu)
        .tooltip("Windows Dynamic Island")
        .on_menu_event(move |app_handle, event| match event.id().as_ref() {
            "toggle_pin" => {
                let _ = app_handle.emit("island://tray-action", "togglePin");
            }
            "open_settings" => {
                let _ = app_handle.emit("island://tray-action", "openSettings");
            }
            "quit" => {
                cancel.cancel();
                app_handle.exit(0);
            }
            _ => {}
        });

    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }

    let _ = builder.build(app)?;
    Ok(())
}

/// Launches the Windows Dynamic Island Tauri v2 desktop application.
pub fn run() {
    init_tracing();

    let builder = tauri::Builder::default()
        .setup(|app| {
            let app_handle = app.handle().clone();
            let cancel = CancellationToken::new();

            let db_path = database_path(&app_handle);
            let store = IslandStore::open(&db_path).map_err(|err| {
                tracing::error!(error = %err, "failed to open local sqlite database");
                std::io::Error::other(err.to_string())
            })?;
            let initial_settings = store.load_settings().unwrap_or_default();

            let overlay = Arc::new(Mutex::new(OverlayState {
                auto_hide_fullscreen: initial_settings.auto_hide_fullscreen,
                preferred_monitor: initial_settings.preferred_monitor,
                ..Default::default()
            }));

            let media = spawn_media_worker(app_handle.clone(), cancel.clone());
            let telemetry = spawn_telemetry_worker(app_handle.clone(), cancel.clone());

            if let Some(island_win) = app.get_webview_window("island") {
                init_overlay(
                    app_handle.clone(),
                    &island_win,
                    Arc::clone(&overlay),
                    cancel.clone(),
                );
            } else {
                tracing::warn!("main 'island' webview window not found during setup");
            }

            if let Err(err) = setup_tray(&app_handle, cancel.clone()) {
                tracing::warn!(error = %err, "system tray initialization skipped");
            }

            app.manage(AppState {
                store: Mutex::new(store),
                overlay,
                media,
                telemetry,
                cancel,
            });

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_bootstrap_state,
            update_settings,
            set_hit_region,
            set_typing_focus,
            send_media_command,
            get_monitors,
            quit_app,
        ]);

    if let Err(err) = builder.run(tauri::generate_context!()) {
        tracing::error!(error = %err, "fatal error while running tauri application");
    }
}
