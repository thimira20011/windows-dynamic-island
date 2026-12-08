//! Tauri v2 application bootstrap, typed IPC commands, system tray, and graceful shutdown.

mod audio;
mod clipboard_win;
mod dock;
mod media_smtc;
mod monitors;
mod scheduler;
mod shelf_ole;
mod startup;
mod stats;
mod window;

use std::path::PathBuf;
use std::sync::atomic::AtomicIsize;
use std::sync::{Arc, Mutex};

use island_core::{
    Activity, ActivityKey, AudioState, ClipId, ClipboardItem, FolderId, HitRect, IslandSettings,
    IslandStore, LyricLine, MediaCommand, MediaSnapshot, MonitorDescriptor, NoteFolder, NoteId,
    NoteItem, PinnedApp, ReminderId, ReminderItem, ShelfItem, SystemTelemetry, TextStats,
    TextTransformKind, TimerSnapshot, analyze_text, fetch_lrclib_lyrics, parse_natural_reminder,
    transform_text,
};
use serde::Serialize;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, DragDropEvent, Emitter, Manager, State, WindowEvent};
use tokio_util::sync::CancellationToken;

use crate::audio::{AudioBridge, AudioCommand, spawn_audio_worker};
use crate::media_smtc::{MediaBridge, spawn_media_worker};
use crate::monitors::{ActivityHub, spawn_all_monitors};
use crate::scheduler::SchedulerHandle;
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
    scheduler: SchedulerHandle,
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
    shelf_items: Vec<ShelfItem>,
    note_folders: Vec<NoteFolder>,
    active_note: Option<NoteItem>,
    reminders: Vec<ReminderItem>,
    timer: TimerSnapshot,
    monitors: Vec<MonitorDescriptor>,
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
fn get_bootstrap_state(state: State<'_, AppState>) -> Result<BootstrapPayload, String> {
    let (settings, clipboard, pinned_apps, shelf_items, note_folders, active_note, reminders) = {
        let store = state
            .store
            .lock()
            .map_err(|_| "store lock poisoned".to_owned())?;
        let settings = store.load_settings().map_err(|e| e.to_string())?;
        let clipboard = store.list_clipboard(None, 60).map_err(|e| e.to_string())?;
        let pinned_apps = store.list_pinned_apps().map_err(|e| e.to_string())?;
        let shelf_items = store.list_shelf_items().map_err(|e| e.to_string())?;
        let note_folders = store.list_note_folders().map_err(|e| e.to_string())?;
        let active_note = if let Some(first) = note_folders.first() {
            store.load_or_create_folder_note(first.id).ok()
        } else {
            None
        };
        let reminders = store.list_reminders().map_err(|e| e.to_string())?;
        (
            settings,
            clipboard,
            pinned_apps,
            shelf_items,
            note_folders,
            active_note,
            reminders,
        )
    };

    let media = state.media.snapshot();
    let audio = state.audio.snapshot();
    let activity = state.activity.primary();
    let timer = state.scheduler.snapshot();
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
        shelf_items,
        note_folders,
        active_note,
        reminders,
        timer,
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

// -----------------------------------------------------------------------------
// Phase 4: Drag-and-Drop File Shelf Commands
// -----------------------------------------------------------------------------

fn sync_shelf_activity(hub: &ActivityHub, count: usize) {
    if count > 0 {
        hub.upsert(ActivityKey::Shelf, Activity::Shelf { count });
    } else {
        hub.remove(ActivityKey::Shelf);
    }
}

fn add_paths_to_shelf(
    paths: &[String],
    store: &Arc<Mutex<IslandStore>>,
    hub: &ActivityHub,
    app: &AppHandle,
) -> Result<Vec<ShelfItem>, String> {
    let valid: Vec<(String, String, u64)> = paths
        .iter()
        .filter_map(|raw| shelf_ole::inspect_local_shelf_path(raw))
        .collect();

    let items = {
        let guard = store.lock().map_err(|_| "store lock poisoned".to_owned())?;
        for (clean_path, name, size) in valid {
            guard
                .add_shelf_item(&clean_path, &name, size)
                .map_err(|e| e.to_string())?;
        }
        guard.list_shelf_items().map_err(|e| e.to_string())?
    };

    sync_shelf_activity(hub, items.len());
    let _ = app.emit("island://shelf-update", &items);
    Ok(items)
}

#[tauri::command]
async fn pick_and_add_shelf_files(
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<Vec<ShelfItem>, String> {
    let picked = tokio::task::spawn_blocking(shelf_ole::pick_shelf_files)
        .await
        .map_err(|e| format!("file picker failed: {e}"))?;
    if picked.is_empty() {
        let guard = state
            .store
            .lock()
            .map_err(|_| "store lock poisoned".to_owned())?;
        return guard.list_shelf_items().map_err(|e| e.to_string());
    }
    add_paths_to_shelf(&picked, &state.store, &state.activity, &app)
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
fn remove_shelf_item(
    id: i64,
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<Vec<ShelfItem>, String> {
    let items = {
        let store = state
            .store
            .lock()
            .map_err(|_| "store lock poisoned".to_owned())?;
        store.remove_shelf_item(id).map_err(|e| e.to_string())?;
        store.list_shelf_items().map_err(|e| e.to_string())?
    };
    sync_shelf_activity(&state.activity, items.len());
    let _ = app.emit("island://shelf-update", &items);
    Ok(items)
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
fn clear_shelf_items(state: State<'_, AppState>, app: AppHandle) -> Result<Vec<ShelfItem>, String> {
    {
        let store = state
            .store
            .lock()
            .map_err(|_| "store lock poisoned".to_owned())?;
        store.clear_shelf_items().map_err(|e| e.to_string())?;
    }
    sync_shelf_activity(&state.activity, 0);
    let empty: Vec<ShelfItem> = Vec::new();
    let _ = app.emit("island://shelf-update", &empty);
    Ok(empty)
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
fn reveal_shelf_item(id: i64, state: State<'_, AppState>) -> Result<(), String> {
    let path = {
        let store = state
            .store
            .lock()
            .map_err(|_| "store lock poisoned".to_owned())?;
        store
            .find_shelf_item_path(id)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "shelf item not found".to_owned())?
    };
    shelf_ole::reveal_in_explorer(&path)
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
fn start_shelf_drag(id: i64, state: State<'_, AppState>) -> Result<(), String> {
    let path = {
        let store = state
            .store
            .lock()
            .map_err(|_| "store lock poisoned".to_owned())?;
        store
            .find_shelf_item_path(id)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "shelf item not found".to_owned())?
    };
    shelf_ole::start_native_drag_out(&path)
}

// -----------------------------------------------------------------------------
// Phase 5: Notes, Pomodoro Timer & Natural-Language Reminder Commands
// -----------------------------------------------------------------------------

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
fn create_note_folder(name: String, state: State<'_, AppState>) -> Result<Vec<NoteFolder>, String> {
    let store = state
        .store
        .lock()
        .map_err(|_| "store lock poisoned".to_owned())?;
    let _ = store.create_note_folder(&name).map_err(|e| e.to_string())?;
    store.list_note_folders().map_err(|e| e.to_string())
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
fn delete_note_folder(id: i64, state: State<'_, AppState>) -> Result<Vec<NoteFolder>, String> {
    let store = state
        .store
        .lock()
        .map_err(|_| "store lock poisoned".to_owned())?;
    store
        .delete_note_folder(FolderId(id))
        .map_err(|e| e.to_string())?;
    store.list_note_folders().map_err(|e| e.to_string())
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
fn load_folder_note(folder_id: i64, state: State<'_, AppState>) -> Result<NoteItem, String> {
    let store = state
        .store
        .lock()
        .map_err(|_| "store lock poisoned".to_owned())?;
    store
        .load_or_create_folder_note(FolderId(folder_id))
        .map_err(|e| e.to_string())
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
fn save_note(
    id: i64,
    title: String,
    content: String,
    state: State<'_, AppState>,
) -> Result<NoteItem, String> {
    let store = state
        .store
        .lock()
        .map_err(|_| "store lock poisoned".to_owned())?;
    store
        .save_note(NoteId(id), &title, &content)
        .map_err(|e| e.to_string())
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
fn timer_start(state: State<'_, AppState>) -> TimerSnapshot {
    state.scheduler.start_or_resume()
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
fn timer_pause(state: State<'_, AppState>) -> TimerSnapshot {
    state.scheduler.pause()
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
fn timer_add_minute(minutes: u64, state: State<'_, AppState>) -> TimerSnapshot {
    state.scheduler.add_minutes(minutes)
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
fn timer_reset(state: State<'_, AppState>) -> TimerSnapshot {
    state.scheduler.reset()
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
fn timer_set_preset(minutes: u64, state: State<'_, AppState>) -> TimerSnapshot {
    state.scheduler.set_preset_minutes(minutes)
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
fn dismiss_timer_alert(state: State<'_, AppState>) {
    state.scheduler.dismiss_alert();
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
fn create_natural_reminder(
    input: String,
    state: State<'_, AppState>,
) -> Result<Vec<ReminderItem>, String> {
    let now = chrono::Local::now();
    let parsed = parse_natural_reminder(&input, now).ok_or_else(|| {
        "Include a time, e.g. \"Call mum tomorrow at 9\" or \"Review PR in 25 min\"".to_owned()
    })?;
    let store = state
        .store
        .lock()
        .map_err(|_| "store lock poisoned".to_owned())?;
    let _ = store
        .add_reminder(&parsed.title, parsed.due_at)
        .map_err(|e| e.to_string())?;
    store.list_reminders().map_err(|e| e.to_string())
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
fn toggle_reminder_done(
    id: i64,
    completed: bool,
    state: State<'_, AppState>,
) -> Result<Vec<ReminderItem>, String> {
    state.scheduler.clear_alerted_reminder(ReminderId(id));
    let store = state
        .store
        .lock()
        .map_err(|_| "store lock poisoned".to_owned())?;
    store
        .set_reminder_completed(ReminderId(id), completed)
        .map_err(|e| e.to_string())?;
    store.list_reminders().map_err(|e| e.to_string())
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
fn snooze_reminder(
    id: i64,
    minutes: i64,
    state: State<'_, AppState>,
) -> Result<Vec<ReminderItem>, String> {
    state.scheduler.clear_alerted_reminder(ReminderId(id));
    let new_due = chrono::Utc::now().timestamp() + minutes.clamp(1, 1440) * 60;
    let store = state
        .store
        .lock()
        .map_err(|_| "store lock poisoned".to_owned())?;
    store
        .snooze_reminder(ReminderId(id), new_due)
        .map_err(|e| e.to_string())?;
    store.list_reminders().map_err(|e| e.to_string())
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
fn delete_reminder(id: i64, state: State<'_, AppState>) -> Result<Vec<ReminderItem>, String> {
    state.scheduler.clear_alerted_reminder(ReminderId(id));
    let store = state
        .store
        .lock()
        .map_err(|_| "store lock poisoned".to_owned())?;
    store
        .delete_reminder(ReminderId(id))
        .map_err(|e| e.to_string())?;
    store.list_reminders().map_err(|e| e.to_string())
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
            let initial_shelf_count = store_inner.list_shelf_items().map(|v| v.len()).unwrap_or(0);
            let store = Arc::new(Mutex::new(store_inner));

            let overlay = Arc::new(Mutex::new(OverlayState {
                auto_hide_fullscreen: initial_settings.auto_hide_fullscreen,
                preferred_monitor: initial_settings.preferred_monitor,
                ..Default::default()
            }));
            let last_external_hwnd = Arc::new(AtomicIsize::new(0));
            let activity = ActivityHub::new(app_handle.clone());
            sync_shelf_activity(&activity, initial_shelf_count);

            let media =
                spawn_media_worker(app_handle.clone(), Arc::clone(&activity), cancel.clone());
            let audio = spawn_audio_worker(app_handle.clone(), cancel.clone());
            let telemetry = spawn_telemetry_worker(app_handle.clone(), cancel.clone());
            let scheduler = SchedulerHandle::spawn(
                app_handle.clone(),
                Arc::clone(&store),
                Arc::clone(&activity),
                cancel.clone(),
            );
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

                // Native OS drag-and-drop onto the island stages dropped files straight to the Shelf.
                let drop_app = app_handle.clone();
                let drop_store = Arc::clone(&store);
                let drop_hub = Arc::clone(&activity);
                island_win.on_window_event(move |event| {
                    if let WindowEvent::DragDrop(dd) = event {
                        match dd {
                            DragDropEvent::Enter { .. } => {
                                let _ = drop_app.emit("island://shelf-drag-hover", true);
                            }
                            DragDropEvent::Leave => {
                                let _ = drop_app.emit("island://shelf-drag-hover", false);
                            }
                            DragDropEvent::Drop { paths, .. } => {
                                let _ = drop_app.emit("island://shelf-drag-hover", false);
                                let raw_paths: Vec<String> = paths
                                    .iter()
                                    .map(|p| p.to_string_lossy().into_owned())
                                    .collect();
                                let _ = add_paths_to_shelf(
                                    &raw_paths,
                                    &drop_store,
                                    &drop_hub,
                                    &drop_app,
                                );
                            }
                            _ => {}
                        }
                    }
                });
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
                scheduler,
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
            pick_and_add_shelf_files,
            remove_shelf_item,
            clear_shelf_items,
            reveal_shelf_item,
            start_shelf_drag,
            create_note_folder,
            delete_note_folder,
            load_folder_note,
            save_note,
            timer_start,
            timer_pause,
            timer_add_minute,
            timer_reset,
            timer_set_preset,
            dismiss_timer_alert,
            create_natural_reminder,
            toggle_reminder_done,
            snooze_reminder,
            delete_reminder,
            get_monitors,
            quit_app,
        ]);

    if let Err(err) = builder.run(tauri::generate_context!()) {
        tracing::error!(error = %err, "fatal error while running tauri application");
    }
}
