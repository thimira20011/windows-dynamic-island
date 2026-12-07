//! Tauri v2 application bootstrap, typed IPC commands, system tray, and graceful shutdown.

mod audio;
mod clipboard_win;
mod dock;
mod media_smtc;
mod monitors;
mod startup;
mod stats;
mod window;

use std::path::PathBuf;
use std::sync::atomic::AtomicIsize;
use std::sync::{Arc, Mutex};

use island_core::{
    Activity, AudioState, ClipId, ClipboardItem, HitRect, IslandSettings, IslandStore, LyricLine,
    MediaCommand, MediaSnapshot, MonitorDescriptor, PinnedApp, SystemTelemetry, TextStats,
    TextTransformKind, analyze_text, fetch_lrclib_lyrics, transform_text,
};
use serde::Serialize;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Emitter, Manager, State};
use tokio_util::sync::CancellationToken;

use crate::audio::{AudioBridge, AudioCommand, spawn_audio_worker};
use crate::media_smtc::{MediaBridge, spawn_media_worker};
use crate::monitors::{ActivityHub, spawn_all_monitors};
use crate::stats::{SharedTelemetry, spawn_telemetry_worker};
use crate::window::{OverlayState, SharedOverlayState, init_overlay, list_monitors};

/// Shared Tauri application state. Locks are short-lived and never held across `.await`.
#[derive(Debug)]
struct AppState {
    store: Arc<Mutex<IslandStore>>,
    overlay: SharedOverlayState,
    last_external_hwnd: Arc<AtomicIsize>,
    media: MediaBridge,
    audio: AudioBridge,
    activity: Arc<ActivityHub>,
    telemetry: SharedTelemetry,
    cancel: CancellationToken,
}

/// Initial state delivered to the WebView on mount.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct BootstrapPayload {
    settings: IslandSettings,
    media: MediaSnapshot,
    audio: AudioState,
    activity: Activity,
    telemetry: SystemTelemetry,
    clipboard: Vec<ClipboardItem>,
    pinned_apps: Vec<PinnedApp>,
    monitors: Vec<MonitorDescriptor>,
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
fn get_bootstrap_state(state: State<'_, AppState>) -> Result<BootstrapPayload, String> {
    let (settings, clipboard, pinned_apps) = {
        let store = state
            .store
            .lock()
            .map_err(|_| "store lock poisoned".to_owned())?;
        let settings = store.load_settings().map_err(|e| e.to_string())?;
        let clipboard = store.list_clipboard(None, 60).map_err(|e| e.to_string())?;
        let pinned_apps = store.list_pinned_apps().map_err(|e| e.to_string())?;
        (settings, clipboard, pinned_apps)
    };

    let media = state.media.snapshot();
    let audio = state.audio.snapshot();
    let activity = state.activity.primary();
    let telemetry = state
        .telemetry
        .lock()
        .map(|guard| guard.clone())
        .unwrap_or_default();
    let monitors = list_monitors();

    Ok(BootstrapPayload {
        settings,
        media,
        audio,
        activity,
        telemetry,
        clipboard,
        pinned_apps,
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

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
fn set_audio_volume(percent: u8, state: State<'_, AppState>) {
    state.audio.send(AudioCommand::SetVolume(percent));
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
fn toggle_audio_mute(state: State<'_, AppState>) {
    state.audio.send(AudioCommand::ToggleMute);
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
fn set_audio_device(device_id: String, state: State<'_, AppState>) {
    state.audio.send(AudioCommand::SetDefaultDevice(device_id));
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
fn refresh_audio(state: State<'_, AppState>) {
    state.audio.send(AudioCommand::Refresh);
}

#[tauri::command]
async fn get_synced_lyrics(
    title: String,
    artist: String,
    album: String,
    duration_secs: Option<u64>,
    state: State<'_, AppState>,
) -> Result<Vec<LyricLine>, String> {
    let track_key = format!(
        "{}|{}",
        title.trim().to_ascii_lowercase(),
        artist.trim().to_ascii_lowercase()
    );

    // 1. Check local SQLite cache first without holding the lock across any `.await`.
    let cached = {
        let store = state
            .store
            .lock()
            .map_err(|_| "store lock poisoned".to_owned())?;
        store
            .load_cached_lyrics(&track_key)
            .map_err(|e| e.to_string())?
    };
    if let Some(lines) = cached {
        return Ok(lines);
    }

    // 2. Fetch remotely from LRCLIB (async, zero locks held).
    let fetched = fetch_lrclib_lyrics(&title, &artist, &album, duration_secs)
        .await
        .unwrap_or_default();

    // 3. Persist locally so repeated plays make zero network requests.
    if !fetched.is_empty()
        && let Ok(store) = state.store.lock()
    {
        let _ = store.save_cached_lyrics(&track_key, &fetched);
    }

    Ok(fetched)
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
fn list_clipboard(
    query: Option<String>,
    state: State<'_, AppState>,
) -> Result<Vec<ClipboardItem>, String> {
    state
        .store
        .lock()
        .map_err(|_| "store lock poisoned".to_owned())?
        .list_clipboard(query.as_deref(), 80)
        .map_err(|e| e.to_string())
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
fn paste_clipboard_item(text: String, state: State<'_, AppState>) -> Result<(), String> {
    if let Ok(mut overlay) = state.overlay.lock() {
        overlay.typing_focus = false;
    }
    clipboard_win::paste_text_without_stealing_focus(&text, &state.last_external_hwnd)
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
fn toggle_clipboard_pin(id: i64, state: State<'_, AppState>) -> Result<Vec<ClipboardItem>, String> {
    let store = state
        .store
        .lock()
        .map_err(|_| "store lock poisoned".to_owned())?;
    store
        .toggle_clipboard_pin(ClipId(id))
        .map_err(|e| e.to_string())?;
    store.list_clipboard(None, 80).map_err(|e| e.to_string())
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
fn delete_clipboard_item(
    id: i64,
    state: State<'_, AppState>,
) -> Result<Vec<ClipboardItem>, String> {
    let store = state
        .store
        .lock()
        .map_err(|_| "store lock poisoned".to_owned())?;
    store
        .delete_clipboard_item(ClipId(id))
        .map_err(|e| e.to_string())?;
    store.list_clipboard(None, 80).map_err(|e| e.to_string())
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
fn clear_unpinned_clipboard(state: State<'_, AppState>) -> Result<Vec<ClipboardItem>, String> {
    let store = state
        .store
        .lock()
        .map_err(|_| "store lock poisoned".to_owned())?;
    store
        .clear_unpinned_clipboard()
        .map_err(|e| e.to_string())?;
    store.list_clipboard(None, 80).map_err(|e| e.to_string())
}

#[tauri::command]
fn strip_clipboard_plain_text() -> Result<bool, String> {
    clipboard_win::strip_clipboard_to_plain_text()
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
fn transform_text_tool(input: String, kind: TextTransformKind) -> Result<String, String> {
    transform_text(&input, kind).map_err(|e| e.to_string())
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
fn analyze_text_tool(input: String) -> TextStats {
    analyze_text(&input)
}

#[tauri::command]
async fn pick_and_pin_app(state: State<'_, AppState>) -> Result<Vec<PinnedApp>, String> {
    let picked = tokio::task::spawn_blocking(|| {
        let (name, path) = dock::pick_app_file()?;
        let icon = dock::extract_icon_data_url(&path);
        Some((name, path, icon))
    })
    .await
    .map_err(|e| format!("file picker task failed: {e}"))?;

    let store = state
        .store
        .lock()
        .map_err(|_| "store lock poisoned".to_owned())?;

    if let Some((name, path, icon)) = picked {
        store
            .add_pinned_app(&name, &path, icon.as_deref())
            .map_err(|e| e.to_string())?;
    }

    store.list_pinned_apps().map_err(|e| e.to_string())
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
fn launch_pinned_app(id: i64, state: State<'_, AppState>) -> Result<(), String> {
    let target_path = {
        let store = state
            .store
            .lock()
            .map_err(|_| "store lock poisoned".to_owned())?;
        store
            .find_pinned_app_path(id)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "pinned app not found".to_owned())?
    };
    dock::launch_app(&target_path)
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
fn remove_pinned_app(id: i64, state: State<'_, AppState>) -> Result<Vec<PinnedApp>, String> {
    let store = state
        .store
        .lock()
        .map_err(|_| "store lock poisoned".to_owned())?;
    store.remove_pinned_app(id).map_err(|e| e.to_string())?;
    store.list_pinned_apps().map_err(|e| e.to_string())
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

fn database_path(app: &AppHandle) -> Result<PathBuf, std::io::Error> {
    if let Ok(dir) = app.path().app_local_data_dir() {
        return Ok(dir.join("island.db"));
    }
    if let Some(local_app_data) = std::env::var_os("LOCALAPPDATA") {
        return Ok(PathBuf::from(local_app_data)
            .join("dev.thimira.windows-dynamic-island")
            .join("island.db"));
    }
    if let Some(profile) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) {
        return Ok(PathBuf::from(profile)
            .join(".windows-dynamic-island")
            .join("island.db"));
    }
    Err(std::io::Error::new(
        std::io::ErrorKind::NotFound,
        "unable to resolve private local data directory for island.db",
    ))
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

            let db_path = database_path(&app_handle)?;
            let store_inner = IslandStore::open(&db_path).map_err(|err| {
                tracing::error!(error = %err, "failed to open local sqlite database");
                std::io::Error::other(err.to_string())
            })?;
            dock::seed_defaults_if_empty(&store_inner);
            let initial_settings = store_inner.load_settings().unwrap_or_default();
            let store = Arc::new(Mutex::new(store_inner));

            let overlay = Arc::new(Mutex::new(OverlayState {
                auto_hide_fullscreen: initial_settings.auto_hide_fullscreen,
                preferred_monitor: initial_settings.preferred_monitor,
                ..Default::default()
            }));
            let last_external_hwnd = Arc::new(AtomicIsize::new(0));
            let activity = ActivityHub::new(app_handle.clone());

            let media =
                spawn_media_worker(app_handle.clone(), Arc::clone(&activity), cancel.clone());
            let audio = spawn_audio_worker(app_handle.clone(), cancel.clone());
            let telemetry = spawn_telemetry_worker(app_handle.clone(), cancel.clone());
            clipboard_win::spawn_clipboard_listener(
                app_handle.clone(),
                Arc::clone(&store),
                cancel.clone(),
            );
            spawn_all_monitors(Arc::clone(&activity), cancel.clone());

            if let Some(island_win) = app.get_webview_window("island") {
                init_overlay(
                    app_handle.clone(),
                    &island_win,
                    Arc::clone(&overlay),
                    Arc::clone(&last_external_hwnd),
                    cancel.clone(),
                );
            } else {
                tracing::warn!("main 'island' webview window not found during setup");
            }

            if let Err(err) = setup_tray(&app_handle, cancel.clone()) {
                tracing::warn!(error = %err, "system tray initialization skipped");
            }

            app.manage(AppState {
                store,
                overlay,
                last_external_hwnd,
                media,
                audio,
                activity,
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
            set_audio_volume,
            toggle_audio_mute,
            set_audio_device,
            refresh_audio,
            get_synced_lyrics,
            list_clipboard,
            paste_clipboard_item,
            toggle_clipboard_pin,
            delete_clipboard_item,
            clear_unpinned_clipboard,
            strip_clipboard_plain_text,
            transform_text_tool,
            analyze_text_tool,
            pick_and_pin_app,
            launch_pinned_app,
            remove_pinned_app,
            get_monitors,
            quit_app,
        ]);

    if let Err(err) = builder.run(tauri::generate_context!()) {
        tracing::error!(error = %err, "fatal error while running tauri application");
    }
}
