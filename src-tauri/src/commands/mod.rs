//! Modular Tauri v2 IPC command handlers grouped by domain.

pub mod ai;
pub mod capture;
pub mod clipboard;
pub mod media;
pub mod notes;
pub mod system;

use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};

use island_core::{
    Activity, ActivityKey, AudioState, ClipboardItem, HitRect, IslandSettings, IslandStore,
    KeepAwakeSnapshot, MediaSnapshot, MonitorDescriptor, NoteFolder, NoteItem, PinnedApp,
    RecordingStatus, ReminderItem, ShelfItem, SystemTelemetry, TimerSnapshot,
};
use serde::Serialize;
use tauri::{AppHandle, Emitter, State};

use crate::monitors::ActivityHub;
use crate::state::AppState;
use crate::window::{
    CANVAS_HEIGHT, CANVAS_WIDTH, cleanup_appbar, list_monitors, set_webview_memory_low,
    trim_process_working_set,
};
use crate::{shelf_ole, startup, toggles};

/// Initial state delivered to the WebView on mount.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BootstrapPayload {
    pub settings: IslandSettings,
    pub media: MediaSnapshot,
    pub audio: AudioState,
    pub activity: Activity,
    pub telemetry: SystemTelemetry,
    pub clipboard: Vec<ClipboardItem>,
    pub clipboard_count: usize,
    pub pinned_apps: Vec<PinnedApp>,
    pub shelf_items: Vec<ShelfItem>,
    pub note_folders: Vec<NoteFolder>,
    pub active_note: Option<NoteItem>,
    pub reminders: Vec<ReminderItem>,
    pub timer: TimerSnapshot,
    pub keep_awake: KeepAwakeSnapshot,
    pub recording: RecordingStatus,
    pub monitors: Vec<MonitorDescriptor>,
    pub windows_dark_mode: bool,
}

pub fn sync_shelf_activity(hub: &ActivityHub, count: usize) {
    if count > 0 {
        hub.upsert(ActivityKey::Shelf, Activity::Shelf { count });
    } else {
        hub.remove(ActivityKey::Shelf);
    }
}

pub fn add_paths_to_shelf(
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

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
pub fn get_bootstrap_state(state: State<'_, AppState>) -> Result<BootstrapPayload, String> {
    let (settings, clipboard_count, pinned_apps, shelf_items, note_folders, active_note, reminders) = {
        let store = state
            .store
            .lock()
            .map_err(|_| "store lock poisoned".to_owned())?;
        let settings = store.load_settings().map_err(|e| e.to_string())?;
        // Lazy-load clipboard text/image thumbnails only when opening the Clipboard tab to trim
        // idle WebView2 JS heap; send only the badge count on cold boot.
        let clipboard_count = store.count_clipboard().unwrap_or(0);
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
            clipboard_count,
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
    let keep_awake = state.scheduler.keep_awake_snapshot();
    let recording = state.capture.recording_status();
    let telemetry = state
        .telemetry
        .lock()
        .map(|guard| guard.clone())
        .unwrap_or_default();
    let monitors = list_monitors();
    let windows_dark_mode = toggles::is_windows_dark_mode();

    Ok(BootstrapPayload {
        settings,
        media,
        audio,
        activity,
        telemetry,
        clipboard: Vec::new(),
        clipboard_count,
        pinned_apps,
        shelf_items,
        note_folders,
        active_note,
        reminders,
        timer,
        keep_awake,
        recording,
        monitors,
        windows_dark_mode,
    })
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
pub fn update_settings(
    settings: IslandSettings,
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<IslandSettings, String> {
    let (prev_launch_at_login, saved, evicted_clips) = {
        let store = state
            .store
            .lock()
            .map_err(|_| "settings store lock poisoned".to_owned())?;
        let prev = store.load_settings().unwrap_or_default();
        let saved = store.save_settings(&settings).map_err(|e| e.to_string())?;
        let evicted = saved
            .clipboard_retention_hours
            .and_then(|h| store.prune_expired_clipboard(h).ok())
            .unwrap_or_default();
        (prev.launch_at_login, saved, evicted)
    };
    for old_asset in evicted_clips {
        let _ = std::fs::remove_file(old_asset);
    }

    state.flags.sync_from_settings(&saved);

    if let Ok(mut overlay) = state.overlay.lock() {
        overlay.auto_hide_fullscreen = saved.auto_hide_fullscreen;
        overlay.tab_bar_protection = saved.tab_bar_protection;
        overlay.scale = saved.scale;
        if overlay.anchor != saved.anchor {
            overlay.anchor = saved.anchor;
            overlay.position_dirty = true;
        }
        if overlay.preferred_monitor != saved.preferred_monitor {
            overlay
                .preferred_monitor
                .clone_from(&saved.preferred_monitor);
            overlay.position_dirty = true;
        }
        if overlay.follow_active_monitor != saved.follow_active_monitor {
            overlay.follow_active_monitor = saved.follow_active_monitor;
            overlay.position_dirty = true;
        }
        overlay.auto_keep_awake_apps = saved.auto_keep_awake_apps;
    }

    state.hotkeys.configure(
        &saved.command_shortcut,
        saved.quick_tool_hotkeys,
        &saved.tool_hotkeys,
    );
    state.calendar.configure(saved.calendar_ics_url.clone());

    if prev_launch_at_login != saved.launch_at_login
        && let Err(err) = startup::set_launch_at_login(saved.launch_at_login)
    {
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
pub fn set_hit_region(rect: HitRect, state: State<'_, AppState>) {
    let sanitize = |v: f32, max: f32| {
        if v.is_finite() {
            v.clamp(0.0, max)
        } else {
            0.0
        }
    };
    let x = sanitize(rect.x, CANVAS_WIDTH);
    let y = sanitize(rect.y, CANVAS_HEIGHT);
    let width = sanitize(rect.width, (CANVAS_WIDTH - x).max(0.0));
    let height = sanitize(rect.height, (CANVAS_HEIGHT - y).max(0.0));

    if let Ok(mut overlay) = state.overlay.lock() {
        overlay.hit_rect = HitRect {
            x,
            y,
            width,
            height,
        };
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
pub fn set_typing_focus(active: bool, state: State<'_, AppState>) {
    if let Ok(mut overlay) = state.overlay.lock() {
        overlay.typing_focus = active;
    }
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
pub fn set_island_visibility(
    expanded: bool,
    stealth: bool,
    idle_low_mem: Option<bool>,
    state: State<'_, AppState>,
    app: AppHandle,
) {
    state
        .flags
        .island_expanded
        .store(expanded, Ordering::Release);
    let was_stealth = state
        .flags
        .stealth_collapsed
        .swap(stealth, Ordering::AcqRel);
    let collapsed_idle = idle_low_mem.unwrap_or(false);
    let low_mem = !expanded
        && (stealth || collapsed_idle || state.flags.is_hidden() || state.flags.is_screen_locked());
    set_webview_memory_low(&app, low_mem);
    if (stealth && !was_stealth) || (!expanded && collapsed_idle) {
        if let Ok(store) = state.store.try_lock() {
            store.shrink_memory();
        }
        state.commands.evict_cache();
        trim_process_working_set();
    }
}

#[tauri::command]
pub fn get_monitors() -> Vec<MonitorDescriptor> {
    list_monitors()
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
pub fn quit_app(state: State<'_, AppState>, app: AppHandle) {
    if let Ok(store) = state.store.lock() {
        store.compact_wal();
    }
    state.cancel.cancel();
    cleanup_appbar();
    app.exit(0);
}
