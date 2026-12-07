//! Pure, zero-unsafe domain core for Windows Dynamic Island.
//!
//! Holds typed models, damped harmonic spring physics, live activity priority ranking,
//! and local-first SQLite persistence with versioned schema migrations.

#![deny(unsafe_code)]

pub mod activity;
pub mod db;
pub mod error;
pub mod spring;
pub mod types;

pub use activity::{Activity, ActivityKey, ActivityQueue, PrivacySource};
pub use db::IslandStore;
pub use error::{IslandError, Result};
pub use spring::Spring;
pub use types::{
    CharacterStyle, ClipId, FolderId, HitRect, IslandSettings, MediaCommand, MediaSnapshot,
    MonitorDescriptor, NoteId, PlaybackStatus, ReminderId, SystemTelemetry, TabId, ThemeMode,
};
