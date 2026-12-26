//! Media transport, WASAPI audio control, and cached synced lyrics IPC commands.

use island_core::{AppAudioSession, LyricLine, MediaCommand, fetch_lrclib_lyrics};
use tauri::State;

use crate::audio::AudioCommand;
use crate::state::AppState;

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
pub fn send_media_command(command: MediaCommand, state: State<'_, AppState>) {
    state.media.send(command);
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
pub fn set_audio_volume(percent: u8, state: State<'_, AppState>) {
    state.audio.send(AudioCommand::SetVolume(percent.min(100)));
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
pub fn adjust_audio_volume(delta: i8, state: State<'_, AppState>) {
    state
        .audio
        .send(AudioCommand::AdjustVolume(delta.clamp(-25, 25)));
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
pub fn toggle_audio_mute(state: State<'_, AppState>) {
    state.audio.send(AudioCommand::ToggleMute);
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
pub fn toggle_mic_mute(state: State<'_, AppState>) {
    state.audio.send(AudioCommand::ToggleMicMute);
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
pub fn set_audio_device(device_id: String, state: State<'_, AppState>) {
    state.audio.send(AudioCommand::SetDefaultDevice(device_id));
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
pub fn cycle_audio_output(state: State<'_, AppState>) {
    state.audio.send(AudioCommand::CycleDefaultDeviceWithHud);
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
pub fn refresh_audio(state: State<'_, AppState>) {
    state.audio.send(AudioCommand::Refresh);
}

#[tauri::command]
pub async fn list_audio_sessions(
    state: State<'_, AppState>,
) -> Result<Vec<AppAudioSession>, String> {
    let bridge = state.audio.clone();
    tokio::task::spawn_blocking(move || bridge.list_app_sessions())
        .await
        .map_err(|e| format!("audio sessions task failed: {e}"))
}

#[tauri::command]
pub async fn set_app_session_volume(
    pid: u32,
    percent: u8,
    state: State<'_, AppState>,
) -> Result<Vec<AppAudioSession>, String> {
    let bridge = state.audio.clone();
    tokio::task::spawn_blocking(move || bridge.set_app_session_volume(pid, percent))
        .await
        .map_err(|e| format!("set app volume task failed: {e}"))
}

#[tauri::command]
pub async fn toggle_app_session_mute(
    pid: u32,
    state: State<'_, AppState>,
) -> Result<Vec<AppAudioSession>, String> {
    let bridge = state.audio.clone();
    tokio::task::spawn_blocking(move || bridge.toggle_app_session_mute(pid))
        .await
        .map_err(|e| format!("toggle app mute task failed: {e}"))
}

#[tauri::command]
pub async fn get_synced_lyrics(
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
