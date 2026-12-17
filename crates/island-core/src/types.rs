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

/// Shell surface material controlling translucency and OLED pixel-off behavior.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SurfaceMaterial {
    /// Pure `#000000` pixel-off shell (zero background OLED wear).
    #[default]
    OledBlack,
    /// Smoked translucent obsidian glass with specular refraction rim.
    LiquidGlassDark,
    /// Frosted daylight translucent glass for bright environments.
    FrostedLight,
}

/// Compact pill behavior after idle timeout when OLED Care is enabled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OledIdleBehavior {
    /// Keep normal brightness (still benefits from pixel shift & true `#000000` shell).
    Off,
    /// Dim compact pill text and icons to ~38% luminance while idle.
    #[default]
    Dim,
    /// Collapse into an ultra-thin 3px dark bezel whisper until hovered or an activity starts.
    StealthCollapse,
}

/// Hardware anti-burn-in configuration tailored for OLED / QD-OLED monitors.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OledCareSettings {
    /// Enables true `#000000` idle background and suppresses static 1px collapsed hairlines.
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// Subtly orbits compact pill contents by ±2px every 60s to distribute subpixel wear.
    #[serde(default = "default_true")]
    pub pixel_shift: bool,
    /// Idle power/luminance mitigation mode.
    #[serde(default)]
    pub idle_behavior: OledIdleBehavior,
    /// Seconds of inactivity before idle dimming or stealth collapse triggers (`10..=300`).
    #[serde(default = "default_oled_timeout")]
    pub idle_timeout_secs: u16,
}

impl Default for OledCareSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            pixel_shift: true,
            idle_behavior: OledIdleBehavior::Dim,
            idle_timeout_secs: default_oled_timeout(),
        }
    }
}

/// Strategy for preventing the top-center pill from covering or intercepting browser tabs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TabBarProtection {
    /// Retracts into a 4px click-through bezel sliver when the cursor nears top tabs; bump top edge to open.
    #[default]
    SmartDodge,
    /// Reserves top screen margin via Windows `SHAppBarMessage` so maximized windows sit below the pill.
    ReserveTopSpace,
    /// Automatically stays tucked as a 4px top sliver whenever a maximized browser window is focused.
    AutoTuckBrowsers,
    /// Classic behavior (always show compact pill; hold Alt anytime for instant click-through).
    Off,
}

/// Geometric silhouette of the Dynamic Island shell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum IslandShape {
    /// Flush top-edge concave shoulder fillets flowing out of the monitor bezel (classic default).
    #[default]
    Notch,
    /// Detached iPhone-style floating capsule suspended cleanly below the top bezel.
    FloatingPill,
    /// Straight vertical drop from `y = 0` with generous stadium-rounded bottom corners.
    FlushCapsule,
    /// Precision 45-degree beveled hardware HUD corners.
    Chamfer,
    /// Continuous cubic-bezier superellipse curves for ultra-smooth optical corners.
    Squircle,
}

/// Horizontal top-edge placement of the Dynamic Island on the target monitor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum IslandAnchor {
    /// Parked along the top-left of the monitor.
    Left,
    /// Centered along the top bezel (default).
    #[default]
    Center,
    /// Parked along the top-right of the monitor.
    Right,
}

/// Customizable tile identifiers for the 2×4 Home Quick Action Grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HomeTileId {
    Area,
    Fullscreen,
    Ocr,
    Qr,
    Color,
    Plain,
    Record,
    Command,
    MicMute,
    LockPc,
    SleepPc,
    DarkMode,
    Stopwatch,
    Settings,
}

impl HomeTileId {
    /// Default 8 tiles rendered in the symmetrical 2×4 Home action grid.
    pub const DEFAULTS: [Self; 8] = [
        Self::Area,
        Self::Fullscreen,
        Self::Ocr,
        Self::Qr,
        Self::Color,
        Self::Plain,
        Self::Record,
        Self::Command,
    ];
}

/// Validated modifier + virtual-key combination parsed from a hotkey string such as `"alt+shift+s"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct HotkeyChord {
    pub alt: bool,
    pub ctrl: bool,
    pub shift: bool,
    /// Standard Windows Virtual-Key code (`VK_SPACE`, `'A'..='Z'`, `'0'..='9'`, `VK_F1..=VK_F12`).
    pub vk: u32,
}

/// Parses a normalized global hotkey specification (`"alt+shift+s"`, `"ctrl+shift+o"`, `"alt+f2"`, etc.)
/// into a validated [`HotkeyChord`]. Rejects `"off"`, bare unmodified keys, and unknown tokens.
#[must_use]
pub fn parse_hotkey_chord(spec: &str) -> Option<HotkeyChord> {
    let trimmed = spec.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("off") {
        return None;
    }

    let mut alt = false;
    let mut ctrl = false;
    let mut shift = false;
    let mut vk: Option<u32> = None;

    for raw_part in trimmed.split('+') {
        let part = raw_part.trim().to_ascii_lowercase();
        match part.as_str() {
            "" => return None,
            "alt" => alt = true,
            "ctrl" | "control" => ctrl = true,
            "shift" => shift = true,
            key => {
                if vk.is_some() {
                    return None;
                }
                vk = parse_hotkey_vk(key);
                vk?;
            }
        }
    }

    let key_code = vk?;
    // Require at least one modifier so single letters/numbers never hijack regular typing.
    if !(alt || ctrl || shift) {
        return None;
    }
    // Reject bare Shift+letter/digit/space (would break capitalized typing).
    if shift && !alt && !ctrl && !(0x70..=0x7B).contains(&key_code) {
        return None;
    }

    Some(HotkeyChord {
        alt,
        ctrl,
        shift,
        vk: key_code,
    })
}

fn parse_hotkey_vk(key: &str) -> Option<u32> {
    if key == "space" {
        return Some(0x20);
    }
    let bytes = key.as_bytes();
    if bytes.len() == 1 {
        let b = bytes[0];
        if b.is_ascii_lowercase() {
            return Some(u32::from(b.to_ascii_uppercase()));
        }
        if b.is_ascii_digit() {
            return Some(u32::from(b));
        }
    }
    if let Some(rest) = key.strip_prefix('f')
        && let Ok(num) = rest.parse::<u32>()
        && (1..=12).contains(&num)
    {
        return Some(0x6F + num); // VK_F1 (0x70) .. VK_F12 (0x7B)
    }
    None
}

fn sanitize_hotkey_spec(raw: &str, fallback: &str) -> String {
    let clean = raw.trim().to_ascii_lowercase();
    if clean == "off" {
        return "off".to_owned();
    }
    if parse_hotkey_chord(&clean).is_some() {
        clean
    } else {
        fallback.to_owned()
    }
}

/// Customizable per-tool global hotkeys (`"off"` disables an individual tool shortcut).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolHotkeys {
    #[serde(default = "default_area_hotkey")]
    pub area: String,
    #[serde(default = "default_ocr_hotkey")]
    pub ocr: String,
    #[serde(default = "default_mic_hotkey")]
    pub mic_mute: String,
    #[serde(default = "default_clipboard_hotkey")]
    pub clipboard: String,
}

fn default_area_hotkey() -> String {
    "alt+shift+s".to_owned()
}

fn default_ocr_hotkey() -> String {
    "alt+shift+o".to_owned()
}

fn default_mic_hotkey() -> String {
    "alt+shift+m".to_owned()
}

fn default_clipboard_hotkey() -> String {
    "alt+shift+v".to_owned()
}

impl Default for ToolHotkeys {
    fn default() -> Self {
        Self {
            area: default_area_hotkey(),
            ocr: default_ocr_hotkey(),
            mic_mute: default_mic_hotkey(),
            clipboard: default_clipboard_hotkey(),
        }
    }
}

impl ToolHotkeys {
    /// Normalizes all 4 tool hotkey specs, falling back to safe defaults on malformed strings.
    #[must_use]
    pub fn sanitized(self) -> Self {
        Self {
            area: sanitize_hotkey_spec(&self.area, "alt+shift+s"),
            ocr: sanitize_hotkey_spec(&self.ocr, "alt+shift+o"),
            mic_mute: sanitize_hotkey_spec(&self.mic_mute, "alt+shift+m"),
            clipboard: sanitize_hotkey_spec(&self.clipboard, "alt+shift+v"),
        }
    }
}

/// Optional animated character living inside the compact pill.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CharacterStyle {
    #[default]
    None,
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
    #[serde(default)]
    pub theme: ThemeMode,
    #[serde(default)]
    pub surface: SurfaceMaterial,
    /// User-configurable shell opacity for translucent glass surfaces (`0.25..=0.96`).
    #[serde(default = "default_glass_opacity")]
    pub glass_opacity: f32,
    #[serde(default)]
    pub oled_care: OledCareSettings,
    #[serde(default = "default_scale")]
    pub scale: f32,
    #[serde(default = "default_true")]
    pub auto_hide_fullscreen: bool,
    #[serde(default)]
    pub character: CharacterStyle,
    #[serde(default)]
    pub preferred_monitor: Option<String>,
    #[serde(default)]
    pub launch_at_login: bool,
    #[serde(default = "default_true")]
    pub liquid_wave_enabled: bool,
    #[serde(default = "default_true")]
    pub synced_lyrics_enabled: bool,
    #[serde(default = "default_true")]
    pub show_network_speed: bool,
    /// Global shortcut for waking the Command Bar (`alt+space`, `ctrl+space`, `ctrl+shift+space`, `alt+k`, `off`).
    #[serde(default = "default_command_shortcut")]
    pub command_shortcut: String,
    /// Automatically match Windows Light/Dark theme between Frosted Daylight and dark surface.
    #[serde(default)]
    pub follow_system_theme: bool,
    /// Check GitHub Releases once on startup for new versions (can be disabled for strict offline use).
    #[serde(default = "default_true")]
    pub auto_check_updates: bool,
    /// Strategy for preventing the top-center pill from covering or intercepting browser tabs.
    #[serde(default)]
    pub tab_bar_protection: TabBarProtection,
    /// Display 24-hour (`21:05`) vs 12-hour (`9:05 PM`) clock formatting.
    #[serde(default = "default_true")]
    pub use_24_hour_clock: bool,
    /// Display Weather temperatures in Fahrenheit (`°F`) instead of Celsius (`°C`).
    #[serde(default)]
    pub use_fahrenheit: bool,
    /// Enable global tool hotkeys (`Alt+Shift+S` Area, `Alt+Shift+O` OCR, `Alt+Shift+M` Mic Mute, `Alt+Shift+V` Clipboard).
    #[serde(default = "default_true")]
    pub quick_tool_hotkeys: bool,
    /// Flash compact pill micro-HUD badges for Caps Lock, Mic Mute hotkey, and Bluetooth connects.
    #[serde(default = "default_true")]
    pub status_hud_enabled: bool,
    /// Geometric shell silhouette (`notch`, `floatingPill`, `flushCapsule`, `chamfer`, `squircle`).
    #[serde(default)]
    pub shape: IslandShape,
    /// Horizontal top-edge monitor alignment (`left`, `center`, `right`).
    #[serde(default)]
    pub anchor: IslandAnchor,
    /// Optional fixed `#RRGGBB` accent override; `None` samples live album-art colors automatically.
    #[serde(default)]
    pub accent_color: Option<String>,
    /// Ordered 8-slot customization for the Home tab 2×4 Quick Action Grid.
    #[serde(default = "default_home_tiles")]
    pub home_tiles: Vec<HomeTileId>,
    /// Optional auto-expire retention window (hours) for unpinned clipboard items (`None`, `1`, `24`, `168`).
    #[serde(default)]
    pub clipboard_retention_hours: Option<u32>,
    /// Customizable global hotkeys for Area Screenshot, OCR, Mic Mute, and Clipboard Vault.
    #[serde(default)]
    pub tool_hotkeys: ToolHotkeys,
}

const fn default_scale() -> f32 {
    1.0
}

const fn default_glass_opacity() -> f32 {
    0.74
}

const fn default_true() -> bool {
    true
}

const fn default_oled_timeout() -> u16 {
    30
}

fn default_command_shortcut() -> String {
    "alt+space".into()
}

fn default_home_tiles() -> Vec<HomeTileId> {
    HomeTileId::DEFAULTS.to_vec()
}

/// Ensures the Home action grid always holds exactly 8 unique tiles, padding missing slots from defaults.
#[must_use]
pub fn sanitize_home_tiles(tiles: &[HomeTileId]) -> Vec<HomeTileId> {
    let mut out = Vec::with_capacity(8);
    for &tile in tiles {
        if out.len() == 8 {
            break;
        }
        if !out.contains(&tile) {
            out.push(tile);
        }
    }
    for tile in HomeTileId::DEFAULTS {
        if out.len() == 8 {
            break;
        }
        if !out.contains(&tile) {
            out.push(tile);
        }
    }
    out
}

const fn sanitize_clipboard_retention(hours: Option<u32>) -> Option<u32> {
    match hours {
        Some(1) => Some(1),
        Some(24) => Some(24),
        Some(168) => Some(168),
        _ => None,
    }
}

impl Default for IslandSettings {
    fn default() -> Self {
        Self {
            theme: ThemeMode::Dark,
            surface: SurfaceMaterial::OledBlack,
            glass_opacity: default_glass_opacity(),
            oled_care: OledCareSettings::default(),
            scale: default_scale(),
            auto_hide_fullscreen: true,
            character: CharacterStyle::None,
            preferred_monitor: None,
            launch_at_login: false,
            liquid_wave_enabled: true,
            synced_lyrics_enabled: true,
            show_network_speed: true,
            command_shortcut: default_command_shortcut(),
            follow_system_theme: false,
            auto_check_updates: true,
            tab_bar_protection: TabBarProtection::SmartDodge,
            use_24_hour_clock: true,
            use_fahrenheit: false,
            quick_tool_hotkeys: true,
            status_hud_enabled: true,
            shape: IslandShape::Notch,
            anchor: IslandAnchor::Center,
            accent_color: None,
            home_tiles: default_home_tiles(),
            clipboard_retention_hours: None,
            tool_hotkeys: ToolHotkeys::default(),
        }
    }
}

impl IslandSettings {
    pub const MIN_SCALE: f32 = 0.85;
    pub const MAX_SCALE: f32 = 1.15;
    pub const MIN_GLASS_OPACITY: f32 = 0.25;
    pub const MAX_GLASS_OPACITY: f32 = 0.96;

    /// Returns a copy with all numeric bounds safely clamped and theme aligned with surface.
    #[must_use]
    pub fn sanitized(mut self) -> Self {
        if !self.scale.is_finite() {
            self.scale = default_scale();
        } else {
            self.scale = self.scale.clamp(Self::MIN_SCALE, Self::MAX_SCALE);
        }
        if !self.glass_opacity.is_finite() {
            self.glass_opacity = default_glass_opacity();
        } else {
            self.glass_opacity = self
                .glass_opacity
                .clamp(Self::MIN_GLASS_OPACITY, Self::MAX_GLASS_OPACITY);
        }
        self.oled_care.idle_timeout_secs = self.oled_care.idle_timeout_secs.clamp(10, 300);
        self.theme = match self.surface {
            SurfaceMaterial::FrostedLight => ThemeMode::Light,
            SurfaceMaterial::OledBlack | SurfaceMaterial::LiquidGlassDark => ThemeMode::Dark,
        };
        self.command_shortcut = match self.command_shortcut.trim().to_ascii_lowercase().as_str() {
            "alt+space" | "ctrl+space" | "ctrl+shift+space" | "alt+k" | "off" => {
                self.command_shortcut.trim().to_ascii_lowercase()
            }
            _ => default_command_shortcut(),
        };
        self.accent_color = self.accent_color.as_deref().and_then(sanitize_hex_color);
        self.home_tiles = sanitize_home_tiles(&self.home_tiles);
        self.clipboard_retention_hours =
            sanitize_clipboard_retention(self.clipboard_retention_hours);
        self.tool_hotkeys = self.tool_hotkeys.sanitized();
        self
    }
}

fn sanitize_hex_color(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    let hex = trimmed.strip_prefix('#').unwrap_or(trimmed);
    if hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        Some(format!("#{}", hex.to_ascii_lowercase()))
    } else {
        None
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
#[serde(tag = "action", rename_all = "camelCase")]
pub enum MediaCommand {
    TogglePlayPause,
    Next,
    Previous,
    Seek { position_secs: u64 },
}

/// Serializable snapshot of the active system media session.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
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
    pub can_seek: bool,
    pub position_secs: f64,
    pub duration_secs: f64,
    /// Unix epoch milliseconds when `position_secs` was sampled so the UI can interpolate smoothly.
    pub sampled_at_ms: i64,
    pub artwork_data_url: Option<String>,
    pub accent_hex: Option<String>,
}

impl MediaSnapshot {
    #[must_use]
    pub fn is_playing(&self) -> bool {
        self.status == PlaybackStatus::Playing
    }

    #[must_use]
    pub fn has_session(&self) -> bool {
        matches!(
            self.status,
            PlaybackStatus::Playing | PlaybackStatus::Paused
        ) && (!self.title.is_empty() || !self.artist.is_empty())
    }
}

/// Single Windows audio playback endpoint exposed in the Home output switcher.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioDevice {
    pub id: String,
    pub name: String,
    pub is_default: bool,
}

/// Live Windows WASAPI master volume, microphone mute, and output device snapshot.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioState {
    /// Volume percentage `0..=100`.
    pub volume_percent: u8,
    pub muted: bool,
    /// True when the default capture (microphone) endpoint is muted.
    #[serde(default)]
    pub mic_muted: bool,
    /// True when Windows reports an active default capture (microphone) endpoint.
    #[serde(default)]
    pub has_mic: bool,
    pub default_device_id: Option<String>,
    pub default_device_name: String,
    pub devices: Vec<AudioDevice>,
}

/// Transient compact-pill Volume HUD event triggered by hardware keys or pill scroll wheel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VolumeHudEvent {
    pub volume_percent: u8,
    pub muted: bool,
}

/// Active per-application WASAPI audio session exposed in the Home App Mixer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppAudioSession {
    pub pid: u32,
    pub name: String,
    pub volume_percent: u8,
    pub muted: bool,
    pub active: bool,
}

/// Connected Bluetooth device reporting a native Windows PnP battery percentage.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BluetoothBatteryDevice {
    pub name: String,
    pub battery_percent: u8,
}

/// Unified transient compact-pill micro-HUD event (Caps Lock, Mic Mute, Bluetooth connect).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StatusHudEvent {
    pub kind: String,
    pub label: String,
    pub detail: String,
    pub active: bool,
}

/// Local clipboard history entry persisted in SQLite.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardItem {
    pub id: ClipId,
    pub kind: String,
    pub content_text: String,
    #[serde(default)]
    pub image_data_url: Option<String>,
    pub pinned: bool,
    pub created_at: i64,
}

/// Pinned shortcut shown in the Home quick app launcher dock.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PinnedApp {
    pub id: i64,
    pub name: String,
    pub target_path: String,
    pub icon_data_url: Option<String>,
}

/// Staged file or folder held on the Drag-and-Drop File Shelf.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShelfItem {
    pub id: i64,
    pub file_path: String,
    pub display_name: String,
    pub size_bytes: u64,
    pub is_dir: bool,
    pub extension: String,
    pub added_at: i64,
}

/// User note folder tab (e.g. `Note`, `Ideas`, `Shopping`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NoteFolder {
    pub id: FolderId,
    pub name: String,
    pub sort_order: i64,
}

/// Note document living inside a [`NoteFolder`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NoteItem {
    pub id: NoteId,
    pub folder_id: FolderId,
    pub title: String,
    pub content: String,
    pub updated_at: i64,
}

/// Scheduled local reminder persisted in SQLite.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReminderItem {
    pub id: ReminderId,
    pub title: String,
    pub due_at: i64,
    pub completed: bool,
    pub created_at: i64,
}

/// Local AI conversation thread persisted in SQLite.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiThread {
    pub id: i64,
    pub title: String,
    pub model: String,
    pub updated_at: i64,
}

/// Single message inside an [`AiThread`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiMessage {
    pub id: i64,
    pub thread_id: i64,
    pub role: String,
    pub content: String,
    pub created_at: i64,
}

/// Live countdown / Pomodoro timer state shared with the compact pill.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimerSnapshot {
    pub running: bool,
    pub remaining_secs: u64,
    pub total_secs: u64,
    pub ends_at_ms: Option<i64>,
}

impl Default for TimerSnapshot {
    fn default() -> Self {
        Self {
            running: false,
            remaining_secs: 25 * 60,
            total_secs: 25 * 60,
            ends_at_ms: None,
        }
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
    pub net_down_bps: u64,
    pub net_up_bps: u64,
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
            net_down_bps: 0,
            net_up_bps: 0,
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
    fn settings_sanitize_clamps_scale_and_timeout_and_syncs_theme() {
        let s = IslandSettings {
            scale: 4.0,
            glass_opacity: 0.05,
            surface: SurfaceMaterial::FrostedLight,
            oled_care: OledCareSettings {
                idle_timeout_secs: 2,
                ..Default::default()
            },
            ..Default::default()
        }
        .sanitized();

        assert!((s.scale - IslandSettings::MAX_SCALE).abs() < f32::EPSILON);
        assert!((s.glass_opacity - IslandSettings::MIN_GLASS_OPACITY).abs() < f32::EPSILON);
        assert_eq!(s.oled_care.idle_timeout_secs, 10);
        assert_eq!(s.theme, ThemeMode::Light);
    }

    #[test]
    fn old_settings_json_deserializes_with_oled_defaults() -> serde_json::Result<()> {
        let legacy = r#"{"theme":"dark","scale":1.0,"autoHideFullscreen":true,"character":"cat","preferredMonitor":null,"launchAtLogin":false,"liquidWaveEnabled":true}"#;
        let parsed: IslandSettings = serde_json::from_str(legacy)?;
        assert_eq!(parsed.surface, SurfaceMaterial::OledBlack);
        assert!((parsed.glass_opacity - 0.74).abs() < f32::EPSILON);
        assert!(parsed.oled_care.enabled);
        assert!(parsed.oled_care.pixel_shift);
        assert_eq!(parsed.character, CharacterStyle::Cat);
        assert_eq!(parsed.tab_bar_protection, TabBarProtection::SmartDodge);
        assert!(parsed.use_24_hour_clock);
        assert!(!parsed.use_fahrenheit);
        assert_eq!(parsed.shape, IslandShape::Notch);
        assert_eq!(parsed.anchor, IslandAnchor::Center);
        assert_eq!(parsed.accent_color, None);
        assert_eq!(parsed.home_tiles, HomeTileId::DEFAULTS);
        assert_eq!(parsed.clipboard_retention_hours, None);
        assert_eq!(parsed.tool_hotkeys, ToolHotkeys::default());
        Ok(())
    }

    #[test]
    fn settings_sanitize_dedups_home_tiles_and_validates_retention_and_hotkeys() {
        let s = IslandSettings {
            home_tiles: vec![
                HomeTileId::LockPc,
                HomeTileId::LockPc,
                HomeTileId::Stopwatch,
            ],
            clipboard_retention_hours: Some(42),
            tool_hotkeys: ToolHotkeys {
                area: " CTRL+SHIFT+S ".into(),
                ocr: "shift+o".into(), // unsafe bare shift+letter -> falls back
                mic_mute: "off".into(),
                clipboard: "alt+f4".into(),
            },
            ..Default::default()
        }
        .sanitized();

        assert_eq!(s.home_tiles.len(), 8);
        assert_eq!(s.home_tiles[0], HomeTileId::LockPc);
        assert_eq!(s.home_tiles[1], HomeTileId::Stopwatch);
        assert_eq!(s.home_tiles[2], HomeTileId::Area);
        assert_eq!(s.clipboard_retention_hours, None);
        assert_eq!(s.tool_hotkeys.area, "ctrl+shift+s");
        assert_eq!(s.tool_hotkeys.ocr, "alt+shift+o");
        assert_eq!(s.tool_hotkeys.mic_mute, "off");
        assert_eq!(s.tool_hotkeys.clipboard, "alt+f4");

        let valid_ret = IslandSettings {
            clipboard_retention_hours: Some(24),
            ..Default::default()
        }
        .sanitized();
        assert_eq!(valid_ret.clipboard_retention_hours, Some(24));
    }

    #[test]
    fn parses_valid_hotkey_chords_and_rejects_unmodified_or_bare_shift_keys() {
        assert_eq!(
            parse_hotkey_chord("alt+shift+s"),
            Some(HotkeyChord {
                alt: true,
                ctrl: false,
                shift: true,
                vk: u32::from(b'S'),
            })
        );
        assert_eq!(
            parse_hotkey_chord("ctrl+space"),
            Some(HotkeyChord {
                alt: false,
                ctrl: true,
                shift: false,
                vk: 0x20,
            })
        );
        assert_eq!(
            parse_hotkey_chord("alt+f9"),
            Some(HotkeyChord {
                alt: true,
                ctrl: false,
                shift: false,
                vk: 0x78,
            })
        );
        assert_eq!(parse_hotkey_chord("off"), None);
        assert_eq!(parse_hotkey_chord("s"), None);
        assert_eq!(parse_hotkey_chord("shift+s"), None);
        assert_eq!(parse_hotkey_chord("ctrl+alt"), None);
        assert_eq!(parse_hotkey_chord("ctrl+f13"), None);
    }

    #[test]
    fn settings_sanitize_normalizes_and_validates_custom_accent_hex() {
        let valid = IslandSettings {
            accent_color: Some(" #38BDF8 ".into()),
            shape: IslandShape::FloatingPill,
            anchor: IslandAnchor::Right,
            ..Default::default()
        }
        .sanitized();
        assert_eq!(valid.accent_color.as_deref(), Some("#38bdf8"));
        assert_eq!(valid.shape, IslandShape::FloatingPill);
        assert_eq!(valid.anchor, IslandAnchor::Right);

        let invalid = IslandSettings {
            accent_color: Some("not-a-color".into()),
            ..Default::default()
        }
        .sanitized();
        assert_eq!(invalid.accent_color, None);
    }
}
