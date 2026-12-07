//! Background Windows Global System Media Transport Controls (SMTC) listener.
//!
//! Runs on a dedicated MTA COM thread (`COINIT_MULTITHREADED`), subscribes to WinRT
//! `GlobalSystemMediaTransportControlsSessionManager` events, reads track metadata & playback
//! info, and executes Play/Pause/Next/Previous commands dispatched from the UI.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use windows::Foundation::TypedEventHandler;
use windows::Media::Control::{
    CurrentSessionChangedEventArgs, GlobalSystemMediaTransportControlsSession,
    GlobalSystemMediaTransportControlsSessionManager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus, MediaPropertiesChangedEventArgs,
    PlaybackInfoChangedEventArgs,
};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};

use super::{MediaCommand, MediaState, PlaybackStatus, SharedMediaState};

struct ComGuard(bool);

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.0 {
            unsafe {
                CoUninitialize();
            }
        }
    }
}

struct SubscribedSession {
    session: GlobalSystemMediaTransportControlsSession,
    media_token: Option<i64>,
    playback_token: Option<i64>,
}

impl Drop for SubscribedSession {
    fn drop(&mut self) {
        if let Some(token) = self.media_token.take() {
            let _ = self.session.RemoveMediaPropertiesChanged(token);
        }
        if let Some(token) = self.playback_token.take() {
            let _ = self.session.RemovePlaybackInfoChanged(token);
        }
    }
}

pub fn spawn_worker(
    shared: SharedMediaState,
    rx: Receiver<MediaCommand>,
    ctx: egui::Context,
) {
    let _ = std::thread::Builder::new()
        .name("island-smtc-worker".into())
        .spawn(move || run_worker(shared, rx, ctx));
}

fn run_worker(shared: SharedMediaState, rx: Receiver<MediaCommand>, ctx: egui::Context) {
    let com_ok = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
    let _com_guard = ComGuard(com_ok);

    // Retry briefly in case the shell media service is still starting up at login.
    let manager = loop {
        match GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
            .and_then(|op| op.join())
        {
            Ok(mgr) => break mgr,
            Err(_) => match rx.recv_timeout(Duration::from_secs(2)) {
                Err(RecvTimeoutError::Disconnected) => return,
                _ => continue,
            },
        }
    };

    let session_changed = Arc::new(AtomicBool::new(true));
    let state_dirty = Arc::new(AtomicBool::new(true));

    let manager_token = {
        let sc = Arc::clone(&session_changed);
        let sd = Arc::clone(&state_dirty);
        let handler = TypedEventHandler::<
            GlobalSystemMediaTransportControlsSessionManager,
            CurrentSessionChangedEventArgs,
        >::new(move |_, _| {
            sc.store(true, Ordering::Release);
            sd.store(true, Ordering::Release);
            Ok(())
        });
        manager.CurrentSessionChanged(&handler).ok()
    };

    let mut active: Option<SubscribedSession> = None;
    let mut last_sync = Instant::now();

    loop {
        if session_changed.swap(false, Ordering::AcqRel) {
            active = bind_current_session(&manager, &state_dirty);
            state_dirty.store(true, Ordering::Release);
        }

        let periodic_due = last_sync.elapsed() >= Duration::from_millis(1500);
        if state_dirty.swap(false, Ordering::AcqRel) || periodic_due {
            // Re-check current session periodically in case a player closed without firing an event.
            if active.is_none() || periodic_due {
                let latest = manager.GetCurrentSession().ok();
                if active.as_ref().map(|a| &a.session) != latest.as_ref() {
                    active = latest.map(|s| subscribe_session(s, &state_dirty));
                }
            }

            let updated = read_session_state(active.as_ref().map(|a| &a.session));
            publish_state(&shared, updated, &ctx);
            last_sync = Instant::now();
        }

        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(cmd) => {
                if active.is_none() {
                    active = bind_current_session(&manager, &state_dirty);
                }
                if let Some(sub) = active.as_ref() {
                    execute_command(&sub.session, cmd);
                    // Trigger an immediate refresh after issuing a transport command.
                    state_dirty.store(true, Ordering::Release);
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }

    drop(active);
    if let Some(token) = manager_token {
        let _ = manager.RemoveCurrentSessionChanged(token);
    }
}

fn bind_current_session(
    manager: &GlobalSystemMediaTransportControlsSessionManager,
    state_dirty: &Arc<AtomicBool>,
) -> Option<SubscribedSession> {
    let session = manager.GetCurrentSession().ok()?;
    Some(subscribe_session(session, state_dirty))
}

fn subscribe_session(
    session: GlobalSystemMediaTransportControlsSession,
    state_dirty: &Arc<AtomicBool>,
) -> SubscribedSession {

    let media_token = {
        let sd = Arc::clone(state_dirty);
        let handler = TypedEventHandler::<
            GlobalSystemMediaTransportControlsSession,
            MediaPropertiesChangedEventArgs,
        >::new(move |_, _| {
            sd.store(true, Ordering::Release);
            Ok(())
        });
        session.MediaPropertiesChanged(&handler).ok()
    };

    let playback_token = {
        let sd = Arc::clone(state_dirty);
        let handler = TypedEventHandler::<
            GlobalSystemMediaTransportControlsSession,
            PlaybackInfoChangedEventArgs,
        >::new(move |_, _| {
            sd.store(true, Ordering::Release);
            Ok(())
        });
        session.PlaybackInfoChanged(&handler).ok()
    };

    SubscribedSession {
        session,
        media_token,
        playback_token,
    }
}

fn read_session_state(
    session: Option<&GlobalSystemMediaTransportControlsSession>,
) -> MediaState {
    let Some(session) = session else {
        return MediaState::default();
    };

    let mut state = MediaState::default();

    if let Ok(info) = session.GetPlaybackInfo() {
        if let Ok(raw_status) = info.PlaybackStatus() {
            state.status = map_playback_status(raw_status);
        }
        if let Ok(controls) = info.Controls() {
            state.can_play_pause = controls.IsPlayPauseToggleEnabled().unwrap_or(true);
            state.can_next = controls.IsNextEnabled().unwrap_or(true);
            state.can_previous = controls.IsPreviousEnabled().unwrap_or(true);
        }
    }

    if let Ok(props) = session
        .TryGetMediaPropertiesAsync()
        .and_then(|op| op.join())
    {
        state.title = props
            .Title()
            .map(|h| h.to_string_lossy().trim().to_string())
            .unwrap_or_default();
        state.artist = props
            .Artist()
            .map(|h| h.to_string_lossy().trim().to_string())
            .unwrap_or_default();
        state.album = props
            .AlbumTitle()
            .map(|h| h.to_string_lossy().trim().to_string())
            .unwrap_or_default();
    }

    state
}

fn publish_state(shared: &SharedMediaState, mut next: MediaState, ctx: &egui::Context) {
    let changed = if let Ok(mut guard) = shared.lock() {
        next.paused_at = match next.status {
            PlaybackStatus::Paused => {
                if guard.status == PlaybackStatus::Paused {
                    guard.paused_at.or_else(|| Some(Instant::now()))
                } else {
                    Some(Instant::now())
                }
            }
            _ => None,
        };

        let is_different = guard.title != next.title
            || guard.artist != next.artist
            || guard.album != next.album
            || guard.status != next.status
            || guard.can_play_pause != next.can_play_pause
            || guard.can_next != next.can_next
            || guard.can_previous != next.can_previous;

        if is_different {
            *guard = next;
        }
        is_different
    } else {
        false
    };

    if changed {
        ctx.request_repaint();
    }
}

fn execute_command(session: &GlobalSystemMediaTransportControlsSession, cmd: MediaCommand) {
    let op = match cmd {
        MediaCommand::TogglePlayPause => session.TryTogglePlayPauseAsync(),
        MediaCommand::Next => session.TrySkipNextAsync(),
        MediaCommand::Previous => session.TrySkipPreviousAsync(),
    };

    if let Ok(async_op) = op {
        let _ = async_op.join();
    }
}

fn map_playback_status(
    status: GlobalSystemMediaTransportControlsSessionPlaybackStatus,
) -> PlaybackStatus {
    if status == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing {
        PlaybackStatus::Playing
    } else if status == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Paused {
        PlaybackStatus::Paused
    } else if status == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Stopped {
        PlaybackStatus::Stopped
    } else {
        PlaybackStatus::None
    }
}
