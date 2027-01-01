//! Pure, zero-unsafe domain core for Windows Dynamic Island.
//!
//! Holds typed models, damped harmonic spring physics, live activity priority ranking,
//! synced lyrics & AI agent parsers, offline text transforms, and local-first SQLite persistence.

#![deny(unsafe_code)]

pub mod activity;
pub mod agent;
pub mod ai;
pub mod calc;
pub mod calendar;
pub mod capture;
pub mod db;
pub mod error;
pub mod http;
pub mod lyrics;
pub mod network;
pub mod reminder;
pub mod text_tools;
pub mod types;
pub mod updater;
pub mod weather;

pub use activity::{Activity, ActivityKey, ActivityQueue, PrivacySource};
pub use agent::{AgentEvent, parse_agent_jsonl_line};
pub use ai::{
    AiProviderConfig, AiStreamEvent, ChatRequestMessage, SseChunk, StoredAiConfig,
    extract_url_origin, is_loopback_http_url, parse_non_streaming_json, parse_sse_data_line,
    provider_requires_api_key, resolve_chat_completions_url, stream_openai_chat,
    test_openai_connection,
};
pub use calc::{CalcResult, evaluate_command_calc};
pub use calendar::{
    CalendarEvent, UpcomingMeeting, fetch_ics_events, next_upcoming_meeting, parse_ics_events,
    validate_ics_url,
};
pub use capture::{
    CaptureMode, CaptureRect, CaptureSession, ColorSwatch, QrScanResult, RecordingFormat,
    RecordingStatus, RgbColor, decode_qr_from_bgra, decode_qr_from_luma,
    encode_gif_from_rgba_frames,
};
pub use db::IslandStore;
pub use error::{IslandError, Result};
pub use http::shared_http_client;
pub use lyrics::{LyricLine, active_lyric_index, fetch_lrclib_lyrics, parse_lrc};
pub use network::{InterfaceSample, NetworkRateTracker, NetworkSpeed};
pub use reminder::{ParsedReminder, parse_natural_reminder};
pub use text_tools::{TextStats, TextTransformKind, analyze_text, transform_text};
pub use types::{
    AiMessage, AiThread, AppAudioSession, AudioDevice, AudioState, BackupPinnedApp,
    BluetoothBatteryDevice, CharacterStyle, ClipId, ClipboardItem, FolderId, HitRect, HomeTileId,
    HotkeyChord, IslandAnchor, IslandSettings, IslandShape, KeepAwakeSnapshot, MediaCommand,
    MediaSnapshot, MonitorDescriptor, NoteFolder, NoteId, NoteItem, OledCareSettings,
    OledIdleBehavior, PinnedApp, PlaybackStatus, PowerAlertTracker, ProfileBackup, ReminderId,
    ReminderItem, ShelfItem, StatusHudEvent, SurfaceMaterial, SystemTelemetry, TabBarProtection,
    TabId, TelemetrySamplePlan, ThemeMode, TimerSnapshot, ToolHotkeys, VolumeHudEvent,
    decide_telemetry_plan, decode_volume_drive_letters, format_battery_eta, is_keep_awake_app_exe,
    parse_hotkey_chord, pick_next_audio_device_index, sanitize_home_tiles,
};
pub use updater::{
    InstallKind, UpdateInfo, check_latest_release, detect_install_kind_from_path, is_newer_semver,
    is_official_release_download_url, parse_github_release, parse_semver, parse_sha256_sums,
};
pub use weather::{
    WeatherDaily, WeatherHourly, WeatherLocation, WeatherSnapshot, fetch_open_meteo_weather,
    geolocate_city_by_ip, parse_open_meteo_response, search_weather_cities, wmo_code_to_meta,
};
