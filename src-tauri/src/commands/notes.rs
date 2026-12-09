//! Notes, Pomodoro timer, and natural-language reminder IPC commands.

use island_core::{
    FolderId, NoteFolder, NoteId, NoteItem, ReminderId, ReminderItem, TimerSnapshot,
    parse_natural_reminder,
};
use tauri::State;

use crate::state::AppState;

const MAX_NOTE_TITLE_CHARS: usize = 256;
const MAX_NOTE_CONTENT_BYTES: usize = 256 * 1024;

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
pub fn create_note_folder(
    name: String,
    state: State<'_, AppState>,
) -> Result<Vec<NoteFolder>, String> {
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
pub fn delete_note_folder(id: i64, state: State<'_, AppState>) -> Result<Vec<NoteFolder>, String> {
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
pub fn load_folder_note(folder_id: i64, state: State<'_, AppState>) -> Result<NoteItem, String> {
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
pub fn save_note(
    id: i64,
    title: String,
    content: String,
    state: State<'_, AppState>,
) -> Result<NoteItem, String> {
    if content.len() > MAX_NOTE_CONTENT_BYTES {
        return Err("note content exceeds 256 KB limit".into());
    }
    let clamped_title: String = title.chars().take(MAX_NOTE_TITLE_CHARS).collect();
    let store = state
        .store
        .lock()
        .map_err(|_| "store lock poisoned".to_owned())?;
    store
        .save_note(NoteId(id), &clamped_title, &content)
        .map_err(|e| e.to_string())
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
pub fn timer_start(state: State<'_, AppState>) -> TimerSnapshot {
    state.scheduler.start_or_resume()
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
pub fn timer_pause(state: State<'_, AppState>) -> TimerSnapshot {
    state.scheduler.pause()
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
pub fn timer_add_minute(minutes: u64, state: State<'_, AppState>) -> TimerSnapshot {
    state.scheduler.add_minutes(minutes)
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
pub fn timer_reset(state: State<'_, AppState>) -> TimerSnapshot {
    state.scheduler.reset()
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
pub fn timer_set_preset(minutes: u64, state: State<'_, AppState>) -> TimerSnapshot {
    state.scheduler.set_preset_minutes(minutes)
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
pub fn dismiss_timer_alert(state: State<'_, AppState>) {
    state.scheduler.dismiss_alert();
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
pub fn create_natural_reminder(
    input: String,
    state: State<'_, AppState>,
) -> Result<Vec<ReminderItem>, String> {
    let now = chrono::Local::now();
    let parsed = parse_natural_reminder(&input, now).ok_or_else(|| {
        "Include a time, e.g. \"Call mum tomorrow at 9\" or \"Review PR in 25 min\"".to_owned()
    })?;
    let reminders = {
        let store = state
            .store
            .lock()
            .map_err(|_| "store lock poisoned".to_owned())?;
        let _ = store
            .add_reminder(&parsed.title, parsed.due_at)
            .map_err(|e| e.to_string())?;
        store.list_reminders().map_err(|e| e.to_string())?
    };
    state.scheduler.refresh_next_due(&state.store);
    Ok(reminders)
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
pub fn toggle_reminder_done(
    id: i64,
    completed: bool,
    state: State<'_, AppState>,
) -> Result<Vec<ReminderItem>, String> {
    state.scheduler.clear_alerted_reminder(ReminderId(id));
    let reminders = {
        let store = state
            .store
            .lock()
            .map_err(|_| "store lock poisoned".to_owned())?;
        store
            .set_reminder_completed(ReminderId(id), completed)
            .map_err(|e| e.to_string())?;
        store.list_reminders().map_err(|e| e.to_string())?
    };
    state.scheduler.refresh_next_due(&state.store);
    Ok(reminders)
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
pub fn snooze_reminder(
    id: i64,
    minutes: i64,
    state: State<'_, AppState>,
) -> Result<Vec<ReminderItem>, String> {
    state.scheduler.clear_alerted_reminder(ReminderId(id));
    let new_due = chrono::Utc::now().timestamp() + minutes.clamp(1, 1440) * 60;
    let reminders = {
        let store = state
            .store
            .lock()
            .map_err(|_| "store lock poisoned".to_owned())?;
        store
            .snooze_reminder(ReminderId(id), new_due)
            .map_err(|e| e.to_string())?;
        store.list_reminders().map_err(|e| e.to_string())?
    };
    state.scheduler.refresh_next_due(&state.store);
    Ok(reminders)
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
pub fn delete_reminder(id: i64, state: State<'_, AppState>) -> Result<Vec<ReminderItem>, String> {
    state.scheduler.clear_alerted_reminder(ReminderId(id));
    let reminders = {
        let store = state
            .store
            .lock()
            .map_err(|_| "store lock poisoned".to_owned())?;
        store
            .delete_reminder(ReminderId(id))
            .map_err(|e| e.to_string())?;
        store.list_reminders().map_err(|e| e.to_string())?
    };
    state.scheduler.refresh_next_due(&state.store);
    Ok(reminders)
}
