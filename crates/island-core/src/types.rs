//! Strongly typed domain models and IPC payloads shared between Rust and the WebView UI.

use serde::{Deserialize, Serialize};

/// Strongly typed SQLite row identifier for note folders.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct FolderId(pub i64);

/// Strongly typed SQLite row identifier for notes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct NoteId(pub i64);

/// Strongly typed SQLite row identifier for clipboard entries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ClipId(pub i64);

/// Strongly typed SQLite row identifier for reminders.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ReminderId(pub i64);

/// Visual surface theme for the Dynamic Island shell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ThemeMode {
    /// Pitch-black OLED Obsidian shell.
    #[default]
    Dark,
    /// Frosted Daylight shell.
    Light,
}

/// Optional animated character living inside the compact pill.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CharacterStyle {
    /// Standard telemetry pill without a mascot.
    #[default]
    None,
    /// Minimal blinking cat companion that perks on hover and bobs to audio.
    Cat,
}

/// Primary navigation tabs inside the expanded Dynamic Island hub.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TabId {
    #[default]
    Home,
    Clipboard,
    Shelf,
    TextTools,
    AiChat,
    Note,
    Weather,
    Toggles,
    Settings,
}

/// Persisted user settings stored locally in SQLite.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IslandSettings {
    /// Active OLED Dark or Frosted Light theme.
    #[serde(default)]
    pub theme: ThemeMode,
    /// UI scale factor clamped to `0.85..=1.15`.
    #[serde(default = "default_scale")]
    pub scale: f32,
    /// Automatically hide the island while another app is fullscreen.
    #[serde(default = "default_true")]
    pub auto_hide_fullscreen: bool,
    /// Optional animated character shown inside the compact pill.
    #[serde(default)]
    pub character: CharacterStyle,
    /// Preferred monitor identifier (`None` = primary monitor).
    #[serde(default)]
    pub preferred_monitor: Option<String>,
    /// Whether to register in `HKCU\...\Run` for login startup.
    #[serde(default)]
    pub launch_at_login: bool,
    /// Show the audio-reactive liquid bottom wave when media is playing.
    #[serde(default = "default_true")]
    pub liquid_wave_enabled: bool,
}

const fn default_scale() -> f32 {
    1.0
}

const fn default_true() -> bool {
    true
}

impl Default for IslandSettings {
    fn default() -> Self {
        Self {
            theme: ThemeMode::Dark,
            scale: default_scale(),
            auto_hide_fullscreen: true,
            character: CharacterStyle::None,
            preferred_monitor: None,
            launch_at_login: false,
            liquid_wave_enabled: true,
        }
    }
}

impl IslandSettings {
    /// Minimum supported UI scale multiplier.
    pub const MIN_SCALE: f32 = 0.85;
    /// Maximum supported UI scale multiplier.
    pub const MAX_SCALE: f32 = 1.15;

    /// Returns a copy with all numeric bounds safely clamped.
    #[must_use]
    pub fn sanitized(mut self) -> Self {
        if !self.scale.is_finite() {
            self.scale = default_scale();
        } else {
            self.scale = self.scale.clamp(Self::MIN_SCALE, Self::MAX_SCALE);
        }
        self
    }
}

/// Normalized playback state reported by Windows SMTC.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PlaybackStatus {
    Playing,
    Paused,
    Stopped,
    #[default]
    None,
}

/// Transport actions dispatched from the UI to the SMTC worker.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MediaCommand {
    TogglePlayPause,
    Next,
    Previous,
}

/// Serializable snapshot of the active system media session.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaSnapshot {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub source_app: String,
    pub status: PlaybackStatus,
    pub can_play_pause: bool,
    pub can_next: bool,
    pub can_previous: bool,
    /// Optional base64 data URI for the album cover thumbnail.
    pub artwork_data_url: Option<String>,
    /// Optional hex accent color extracted from album artwork (e.g. `#e85d75`).
    pub accent_hex: Option<String>,
}

impl MediaSnapshot {
    /// Returns `true` when audio playback is currently active.
    #[must_use]
    pub fn is_playing(&self) -> bool {
        self.status == PlaybackStatus::Playing
    }

    /// Returns `true` when there is meaningful track metadata for a playing or paused session.
    #[must_use]
    pub fn has_session(&self) -> bool {
        matches!(
            self.status,
            PlaybackStatus::Playing | PlaybackStatus::Paused
        ) && (!self.title.is_empty() || !self.artist.is_empty())
    }
}

/// Periodic local clock, CPU/RAM, and battery telemetry snapshot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemTelemetry {
    pub cpu_percent: f32,
    pub ram_used_gb: f32,
    pub ram_total_gb: f32,
    pub ram_percent: f32,
    pub battery_percent: Option<u8>,
    pub is_charging: bool,
    pub time_short: String,
    pub time_full: String,
    pub date_label: String,
}

impl Default for SystemTelemetry {
    fn default() -> Self {
        let now = chrono::Local::now();
        Self {
            cpu_percent: 0.0,
            ram_used_gb: 0.0,
            ram_total_gb: 0.0,
            ram_percent: 0.0,
            battery_percent: None,
            is_charging: false,
            time_short: now.format("%H:%M").to_string(),
            time_full: now.format("%H:%M:%S").to_string(),
            date_label: now.format("%a, %b %-d").to_string(),
        }
    }
}

/// Connected monitor descriptor exposed to the Settings monitor picker.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MonitorDescriptor {
    pub id: String,
    pub name: String,
    pub width: i32,
    pub height: i32,
    pub is_primary: bool,
}

/// Active interactive bounding box inside the transparent overlay canvas (logical CSS pixels).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HitRect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl HitRect {
    /// Returns `true` if the logical point `(px, py)` falls inside this rectangle expanded by `margin`.
    #[must_use]
    pub fn contains_with_margin(&self, px: f32, py: f32, margin: f32) -> bool {
        px >= (self.x - margin)
            && px <= (self.x + self.width + margin)
            && py >= (self.y - margin)
            && py <= (self.y + self.height + margin)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_scale_is_clamped_safely() {
        let low = IslandSettings {
            scale: 0.2,
            ..Default::default()
        }
        .sanitized();
        assert!((low.scale - IslandSettings::MIN_SCALE).abs() < f32::EPSILON);

        let high = IslandSettings {
            scale: 5.0,
            ..Default::default()
        }
        .sanitized();
        assert!((high.scale - IslandSettings::MAX_SCALE).abs() < f32::EPSILON);

        let nan = IslandSettings {
            scale: f32::NAN,
            ..Default::default()
        }
        .sanitized();
        assert!((nan.scale - 1.0).abs() < f32::EPSILON);
    }

    #[test]
    fn hit_rect_respects_margin() {
        let rect = HitRect {
            x: 100.0,
            y: 0.0,
            width: 240.0,
            height: 38.0,
        };
        assert!(rect.contains_with_margin(220.0, 20.0, 4.0));
        assert!(rect.contains_with_margin(97.0, 10.0, 4.0));
        assert!(!rect.contains_with_margin(90.0, 10.0, 4.0));
    }
}
