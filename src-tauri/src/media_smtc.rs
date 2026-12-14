//! Background Windows Global System Media Transport Controls (SMTC) listener.
//!
//! Runs on a dedicated MTA COM thread (`COINIT_MULTITHREADED`), reads track metadata, album art
//! thumbnail, and dominant accent color, and dispatches Play/Pause/Next/Previous transport commands.

use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};

use island_core::{MediaCommand, MediaSnapshot};
use tauri::AppHandle;
use tokio_util::sync::CancellationToken;

use crate::monitors::ActivityHub;

pub type SharedMediaSnapshot = Arc<Mutex<MediaSnapshot>>;

#[derive(Debug, Clone, Copy)]
pub enum MediaWorkerMsg {
    Command(MediaCommand),
    Wake,
}

/// Handle owned by Tauri state to inspect the latest media snapshot and issue transport commands.
#[derive(Debug, Clone)]
pub struct MediaBridge {
    pub state: SharedMediaSnapshot,
    tx: Sender<MediaWorkerMsg>,
}

impl MediaBridge {
    /// Sends a playback command to the SMTC worker thread.
    pub fn send(&self, cmd: MediaCommand) {
        let _ = self.tx.send(MediaWorkerMsg::Command(cmd));
    }

    /// Returns a cloned snapshot of the latest media session.
    #[must_use]
    pub fn snapshot(&self) -> MediaSnapshot {
        self.state
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default()
    }
}

/// Spawns the background Windows SMTC worker and returns its control handle.
pub fn spawn_media_worker(
    app: AppHandle,
    hub: Arc<ActivityHub>,
    media_playing: Arc<AtomicBool>,
    cancel: CancellationToken,
) -> MediaBridge {
    let state = Arc::new(Mutex::new(MediaSnapshot::default()));
    let (tx, rx) = mpsc::channel::<MediaWorkerMsg>();

    #[cfg(windows)]
    winrt::spawn(
        app,
        hub,
        Arc::clone(&state),
        media_playing,
        tx.clone(),
        rx,
        cancel,
    );

    #[cfg(not(windows))]
    {
        let _ = (app, hub, media_playing, rx, cancel);
    }

    MediaBridge { state, tx }
}

#[cfg(windows)]
mod winrt {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
    use std::time::{Duration, Instant};

    use island_core::{Activity, ActivityKey, MediaCommand, MediaSnapshot, PlaybackStatus};
    use tauri::{AppHandle, Emitter};
    use tokio_util::sync::CancellationToken;
    use windows::Foundation::TypedEventHandler;
    use windows::Media::Control::{
        CurrentSessionChangedEventArgs, GlobalSystemMediaTransportControlsSession,
        GlobalSystemMediaTransportControlsSessionManager,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus, MediaPropertiesChangedEventArgs,
        PlaybackInfoChangedEventArgs, TimelinePropertiesChangedEventArgs,
    };
    use windows::Storage::Streams::{DataReader, IRandomAccessStreamReference};
    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};

    use super::{ActivityHub, MediaWorkerMsg, SharedMediaSnapshot};

    const MAX_THUMBNAIL_BYTES: u64 = 2 * 1024 * 1024;
    const TICKS_PER_SEC: f64 = 10_000_000.0;
    /// 100-nanosecond ticks between Windows epoch (1601-01-01) and Unix epoch (1970-01-01).
    const WIN_TO_UNIX_EPOCH_TICKS: i64 = 116_444_736_000_000_000;

    struct ComGuard(bool);

    impl Drop for ComGuard {
        fn drop(&mut self) {
            if self.0 {
                // SAFETY: Matches a successful `CoInitializeEx` on this exact worker thread.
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
        timeline_token: Option<i64>,
    }

    impl Drop for SubscribedSession {
        fn drop(&mut self) {
            if let Some(token) = self.media_token.take() {
                let _ = self.session.RemoveMediaPropertiesChanged(token);
            }
            if let Some(token) = self.playback_token.take() {
                let _ = self.session.RemovePlaybackInfoChanged(token);
            }
            if let Some(token) = self.timeline_token.take() {
                let _ = self.session.RemoveTimelinePropertiesChanged(token);
            }
        }
    }

    pub fn spawn(
        app: AppHandle,
        hub: Arc<ActivityHub>,
        shared: SharedMediaSnapshot,
        media_playing: Arc<AtomicBool>,
        wake_tx: Sender<MediaWorkerMsg>,
        rx: Receiver<MediaWorkerMsg>,
        cancel: CancellationToken,
    ) {
        let spawn_result = std::thread::Builder::new()
            .name("island-smtc-worker".into())
            .spawn(move || {
                run_worker(&app, &hub, &shared, &media_playing, &wake_tx, &rx, &cancel);
            });

        if let Err(err) = spawn_result {
            tracing::error!(error = %err, "failed to spawn smtc worker thread");
        }
    }

    fn run_worker(
        app: &AppHandle,
        hub: &ActivityHub,
        shared: &SharedMediaSnapshot,
        media_playing: &AtomicBool,
        wake_tx: &Sender<MediaWorkerMsg>,
        rx: &Receiver<MediaWorkerMsg>,
        cancel: &CancellationToken,
    ) {
        // SAFETY: Initializing MTA COM apartment for this dedicated background thread.
        let com_ok = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
        let _com_guard = ComGuard(com_ok);

        let manager = loop {
            if cancel.is_cancelled() {
                return;
            }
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
            let wtx = wake_tx.clone();
            let handler = TypedEventHandler::<
                GlobalSystemMediaTransportControlsSessionManager,
                CurrentSessionChangedEventArgs,
            >::new(move |_, _| {
                sc.store(true, Ordering::Release);
                sd.store(true, Ordering::Release);
                let _ = wtx.send(MediaWorkerMsg::Wake);
                Ok(())
            });
            manager.CurrentSessionChanged(&handler).ok()
        };

        let mut active: Option<SubscribedSession> = None;
        let mut last_sync = Instant::now();
        let mut force_publish = false;
        let mut seek_grace_until: Option<Instant> = None;
        let mut cached_track_key = String::new();
        let mut cached_art: (Option<String>, Option<String>) = (None, None);

        while !cancel.is_cancelled() {
            if session_changed.swap(false, Ordering::AcqRel) {
                active = manager
                    .GetCurrentSession()
                    .ok()
                    .map(|s| subscribe_session(s, &state_dirty, wake_tx));
                state_dirty.store(true, Ordering::Release);
            }

            let is_playing_now = media_playing.load(Ordering::Acquire);
            let in_seek_grace = seek_grace_until.is_some_and(|until| Instant::now() < until);
            let sync_interval = if is_playing_now {
                Duration::from_millis(1500)
            } else {
                Duration::from_millis(3000)
            };
            let periodic_due = last_sync.elapsed() >= sync_interval;
            if (!in_seek_grace && (state_dirty.swap(false, Ordering::AcqRel) || periodic_due))
                || force_publish
            {
                if active.is_none() || periodic_due {
                    let latest = manager.GetCurrentSession().ok();
                    if active.as_ref().map(|a| &a.session) != latest.as_ref() {
                        active = latest.map(|s| subscribe_session(s, &state_dirty, wake_tx));
                    }
                }

                let (updated, has_authoritative_ts) = read_session_state(
                    active.as_ref().map(|a| &a.session),
                    &mut cached_track_key,
                    &mut cached_art,
                );
                media_playing.store(updated.is_playing(), Ordering::Release);
                publish_state(
                    app,
                    hub,
                    shared,
                    updated,
                    has_authoritative_ts,
                    force_publish,
                );
                force_publish = false;
                last_sync = Instant::now();
            }

            // Event-driven sleep: WinRT handlers wake `rx` immediately (<1ms latency), while idle
            // timeouts drop to 3s (~93% fewer wakeups than 200ms polling).
            let wait = if let Some(until) = seek_grace_until {
                let rem = until.saturating_duration_since(Instant::now());
                if rem.is_zero() {
                    seek_grace_until = None;
                    Duration::from_millis(50)
                } else {
                    rem.min(Duration::from_millis(250))
                }
            } else if media_playing.load(Ordering::Acquire) {
                Duration::from_millis(1500)
            } else {
                Duration::from_millis(3000)
            };

            match rx.recv_timeout(wait) {
                Ok(MediaWorkerMsg::Wake) => {
                    // Coalesce burst WinRT wakes before syncing once.
                    while let Ok(MediaWorkerMsg::Wake) = rx.try_recv() {}
                }
                Ok(MediaWorkerMsg::Command(mut cmd)) => {
                    // Coalesce burst `Seek` commands so rapid scrubbing never backlogs COM.
                    if matches!(cmd, MediaCommand::Seek { .. }) {
                        while let Ok(msg) = rx.try_recv() {
                            match msg {
                                MediaWorkerMsg::Wake => {}
                                MediaWorkerMsg::Command(next_cmd) => {
                                    if matches!(next_cmd, MediaCommand::Seek { .. }) {
                                        cmd = next_cmd;
                                    } else if let Some(sub) = active.as_ref() {
                                        let _ = execute_command(&sub.session, next_cmd);
                                    }
                                }
                            }
                        }
                    }

                    if active.is_none() {
                        active = manager
                            .GetCurrentSession()
                            .ok()
                            .map(|s| subscribe_session(s, &state_dirty, wake_tx));
                    }
                    if let Some(sub) = active.as_ref() {
                        let accepted = execute_command(&sub.session, cmd);
                        if let MediaCommand::Seek { position_secs } = cmd {
                            if accepted {
                                // Hold a brief grace window so pre-seek stale SMTC snapshots
                                // never snap the UI thumb back while the player seeks asynchronously.
                                if let Ok(mut guard) = shared.lock() {
                                    guard.position_secs = position_secs as f64;
                                    guard.sampled_at_ms = chrono::Utc::now().timestamp_millis();
                                }
                                seek_grace_until =
                                    Some(Instant::now() + Duration::from_millis(650));
                            } else {
                                let label = sub
                                    .session
                                    .SourceAppUserModelId()
                                    .map(|id| format_source_app(&id.to_string_lossy()))
                                    .unwrap_or_else(|_| "Player".into());
                                let _ = app.emit(
                                    "island://media-notice",
                                    format!("{label} doesn't support taskbar seeking"),
                                );
                                seek_grace_until = None;
                                force_publish = true;
                            }
                        }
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

    fn subscribe_session(
        session: GlobalSystemMediaTransportControlsSession,
        state_dirty: &Arc<AtomicBool>,
        wake_tx: &Sender<MediaWorkerMsg>,
    ) -> SubscribedSession {
        let media_token = {
            let sd = Arc::clone(state_dirty);
            let wtx = wake_tx.clone();
            let handler = TypedEventHandler::<
                GlobalSystemMediaTransportControlsSession,
                MediaPropertiesChangedEventArgs,
            >::new(move |_, _| {
                sd.store(true, Ordering::Release);
                let _ = wtx.send(MediaWorkerMsg::Wake);
                Ok(())
            });
            session.MediaPropertiesChanged(&handler).ok()
        };

        let playback_token = {
            let sd = Arc::clone(state_dirty);
            let wtx = wake_tx.clone();
            let handler = TypedEventHandler::<
                GlobalSystemMediaTransportControlsSession,
                PlaybackInfoChangedEventArgs,
            >::new(move |_, _| {
                sd.store(true, Ordering::Release);
                let _ = wtx.send(MediaWorkerMsg::Wake);
                Ok(())
            });
            session.PlaybackInfoChanged(&handler).ok()
        };

        let timeline_token = {
            let sd = Arc::clone(state_dirty);
            let wtx = wake_tx.clone();
            let handler = TypedEventHandler::<
                GlobalSystemMediaTransportControlsSession,
                TimelinePropertiesChangedEventArgs,
            >::new(move |_, _| {
                sd.store(true, Ordering::Release);
                let _ = wtx.send(MediaWorkerMsg::Wake);
                Ok(())
            });
            session.TimelinePropertiesChanged(&handler).ok()
        };

        SubscribedSession {
            session,
            media_token,
            playback_token,
            timeline_token,
        }
    }

    fn read_session_state(
        session: Option<&GlobalSystemMediaTransportControlsSession>,
        cached_track_key: &mut String,
        cached_art: &mut (Option<String>, Option<String>),
    ) -> (MediaSnapshot, bool) {
        let Some(session) = session else {
            cached_track_key.clear();
            *cached_art = (None, None);
            return (MediaSnapshot::default(), false);
        };

        let mut snap = MediaSnapshot::default();
        let mut has_authoritative_ts = false;

        if let Ok(app_id) = session.SourceAppUserModelId() {
            snap.source_app = format_source_app(&app_id.to_string_lossy());
        }

        if let Ok(info) = session.GetPlaybackInfo() {
            if let Ok(raw_status) = info.PlaybackStatus() {
                snap.status = map_playback_status(raw_status);
            }
            if let Ok(controls) = info.Controls() {
                snap.can_play_pause = controls.IsPlayPauseToggleEnabled().unwrap_or(true);
                snap.can_next = controls.IsNextEnabled().unwrap_or(true);
                snap.can_previous = controls.IsPreviousEnabled().unwrap_or(true);
                snap.can_seek = controls.IsPlaybackPositionEnabled().unwrap_or(false);
            }
        }

        if let Ok(timeline) = session.GetTimelineProperties() {
            let start = timeline.StartTime().map(|t| t.duration).unwrap_or(0);
            let end = timeline.EndTime().map(|t| t.duration).unwrap_or(0);
            let pos = timeline.Position().map(|t| t.duration).unwrap_or(0);
            let dur_ticks = end.saturating_sub(start).max(0);
            let pos_ticks = pos
                .saturating_sub(start)
                .clamp(0, dur_ticks.max(pos.max(0)));
            snap.duration_secs = dur_ticks as f64 / TICKS_PER_SEC;
            snap.position_secs = pos_ticks as f64 / TICKS_PER_SEC;

            let now_ms = chrono::Utc::now().timestamp_millis();
            // Prefer SMTC's `LastUpdatedTime` when valid while playing so sparse updates stay accurate.
            let updated_ms = timeline
                .LastUpdatedTime()
                .ok()
                .and_then(|dt| {
                    let unix_ticks = dt.universal_time.checked_sub(WIN_TO_UNIX_EPOCH_TICKS)?;
                    (unix_ticks > 0).then_some(unix_ticks / 10_000)
                })
                .filter(|&ms| {
                    let delta = now_ms.saturating_sub(ms);
                    delta >= 0 && (delta as f64 / 1000.0) <= snap.duration_secs.max(10.0) + 5.0
                });
            if snap.status == PlaybackStatus::Playing {
                if let Some(ms) = updated_ms {
                    snap.sampled_at_ms = ms;
                    has_authoritative_ts = true;
                } else {
                    snap.sampled_at_ms = now_ms;
                }
            } else {
                snap.sampled_at_ms = now_ms;
            }
        }

        if let Ok(props) = session
            .TryGetMediaPropertiesAsync()
            .and_then(|op| op.join())
        {
            snap.title = props
                .Title()
                .map(|h| h.to_string_lossy().trim().to_owned())
                .unwrap_or_default();
            snap.artist = props
                .Artist()
                .map(|h| h.to_string_lossy().trim().to_owned())
                .unwrap_or_default();
            snap.album = props
                .AlbumTitle()
                .map(|h| h.to_string_lossy().trim().to_owned())
                .unwrap_or_default();

            let next_key = format!("{}|{}|{}", snap.source_app, snap.title, snap.artist);
            if next_key != *cached_track_key {
                *cached_track_key = next_key;
                *cached_art = props
                    .Thumbnail()
                    .ok()
                    .and_then(|thumb| extract_thumbnail_and_accent(&thumb))
                    .unwrap_or((None, None));
            }

            snap.artwork_data_url.clone_from(&cached_art.0);
            snap.accent_hex.clone_from(&cached_art.1);
        }

        (snap, has_authoritative_ts)
    }

    fn extract_thumbnail_and_accent(
        thumb: &IRandomAccessStreamReference,
    ) -> Option<(Option<String>, Option<String>)> {
        let stream = thumb.OpenReadAsync().ok()?.join().ok()?;
        let size = stream.Size().ok()?;
        if size == 0 || size > MAX_THUMBNAIL_BYTES {
            return None;
        }
        let size_u32 = u32::try_from(size).ok()?;
        let reader = DataReader::CreateDataReader(&stream).ok()?;
        let loaded = reader.LoadAsync(size_u32).ok()?.join().ok()?;
        let mut bytes = vec![0u8; loaded as usize];
        reader.ReadBytes(&mut bytes).ok()?;

        Some(super::process_artwork_bytes(&bytes))
    }

    fn format_source_app(aumid: &str) -> String {
        let lower = aumid.to_ascii_lowercase();
        if lower.contains("spotify") {
            "SPOTIFY".into()
        } else if lower.contains("chrome") {
            "CHROME".into()
        } else if lower.contains("msedge") || lower.contains("edge") {
            "EDGE".into()
        } else if lower.contains("firefox") {
            "FIREFOX".into()
        } else if lower.contains("brave") {
            "BRAVE".into()
        } else if lower.contains("vlc") {
            "VLC".into()
        } else if lower.contains("applemusic") || lower.contains("itunes") {
            "APPLE MUSIC".into()
        } else {
            let trimmed = aumid
                .rsplit(['\\', '/', '!', '.'])
                .find(|part| !part.is_empty() && !part.eq_ignore_ascii_case("exe"))
                .unwrap_or("MEDIA");
            trimmed.to_ascii_uppercase()
        }
    }

    fn effective_position_secs(snap: &MediaSnapshot, now_ms: i64) -> f64 {
        let base = if snap.status == PlaybackStatus::Playing && snap.sampled_at_ms > 0 {
            let elapsed = now_ms.saturating_sub(snap.sampled_at_ms) as f64 / 1000.0;
            snap.position_secs + elapsed.max(0.0)
        } else {
            snap.position_secs
        };
        if snap.duration_secs > 0.0 {
            base.clamp(0.0, snap.duration_secs)
        } else {
            base.max(0.0)
        }
    }

    fn publish_state(
        app: &AppHandle,
        hub: &ActivityHub,
        shared: &SharedMediaSnapshot,
        mut next: MediaSnapshot,
        has_authoritative_ts: bool,
        force: bool,
    ) {
        let now_ms = chrono::Utc::now().timestamp_millis();
        let changed = if let Ok(mut guard) = shared.lock() {
            let same_track = guard.title == next.title
                && guard.artist == next.artist
                && guard.album == next.album
                && guard.source_app == next.source_app;
            let same_meta = same_track
                && guard.status == next.status
                && guard.can_play_pause == next.can_play_pause
                && guard.can_next == next.can_next
                && guard.can_previous == next.can_previous
                && guard.can_seek == next.can_seek
                && (guard.duration_secs - next.duration_secs).abs() < 0.5
                && guard.artwork_data_url == next.artwork_data_url;

            // When a player (like Spotify Desktop) sends stale `Position` with `LastUpdatedTime = 0`,
            // preserve our running `sampled_at_ms` anchor instead of resetting backwards every 1.5s.
            let raw_pos_same = (guard.position_secs - next.position_secs).abs() < 0.8;
            if same_meta && !force && !has_authoritative_ts && raw_pos_same {
                false
            } else {
                // If transitioning Playing -> Paused on a sparse player whose raw `Position` didn't
                // advance, freeze at the interpolated position so the bar doesn't jump backwards.
                if same_track
                    && guard.status == PlaybackStatus::Playing
                    && next.status == PlaybackStatus::Paused
                    && !has_authoritative_ts
                    && raw_pos_same
                {
                    next.position_secs = effective_position_secs(&guard, now_ms);
                    next.sampled_at_ms = now_ms;
                }

                let eff_guard = effective_position_secs(&guard, now_ms);
                let eff_next = effective_position_secs(&next, now_ms);
                let same_core = !force && same_meta && (eff_guard - eff_next).abs() < 1.5;

                if !same_core {
                    *guard = next.clone();
                    true
                } else {
                    false
                }
            }
        } else {
            false
        };

        if changed {
            if next.has_session() {
                hub.upsert(
                    ActivityKey::Media,
                    Activity::Media {
                        title: next.title.clone(),
                        artist: next.artist.clone(),
                        is_playing: next.is_playing(),
                        accent_hex: next.accent_hex.clone(),
                    },
                );
            } else {
                hub.remove(ActivityKey::Media);
            }
            let _ = app.emit("island://media-update", next);
        }
    }

    fn execute_command(
        session: &GlobalSystemMediaTransportControlsSession,
        cmd: MediaCommand,
    ) -> bool {
        let op = match cmd {
            MediaCommand::TogglePlayPause => session.TryTogglePlayPauseAsync(),
            MediaCommand::Next => session.TrySkipNextAsync(),
            MediaCommand::Previous => session.TrySkipPreviousAsync(),
            MediaCommand::Seek { position_secs } => {
                let start_ticks = session
                    .GetTimelineProperties()
                    .ok()
                    .and_then(|t| t.StartTime().ok())
                    .map_or(0, |t| t.duration);
                let target_ticks = start_ticks.saturating_add(
                    i64::try_from(position_secs)
                        .unwrap_or(0)
                        .saturating_mul(10_000_000),
                );
                session.TryChangePlaybackPositionAsync(target_ticks)
            }
        };
        op.and_then(|async_op| async_op.join()).unwrap_or_default()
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
}

/// Decodes raw SMTC artwork once, extracts the WCAG-lifted dominant accent hex, and downscales to
/// a compact `<= 160x160` JPEG data URL (~6-14 KB instead of multi-MB cover art) to minimize IPC
/// serialization cost and WebView2 decoded texture VRAM.
#[cfg_attr(not(windows), allow(dead_code))]
fn process_artwork_bytes(bytes: &[u8]) -> (Option<String>, Option<String>) {
    use base64::Engine as _;
    use image::codecs::jpeg::JpegEncoder;

    const ARTWORK_MAX_DIM: u32 = 160;
    const ARTWORK_JPEG_QUALITY: u8 = 82;

    if let Ok(img) = image::load_from_memory(bytes) {
        let accent = extract_dominant_accent_hex(&img);
        let resized = if img.width() > ARTWORK_MAX_DIM || img.height() > ARTWORK_MAX_DIM {
            img.thumbnail(ARTWORK_MAX_DIM, ARTWORK_MAX_DIM)
        } else {
            img
        };
        let rgb = resized.to_rgb8();
        let mut out = Vec::with_capacity(8192);
        if JpegEncoder::new_with_quality(&mut out, ARTWORK_JPEG_QUALITY)
            .encode_image(&rgb)
            .is_ok()
        {
            let b64 = base64::engine::general_purpose::STANDARD.encode(&out);
            return (Some(format!("data:image/jpeg;base64,{b64}")), accent);
        }
        return (None, accent);
    }

    let mime = sniff_image_mime(bytes);
    let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
    (Some(format!("data:{mime};base64,{b64}")), None)
}

#[cfg_attr(not(windows), allow(dead_code))]
fn sniff_image_mime(bytes: &[u8]) -> &'static str {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        "image/png"
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        "image/jpeg"
    } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        "image/webp"
    } else if bytes.starts_with(b"BM") {
        "image/bmp"
    } else {
        "image/png"
    }
}

/// Computes a vibrant, readability-clamped accent hex color from a pre-decoded album image.
#[cfg_attr(not(windows), allow(dead_code))]
fn extract_dominant_accent_hex(img: &image::DynamicImage) -> Option<String> {
    let small = img.thumbnail(24, 24).to_rgb8();

    let mut r_sum = 0.0_f64;
    let mut g_sum = 0.0_f64;
    let mut b_sum = 0.0_f64;
    let mut w_sum = 0.0_f64;

    for px in small.pixels() {
        let [r, g, b] = px.0;
        let max_c = r.max(g).max(b) as f64;
        let min_c = r.min(g).min(b) as f64;
        let chroma = (max_c - min_c) / 255.0;
        let luma = (0.299 * f64::from(r) + 0.587 * f64::from(g) + 0.114 * f64::from(b)) / 255.0;
        // Weight vibrant mid-tone pixels heavily so dark/white margins don't wash out the accent.
        let weight = 0.1 + chroma * 4.0 * (1.0 - (luma - 0.52).abs().min(0.5));
        r_sum += f64::from(r) * weight;
        g_sum += f64::from(g) * weight;
        b_sum += f64::from(b) * weight;
        w_sum += weight;
    }

    if w_sum <= f64::EPSILON {
        return None;
    }

    let mut r = (r_sum / w_sum).clamp(0.0, 255.0);
    let mut g = (g_sum / w_sum).clamp(0.0, 255.0);
    let mut b = (b_sum / w_sum).clamp(0.0, 255.0);

    // Lift overly dark accents so waves and progress bars remain luminous on OLED dark shells.
    let luma = 0.299 * r + 0.587 * g + 0.114 * b;
    if luma < 95.0 {
        let boost = (95.0 - luma) * 0.85;
        r = (r + boost).min(245.0);
        g = (g + boost).min(245.0);
        b = (b + boost).min(245.0);
    }

    Some(format!(
        "#{:02x}{:02x}{:02x}",
        r.round() as u8,
        g.round() as u8,
        b.round() as u8
    ))
}

#[cfg(test)]
mod tests {
    use super::process_artwork_bytes;
    use base64::Engine as _;
    use image::{ImageFormat, Rgb, RgbImage};
    use std::io::Cursor;

    #[test]
    fn downscales_large_album_art_to_compact_160px_jpeg_and_extracts_accent() -> Result<(), String>
    {
        let mut src = RgbImage::new(640, 640);
        for px in src.pixels_mut() {
            *px = Rgb([232, 93, 117]);
        }
        let mut raw_png = Cursor::new(Vec::new());
        src.write_to(&mut raw_png, ImageFormat::Png)
            .map_err(|e| format!("encode test png: {e}"))?;

        let (data_url, accent) = process_artwork_bytes(raw_png.get_ref());
        let url = data_url.ok_or_else(|| "missing processed artwork data url".to_owned())?;
        let b64 = url
            .strip_prefix("data:image/jpeg;base64,")
            .ok_or_else(|| "expected compact jpeg data url".to_owned())?;
        let decoded_bytes = base64::engine::general_purpose::STANDARD
            .decode(b64)
            .map_err(|e| format!("decode b64: {e}"))?;
        let decoded = image::load_from_memory(&decoded_bytes)
            .map_err(|e| format!("decode resized jpeg: {e}"))?;
        assert!(decoded.width() <= 160 && decoded.height() <= 160);
        assert!(accent.is_some_and(|hex| hex.starts_with('#') && hex.len() == 7));
        Ok(())
    }
}
