//! Windows Global System Media Transport Controls (SMTC) state and command bridge.

use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::time::Instant;

#[cfg(windows)]
mod windows_smtc;

/// Normalized playback state reported by the active media session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PlaybackStatus {
    Playing,
    Paused,
    Stopped,
    #[default]
    None,
}

/// Snapshot of the currently active system media session.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MediaState {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub status: PlaybackStatus,
    pub can_play_pause: bool,
    pub can_next: bool,
    pub can_previous: bool,
    /// Timestamp when playback transitioned to `Paused` (used for graceful idle fallback).
    pub paused_at: Option<Instant>,
}

impl MediaState {
    pub fn is_playing(&self) -> bool {
        self.status == PlaybackStatus::Playing
    }

    pub fn has_session_metadata(&self) -> bool {
        matches!(
            self.status,
            PlaybackStatus::Playing | PlaybackStatus::Paused
        ) && (!self.title.is_empty() || !self.artist.is_empty())
    }

    /// Returns true if the Dynamic Island should show the media card rather than the idle
    /// clock/CPU/RAM view.
    ///
    /// Keeps a paused track visible while the user is interacting with the expanded card or
    /// within a short grace window after pausing so Play/Pause toggling never disappears under
    /// the cursor.
    pub fn should_display_media(&self, is_expanded: bool) -> bool {
        if self.status == PlaybackStatus::Playing {
            return !self.title.is_empty() || !self.artist.is_empty();
        }
        if self.status == PlaybackStatus::Paused && self.has_session_metadata() {
            if is_expanded {
                return true;
            }
            if let Some(paused_at) = self.paused_at {
                return paused_at.elapsed().as_secs() < 10;
            }
        }
        false
    }
}

/// Playback commands dispatched from the UI to the background SMTC worker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaCommand {
    TogglePlayPause,
    Next,
    Previous,
}

pub type SharedMediaState = Arc<Mutex<MediaState>>;

/// Handle owned by the UI thread to read media state and issue transport controls.
#[derive(Clone)]
pub struct MediaHandle {
    pub state: SharedMediaState,
    tx: Sender<MediaCommand>,
}

impl MediaHandle {
    pub fn send(&self, cmd: MediaCommand) {
        let _ = self.tx.send(cmd);
    }

    pub fn snapshot(&self) -> MediaState {
        self.state
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default()
    }
}

/// Spawns the background media listener thread.
pub fn spawn_media_listener(ctx: egui::Context) -> MediaHandle {
    let state = Arc::new(Mutex::new(MediaState::default()));
    let (tx, rx) = mpsc::channel::<MediaCommand>();

    #[cfg(windows)]
    windows_smtc::spawn_worker(Arc::clone(&state), rx, ctx);

    #[cfg(not(windows))]
    {
        let _ = (rx, ctx);
    }

    MediaHandle { state, tx }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn media_display_logic_falls_back_when_idle() {
        let idle = MediaState::default();
        assert!(!idle.should_display_media(false));
        assert!(!idle.should_display_media(true));

        let playing = MediaState {
            title: "Midnight City".into(),
            artist: "M83".into(),
            status: PlaybackStatus::Playing,
            ..Default::default()
        };
        assert!(playing.should_display_media(false));
        assert!(playing.should_display_media(true));

        let recently_paused = MediaState {
            title: "Midnight City".into(),
            artist: "M83".into(),
            status: PlaybackStatus::Paused,
            paused_at: Some(Instant::now()),
            ..Default::default()
        };
        assert!(recently_paused.should_display_media(false));
        assert!(recently_paused.should_display_media(true));

        let stale_paused = MediaState {
            title: "Midnight City".into(),
            artist: "M83".into(),
            status: PlaybackStatus::Paused,
            paused_at: Instant::now().checked_sub(Duration::from_secs(30)),
            ..Default::default()
        };
        assert!(!stale_paused.should_display_media(false));
        assert!(stale_paused.should_display_media(true));

        let stopped = MediaState {
            title: "Midnight City".into(),
            artist: "M83".into(),
            status: PlaybackStatus::Stopped,
            ..Default::default()
        };
        assert!(!stopped.should_display_media(false));
        assert!(!stopped.should_display_media(true));
    }
}
