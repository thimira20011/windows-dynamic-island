//! Pure, zero-unsafe domain core for Windows Dynamic Island.
//!
//! Holds typed models, damped harmonic spring physics, live activity priority ranking,
//! synced lyrics & AI agent parsers, offline text transforms, and local-first SQLite persistence.

#![deny(unsafe_code)]

pub mod activity;
pub mod agent;
pub mod db;
pub mod error;
pub mod lyrics;
pub mod network;
pub mod reminder;
pub mod spring;
pub mod text_tools;
pub mod types;

pub use activity::{Activity, ActivityKey, ActivityQueue, PrivacySource};
pub use agent::{AgentEvent, parse_agent_jsonl_line};
pub use db::IslandStore;
pub use error::{IslandError, Result};
pub use lyrics::{LyricLine, active_lyric_index, fetch_lrclib_lyrics, parse_lrc};
pub use network::{InterfaceSample, NetworkRateTracker, NetworkSpeed};
pub use reminder::{ParsedReminder, parse_natural_reminder};
pub use spring::Spring;
pub use text_tools::{TextStats, TextTransformKind, analyze_text, transform_text};
pub use types::{
    AudioDevice, AudioState, CharacterStyle, ClipId, ClipboardItem, FolderId, HitRect,
    IslandSettings, MediaCommand, MediaSnapshot, MonitorDescriptor, NoteFolder, NoteId, NoteItem,
    OledCareSettings, OledIdleBehavior, PinnedApp, PlaybackStatus, ReminderId, ReminderItem,
    ShelfItem, SurfaceMaterial, SystemTelemetry, TabId, ThemeMode, TimerSnapshot,
};
