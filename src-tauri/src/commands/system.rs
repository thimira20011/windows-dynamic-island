//! Quick Toggles, Weather, Command Bar, URL/Clipboard utilities, and Auto-Updater IPC commands.

use island_core::{
    BackupPinnedApp, CalcResult, IslandSettings, KeepAwakeSnapshot, PinnedApp, ProfileBackup,
    UpdateInfo, WeatherLocation, WeatherSnapshot, check_latest_release, evaluate_command_calc,
    fetch_open_meteo_weather, geolocate_city_by_ip, search_weather_cities,
};
use serde::Serialize;
use tauri::{AppHandle, Emitter, State};

use crate::command_bar::CommandAppEntry;
use crate::state::AppState;
use crate::toggles::QuickTogglesState;
use crate::{clipboard_win, command_bar, dock, startup, toggles, updater_win};

const WEATHER_CACHE_KEY: &str = "weather_cache";
const WEATHER_LOCATION_KEY: &str = "weather_location";
const WEATHER_TTL_SECS: i64 = 1800;

#[tauri::command]
pub async fn get_quick_toggles() -> Result<QuickTogglesState, String> {
    tokio::task::spawn_blocking(toggles::query_quick_toggles)
        .await
        .map_err(|e| format!("quick toggles query failed: {e}"))
}

#[tauri::command]
pub async fn set_quick_radio(kind: String, enabled: bool) -> Result<QuickTogglesState, String> {
    tokio::task::spawn_blocking(move || {
        toggles::set_radio_state(&kind, enabled)?;
        Ok(toggles::query_quick_toggles())
    })
    .await
    .map_err(|e| format!("radio toggle task failed: {e}"))?
}

#[tauri::command]
pub async fn set_windows_dark_mode(
    dark: bool,
    app: AppHandle,
) -> Result<QuickTogglesState, String> {
    let next = tokio::task::spawn_blocking(move || {
        toggles::set_windows_dark_mode(dark)?;
        Ok::<QuickTogglesState, String>(toggles::query_quick_toggles())
    })
    .await
    .map_err(|e| format!("dark mode toggle failed: {e}"))??;
    let _ = app.emit("island://system-theme", next.windows_dark_mode);
    Ok(next)
}

#[tauri::command]
pub async fn set_display_brightness(percent: u8) -> Result<u8, String> {
    tokio::task::spawn_blocking(move || toggles::set_display_brightness(percent))
        .await
        .map_err(|e| format!("brightness task failed: {e}"))?
}

#[tauri::command]
pub fn open_vpn_settings() -> Result<(), String> {
    toggles::open_vpn_settings()
}

#[tauri::command]
pub fn lock_workstation() -> Result<(), String> {
    toggles::lock_workstation()
}

#[tauri::command]
pub fn sleep_workstation() -> Result<(), String> {
    toggles::sleep_workstation()
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
pub fn set_keep_awake(
    active: bool,
    duration_mins: Option<u32>,
    state: State<'_, AppState>,
) -> KeepAwakeSnapshot {
    state.scheduler.set_keep_awake(active, duration_mins)
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
pub fn toggle_keep_awake(
    duration_mins: Option<u32>,
    state: State<'_, AppState>,
) -> KeepAwakeSnapshot {
    state.scheduler.toggle_keep_awake(duration_mins)
}

#[tauri::command]
pub async fn search_weather_locations(query: String) -> Result<Vec<WeatherLocation>, String> {
    search_weather_cities(&query)
        .await
        .map_err(|e| e.to_string())
}

/// Reads the locally cached weather snapshot from SQLite with zero outbound network requests.
#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
pub fn get_cached_weather(state: State<'_, AppState>) -> Result<Option<WeatherSnapshot>, String> {
    let store = state
        .store
        .lock()
        .map_err(|_| "store lock poisoned".to_owned())?;
    let cached = store
        .get_kv_raw(WEATHER_CACHE_KEY)
        .ok()
        .flatten()
        .and_then(|(json, _)| serde_json::from_str::<WeatherSnapshot>(&json).ok());
    Ok(cached)
}

#[tauri::command]
pub async fn get_weather_forecast(
    force_refresh: bool,
    state: State<'_, AppState>,
) -> Result<WeatherSnapshot, String> {
    let now = chrono::Utc::now().timestamp();

    // 1. Check 30-minute SQLite cache (never holds lock across `.await`).
    let (cached, saved_loc) =
        {
            let store = state
                .store
                .lock()
                .map_err(|_| "store lock poisoned".to_owned())?;
            let cached = store.get_kv_raw(WEATHER_CACHE_KEY).ok().flatten().and_then(
                |(json, updated_at)| {
                    serde_json::from_str::<WeatherSnapshot>(&json)
                        .ok()
                        .map(|snap| (snap, updated_at))
                },
            );
            let saved_loc = store
                .get_kv_raw(WEATHER_LOCATION_KEY)
                .ok()
                .flatten()
                .and_then(|(json, _)| serde_json::from_str::<WeatherLocation>(&json).ok());
            (cached, saved_loc)
        };

    if !force_refresh
        && let Some((snap, updated_at)) = &cached
        && now - *updated_at < WEATHER_TTL_SECS
    {
        return Ok(snap.clone());
    }

    // 2. Resolve location (saved -> IP geolocation -> default Colombo fallback).
    let location = if let Some(loc) = saved_loc {
        loc
    } else if let Some(geo) = geolocate_city_by_ip().await {
        if let Ok(json) = serde_json::to_string(&geo)
            && let Ok(store) = state.store.lock()
        {
            let _ = store.set_kv_raw(WEATHER_LOCATION_KEY, &json);
        }
        geo
    } else {
        WeatherLocation {
            name: "Colombo".into(),
            region: "Western".into(),
            country: "Sri Lanka".into(),
            latitude: 6.9271,
            longitude: 79.8612,
        }
    };

    // 3. Fetch fresh forecast from keyless Open-Meteo API & persist cache.
    match fetch_open_meteo_weather(&location).await {
        Ok(snap) => {
            if let Ok(json) = serde_json::to_string(&snap)
                && let Ok(store) = state.store.lock()
            {
                let _ = store.set_kv_raw(WEATHER_CACHE_KEY, &json);
            }
            Ok(snap)
        }
        Err(err) => {
            if let Some((stale, _)) = cached {
                Ok(stale)
            } else {
                Err(err.to_string())
            }
        }
    }
}

#[tauri::command]
pub async fn set_weather_location(
    location: WeatherLocation,
    state: State<'_, AppState>,
) -> Result<WeatherSnapshot, String> {
    {
        let json = serde_json::to_string(&location).map_err(|e| e.to_string())?;
        let store = state
            .store
            .lock()
            .map_err(|_| "store lock poisoned".to_owned())?;
        store
            .set_kv_raw(WEATHER_LOCATION_KEY, &json)
            .map_err(|e| e.to_string())?;
    }
    let snap = fetch_open_meteo_weather(&location)
        .await
        .map_err(|e| e.to_string())?;
    if let Ok(json) = serde_json::to_string(&snap)
        && let Ok(store) = state.store.lock()
    {
        let _ = store.set_kv_raw(WEATHER_CACHE_KEY, &json);
    }
    Ok(snap)
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
pub fn search_command_apps(query: String, state: State<'_, AppState>) -> Vec<CommandAppEntry> {
    state.commands.search(&query, 10)
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
pub fn launch_command_app(path: String, state: State<'_, AppState>) -> Result<(), String> {
    state.commands.launch_verified(&path)
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
pub fn eval_command_calc(input: String) -> Option<CalcResult> {
    evaluate_command_calc(&input)
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
pub fn copy_plain_text(text: String) -> Result<(), String> {
    clipboard_win::copy_text_to_clipboard(&text, true)
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
pub fn open_external_url(url: String) -> Result<(), String> {
    command_bar::open_http_url(&url)
}

#[tauri::command]
pub async fn check_for_updates() -> Result<UpdateInfo, String> {
    let current = env!("CARGO_PKG_VERSION");
    let install_kind = updater_win::detect_install_kind();
    check_latest_release(current, install_kind)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn install_app_update(
    download_url: String,
    asset_name: String,
    sha256_url: Option<String>,
    is_installer: bool,
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<(), String> {
    let cancel = state.cancel.clone();
    updater_win::download_and_install_update(
        &download_url,
        &asset_name,
        sha256_url.as_deref(),
        is_installer,
        &app,
        &cancel,
    )
    .await
}

/// Exports non-sensitive settings and pinned dock apps to a user-selected JSON backup file
/// (strictly excluding DPAPI AI keys, clipboard history, and notes).
#[tauri::command]
pub async fn export_profile_backup(state: State<'_, AppState>) -> Result<Option<String>, String> {
    let Some(target_path) = tokio::task::spawn_blocking(dock::pick_save_json_file)
        .await
        .map_err(|e| format!("save dialog failed: {e}"))?
    else {
        return Ok(None);
    };

    let json = {
        let store = state
            .store
            .lock()
            .map_err(|_| "store lock poisoned".to_owned())?;
        let settings = store.load_settings().map_err(|e| e.to_string())?;
        let pinned_apps = store
            .list_pinned_apps()
            .map_err(|e| e.to_string())?
            .into_iter()
            .map(|a| BackupPinnedApp {
                name: a.name,
                target_path: a.target_path,
            })
            .collect();
        let backup = ProfileBackup {
            version: ProfileBackup::CURRENT_VERSION,
            settings,
            pinned_apps,
        };
        backup.to_json_pretty().map_err(|e| e.to_string())?
    };

    let write_path = target_path.clone();
    tokio::task::spawn_blocking(move || std::fs::write(&write_path, json))
        .await
        .map_err(|e| format!("export write task failed: {e}"))?
        .map_err(|e| format!("unable to write backup file: {e}"))?;

    Ok(Some(target_path))
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportBackupResult {
    pub settings: IslandSettings,
    pub pinned_apps: Vec<PinnedApp>,
}

/// Imports and validates a JSON settings & dock profile backup from disk.
#[tauri::command]
pub async fn import_profile_backup(
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<Option<ImportBackupResult>, String> {
    let Some(src_path) = tokio::task::spawn_blocking(dock::pick_open_json_file)
        .await
        .map_err(|e| format!("open dialog failed: {e}"))?
    else {
        return Ok(None);
    };

    let raw = tokio::task::spawn_blocking(move || {
        let meta = std::fs::metadata(&src_path).map_err(|e| format!("unable to read file: {e}"))?;
        if meta.len() > ProfileBackup::MAX_JSON_BYTES as u64 {
            return Err("Backup file exceeds 512 KB size limit".to_owned());
        }
        std::fs::read_to_string(&src_path).map_err(|e| format!("unable to read backup: {e}"))
    })
    .await
    .map_err(|e| format!("import read task failed: {e}"))??;

    let parsed = ProfileBackup::from_json(&raw)?;

    // Resolve icons for existing local pinned apps off the lock before touching SQLite.
    let apps_to_add: Vec<(String, String, Option<String>)> =
        tokio::task::spawn_blocking(move || {
            parsed
                .pinned_apps
                .into_iter()
                .filter(|a| std::path::Path::new(&a.target_path).is_file())
                .map(|a| {
                    let icon = dock::extract_icon_data_url(&a.target_path);
                    (a.name, a.target_path, icon)
                })
                .collect()
        })
        .await
        .map_err(|e| format!("icon resolution task failed: {e}"))?;

    let (prev_launch, saved, pinned_apps) = {
        let store = state
            .store
            .lock()
            .map_err(|_| "store lock poisoned".to_owned())?;
        let prev = store.load_settings().unwrap_or_default();
        let saved = store
            .save_settings(&parsed.settings)
            .map_err(|e| e.to_string())?;
        for (name, path, icon) in &apps_to_add {
            let _ = store.add_pinned_app(name, path, icon.as_deref());
        }
        let pinned_apps = store.list_pinned_apps().unwrap_or_default();
        (prev.launch_at_login, saved, pinned_apps)
    };

    state.flags.sync_from_settings(&saved);
    if let Ok(mut overlay) = state.overlay.lock() {
        overlay.auto_hide_fullscreen = saved.auto_hide_fullscreen;
        overlay.tab_bar_protection = saved.tab_bar_protection;
        overlay.scale = saved.scale;
        overlay.anchor = saved.anchor;
        overlay
            .preferred_monitor
            .clone_from(&saved.preferred_monitor);
        overlay.follow_active_monitor = saved.follow_active_monitor;
        overlay.auto_keep_awake_apps = saved.auto_keep_awake_apps;
        overlay.position_dirty = true;
    }
    state.hotkeys.configure(
        &saved.command_shortcut,
        saved.quick_tool_hotkeys,
        &saved.tool_hotkeys,
    );
    state.calendar.configure(saved.calendar_ics_url.clone());
    if prev_launch != saved.launch_at_login {
        let _ = startup::set_launch_at_login(saved.launch_at_login);
    }

    let _ = app.emit("island://settings-update", &saved);
    Ok(Some(ImportBackupResult {
        settings: saved,
        pinned_apps,
    }))
}
