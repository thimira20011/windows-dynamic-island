//! Shared runtime flags and application state types coordinating Tauri IPC and background workers.

use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use island_core::{IslandSettings, IslandStore};
use tokio_util::sync::CancellationToken;

use crate::audio::AudioBridge;
use crate::capture::CaptureManager;
use crate::command_bar::{CommandIndex, HotkeyController};
use crate::media_smtc::MediaBridge;
use crate::monitors::{ActivityHub, CalendarWatcher};
use crate::scheduler::SchedulerHandle;
use crate::stats::SharedTelemetry;
use crate::window::SharedOverlayState;

/// Lock-free runtime visibility and feature flags shared across background workers so idle
/// threads drop to minimal wakeups and emit zero wasted IPC when collapsed or hidden.
#[derive(Debug)]
pub struct RuntimeFlags {
    pub island_hidden: Arc<AtomicBool>,
    pub island_expanded: AtomicBool,
    pub stealth_collapsed: AtomicBool,
    pub screen_locked: AtomicBool,
    pub media_playing: Arc<AtomicBool>,
    pub liquid_wave_enabled: AtomicBool,
    pub show_network_speed: AtomicBool,
    pub use_24_hour_clock: AtomicBool,
    pub status_hud_enabled: AtomicBool,
    /// `0` = auto-expire disabled; otherwise unpinned clipboard TTL in hours (`1`, `24`, or `168`).
    pub clipboard_retention_hours: AtomicU32,
}

impl RuntimeFlags {
    #[must_use]
    pub fn from_settings(settings: &IslandSettings) -> Arc<Self> {
        Arc::new(Self {
            island_hidden: Arc::new(AtomicBool::new(false)),
            island_expanded: AtomicBool::new(false),
            stealth_collapsed: AtomicBool::new(false),
            screen_locked: AtomicBool::new(false),
            media_playing: Arc::new(AtomicBool::new(false)),
            liquid_wave_enabled: AtomicBool::new(settings.liquid_wave_enabled),
            show_network_speed: AtomicBool::new(settings.show_network_speed),
            use_24_hour_clock: AtomicBool::new(settings.use_24_hour_clock),
            status_hud_enabled: AtomicBool::new(settings.status_hud_enabled),
            clipboard_retention_hours: AtomicU32::new(
                settings.clipboard_retention_hours.unwrap_or(0),
            ),
        })
    }

    pub fn sync_from_settings(&self, settings: &IslandSettings) {
        self.liquid_wave_enabled
            .store(settings.liquid_wave_enabled, Ordering::Release);
        self.show_network_speed
            .store(settings.show_network_speed, Ordering::Release);
        self.use_24_hour_clock
            .store(settings.use_24_hour_clock, Ordering::Release);
        self.status_hud_enabled
            .store(settings.status_hud_enabled, Ordering::Release);
        self.clipboard_retention_hours.store(
            settings.clipboard_retention_hours.unwrap_or(0),
            Ordering::Release,
        );
    }

    #[must_use]
    pub fn is_hidden(&self) -> bool {
        self.island_hidden.load(Ordering::Acquire)
    }

    #[must_use]
    pub fn is_expanded(&self) -> bool {
        self.island_expanded.load(Ordering::Acquire)
    }

    #[must_use]
    pub fn is_stealth(&self) -> bool {
        self.stealth_collapsed.load(Ordering::Acquire)
    }

    #[must_use]
    pub fn is_screen_locked(&self) -> bool {
        self.screen_locked.load(Ordering::Acquire)
    }

    /// True when the island cannot be seen (fullscreen hidden, tucked/stealth, or Windows lock screen).
    #[must_use]
    pub fn is_sleeping(&self) -> bool {
        self.is_hidden() || self.is_stealth() || self.is_screen_locked()
    }

    #[must_use]
    pub fn use_24_hour_clock(&self) -> bool {
        self.use_24_hour_clock.load(Ordering::Acquire)
    }

    #[must_use]
    pub fn status_hud_enabled(&self) -> bool {
        self.status_hud_enabled.load(Ordering::Acquire)
    }

    #[must_use]
    pub fn clipboard_retention_hours(&self) -> u32 {
        self.clipboard_retention_hours.load(Ordering::Acquire)
    }

    #[must_use]
    pub fn is_wave_meter_needed(&self) -> bool {
        self.media_playing.load(Ordering::Acquire)
            && !self.is_sleeping()
            && self.liquid_wave_enabled.load(Ordering::Acquire)
    }
}

/// Shared Tauri application state. Locks are short-lived and never held across `.await`.
#[derive(Debug)]
pub struct AppState {
    pub store: Arc<Mutex<IslandStore>>,
    pub overlay: SharedOverlayState,
    pub flags: Arc<RuntimeFlags>,
    pub last_external_hwnd: Arc<AtomicIsize>,
    pub media: MediaBridge,
    pub audio: AudioBridge,
    pub activity: Arc<ActivityHub>,
    pub scheduler: SchedulerHandle,
    pub capture: Arc<CaptureManager>,
    pub commands: Arc<CommandIndex>,
    pub hotkeys: HotkeyController,
    pub calendar: CalendarWatcher,
    pub ai_stream_cancel: Mutex<Arc<AtomicBool>>,
    pub ai_stream_generation: Arc<AtomicU64>,
    pub telemetry: SharedTelemetry,
    pub cancel: CancellationToken,
}
