//! Zero-idle-SQL background Pomodoro timer & natural-language reminder scheduler.
//!
//! Caches the next pending reminder timestamp in memory (`next_due_secs`) and parks on an `mpsc`
//! wakeup channel for up to 30 seconds when idle, performing **0 SQLite queries** until a reminder
//! is actually due or mutated, while ticking cleanly at 1 Hz only during active Pomodoro sessions.

use std::collections::HashSet;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use island_core::{
    Activity, ActivityKey, IslandStore, KeepAwakeSnapshot, ReminderId, StatusHudEvent,
    TimerSnapshot,
};
use tauri::{AppHandle, Emitter};
use tokio_util::sync::CancellationToken;

use crate::monitors::ActivityHub;
use crate::state::RuntimeFlags;

#[derive(Debug)]
struct TimerRuntime {
    running: bool,
    remaining_secs: u64,
    total_secs: u64,
    ends_at_ms: Option<i64>,
    alerted_reminders: HashSet<i64>,
    awake_active: bool,
    awake_duration_mins: Option<u32>,
    awake_ends_at_ms: Option<i64>,
    auto_awake_app: Option<String>,
}

impl Default for TimerRuntime {
    fn default() -> Self {
        Self {
            running: false,
            remaining_secs: 25 * 60,
            total_secs: 25 * 60,
            ends_at_ms: None,
            alerted_reminders: HashSet::new(),
            awake_active: false,
            awake_duration_mins: None,
            awake_ends_at_ms: None,
            auto_awake_app: None,
        }
    }
}

/// Shared handle to control the Pomodoro timer, Keep Awake (Caffeine), and reminder alerts.
#[derive(Debug, Clone)]
pub struct SchedulerHandle {
    state: Arc<Mutex<TimerRuntime>>,
    next_due_secs: Arc<AtomicI64>,
    wake_tx: Sender<()>,
    hub: Arc<ActivityHub>,
    flags: Arc<RuntimeFlags>,
    app: AppHandle,
}

impl SchedulerHandle {
    /// Spawns the lightweight event-woken timer, Keep Awake, and reminder scheduler.
    pub fn spawn(
        app: AppHandle,
        store: Arc<Mutex<IslandStore>>,
        hub: Arc<ActivityHub>,
        flags: Arc<RuntimeFlags>,
        cancel: CancellationToken,
    ) -> Self {
        let state = Arc::new(Mutex::new(TimerRuntime::default()));
        let initial_due = store
            .lock()
            .ok()
            .and_then(|s| s.next_pending_reminder_due_at().ok().flatten())
            .unwrap_or(i64::MAX);
        let next_due_secs = Arc::new(AtomicI64::new(initial_due));
        let (wake_tx, wake_rx) = mpsc::channel::<()>();

        let handle = Self {
            state: Arc::clone(&state),
            next_due_secs: Arc::clone(&next_due_secs),
            wake_tx: wake_tx.clone(),
            hub: Arc::clone(&hub),
            flags: Arc::clone(&flags),
            app: app.clone(),
        };

        let cancel_waker = cancel.clone();
        let shutdown_tx = wake_tx;
        tauri::async_runtime::spawn(async move {
            cancel_waker.cancelled().await;
            let _ = shutdown_tx.send(());
        });

        let _ = std::thread::Builder::new()
            .name("island-timer-reminders".into())
            .spawn(move || {
                run_scheduler_loop(
                    &app,
                    &store,
                    &hub,
                    &flags,
                    &state,
                    &next_due_secs,
                    &wake_rx,
                    &cancel,
                );
            });

        handle
    }

    /// Re-reads the earliest pending reminder timestamp after any reminder mutation.
    pub fn refresh_next_due(&self, store: &Arc<Mutex<IslandStore>>) {
        let next = store
            .lock()
            .ok()
            .and_then(|s| s.next_pending_reminder_due_at().ok().flatten())
            .unwrap_or(i64::MAX);
        self.next_due_secs.store(next, Ordering::Release);
        let _ = self.wake_tx.send(());
    }

    #[must_use]
    pub fn snapshot(&self) -> TimerSnapshot {
        let now_ms = chrono::Utc::now().timestamp_millis();
        self.state
            .lock()
            .map(|rt| snapshot_from_runtime(&rt, now_ms))
            .unwrap_or_default()
    }

    pub fn start_or_resume(&self) -> TimerSnapshot {
        let now_ms = chrono::Utc::now().timestamp_millis();
        let snap = if let Ok(mut rt) = self.state.lock() {
            if rt.remaining_secs == 0 {
                rt.remaining_secs = rt.total_secs.max(60);
            }
            if !rt.running {
                rt.running = true;
                rt.ends_at_ms = Some(now_ms + (rt.remaining_secs as i64) * 1000);
            }
            snapshot_from_runtime(&rt, now_ms)
        } else {
            TimerSnapshot::default()
        };
        self.sync_timer_activity(&snap);
        let _ = self.wake_tx.send(());
        let _ = self.app.emit("island://timer-update", &snap);
        snap
    }

    pub fn pause(&self) -> TimerSnapshot {
        let now_ms = chrono::Utc::now().timestamp_millis();
        let snap = if let Ok(mut rt) = self.state.lock() {
            if rt.running {
                rt.remaining_secs = remaining_from_runtime(&rt, now_ms);
                rt.running = false;
                rt.ends_at_ms = None;
            }
            snapshot_from_runtime(&rt, now_ms)
        } else {
            TimerSnapshot::default()
        };
        self.hub.remove(ActivityKey::TimerRunning);
        let _ = self.wake_tx.send(());
        let _ = self.app.emit("island://timer-update", &snap);
        snap
    }

    pub fn add_minutes(&self, minutes: u64) -> TimerSnapshot {
        let add_secs = minutes.saturating_mul(60);
        let now_ms = chrono::Utc::now().timestamp_millis();
        let snap = if let Ok(mut rt) = self.state.lock() {
            if rt.running {
                let current_rem = remaining_from_runtime(&rt, now_ms);
                let next_rem = current_rem.saturating_add(add_secs).min(8 * 3600);
                rt.remaining_secs = next_rem;
                rt.total_secs = rt.total_secs.max(next_rem);
                rt.ends_at_ms = Some(now_ms + (next_rem as i64) * 1000);
            } else {
                rt.remaining_secs = rt.remaining_secs.saturating_add(add_secs).min(8 * 3600);
                rt.total_secs = rt.total_secs.max(rt.remaining_secs);
            }
            snapshot_from_runtime(&rt, now_ms)
        } else {
            TimerSnapshot::default()
        };
        self.sync_timer_activity(&snap);
        let _ = self.wake_tx.send(());
        let _ = self.app.emit("island://timer-update", &snap);
        snap
    }

    pub fn reset(&self) -> TimerSnapshot {
        let now_ms = chrono::Utc::now().timestamp_millis();
        let snap = if let Ok(mut rt) = self.state.lock() {
            rt.running = false;
            rt.remaining_secs = rt.total_secs.max(60);
            rt.ends_at_ms = None;
            snapshot_from_runtime(&rt, now_ms)
        } else {
            TimerSnapshot::default()
        };
        self.hub.remove(ActivityKey::TimerRunning);
        self.hub.remove(ActivityKey::TimerAlert);
        let _ = self.wake_tx.send(());
        let _ = self.app.emit("island://timer-update", &snap);
        snap
    }

    pub fn set_preset_minutes(&self, minutes: u64) -> TimerSnapshot {
        let secs = minutes.clamp(1, 240) * 60;
        let now_ms = chrono::Utc::now().timestamp_millis();
        let snap = if let Ok(mut rt) = self.state.lock() {
            rt.running = false;
            rt.total_secs = secs;
            rt.remaining_secs = secs;
            rt.ends_at_ms = None;
            snapshot_from_runtime(&rt, now_ms)
        } else {
            TimerSnapshot::default()
        };
        self.hub.remove(ActivityKey::TimerRunning);
        self.hub.remove(ActivityKey::TimerAlert);
        let _ = self.wake_tx.send(());
        let _ = self.app.emit("island://timer-update", &snap);
        snap
    }

    pub fn dismiss_alert(&self) {
        self.hub.remove(ActivityKey::TimerAlert);
    }

    pub fn clear_alerted_reminder(&self, id: ReminderId) {
        if let Ok(mut rt) = self.state.lock() {
            rt.alerted_reminders.remove(&id.0);
        }
        self.hub.remove(ActivityKey::TimerAlert);
    }

    #[must_use]
    pub fn keep_awake_snapshot(&self) -> KeepAwakeSnapshot {
        let now_ms = chrono::Utc::now().timestamp_millis();
        self.state
            .lock()
            .map(|rt| keep_awake_from_runtime(&rt, now_ms))
            .unwrap_or_default()
    }

    pub fn set_keep_awake(&self, active: bool, duration_mins: Option<u32>) -> KeepAwakeSnapshot {
        let now_ms = chrono::Utc::now().timestamp_millis();
        let snap = if let Ok(mut rt) = self.state.lock() {
            apply_keep_awake_locked(&mut rt, active, duration_mins, now_ms)
        } else {
            KeepAwakeSnapshot::default()
        };
        self.publish_keep_awake_change(&snap);
        snap
    }

    pub fn toggle_keep_awake(&self, duration_mins: Option<u32>) -> KeepAwakeSnapshot {
        let now_ms = chrono::Utc::now().timestamp_millis();
        let snap = if let Ok(mut rt) = self.state.lock() {
            let effective_manual = is_manual_awake_active(&rt, now_ms);
            let next_active = !(effective_manual && duration_mins.is_none());
            apply_keep_awake_locked(&mut rt, next_active, duration_mins, now_ms)
        } else {
            KeepAwakeSnapshot::default()
        };
        self.publish_keep_awake_change(&snap);
        snap
    }

    /// Updates automatic app-aware Keep Awake without ever overriding a manual Keep Awake session.
    pub fn set_auto_keep_awake(&self, app_name: Option<&str>) {
        let now_ms = chrono::Utc::now().timestamp_millis();
        let maybe_snap = if let Ok(mut rt) = self.state.lock() {
            if rt.auto_awake_app.as_deref() == app_name {
                None
            } else {
                rt.auto_awake_app = app_name.map(str::to_owned);
                Some(keep_awake_from_runtime(&rt, now_ms))
            }
        } else {
            None
        };
        if let Some(snap) = maybe_snap {
            let _ = self.wake_tx.send(());
            let _ = self.app.emit("island://keep-awake-update", &snap);
        }
    }

    fn publish_keep_awake_change(&self, snap: &KeepAwakeSnapshot) {
        let _ = self.wake_tx.send(());
        let _ = self.app.emit("island://keep-awake-update", snap);
        if self.flags.status_hud_enabled() && !self.flags.is_screen_locked() {
            let detail = if !snap.active {
                "Off".to_owned()
            } else if let Some(mins) = snap.duration_mins {
                format_duration_preset(mins)
            } else {
                "Indefinite".to_owned()
            };
            let _ = self.app.emit(
                "island://status-hud",
                StatusHudEvent {
                    kind: "awake".into(),
                    label: "Keep Awake".into(),
                    detail,
                    active: snap.active,
                },
            );
        }
    }

    fn sync_timer_activity(&self, snap: &TimerSnapshot) {
        if snap.running && snap.remaining_secs > 0 {
            self.hub.upsert(
                ActivityKey::TimerRunning,
                Activity::TimerRunning {
                    remaining_secs: snap.remaining_secs,
                    total_secs: snap.total_secs,
                },
            );
        } else {
            self.hub.remove(ActivityKey::TimerRunning);
        }
    }
}

fn remaining_from_runtime(rt: &TimerRuntime, now_ms: i64) -> u64 {
    if rt.running
        && let Some(end) = rt.ends_at_ms
    {
        let diff_ms = end.saturating_sub(now_ms).max(0);
        ((diff_ms + 999) / 1000) as u64
    } else {
        rt.remaining_secs
    }
}

fn snapshot_from_runtime(rt: &TimerRuntime, now_ms: i64) -> TimerSnapshot {
    TimerSnapshot {
        running: rt.running,
        remaining_secs: remaining_from_runtime(rt, now_ms),
        total_secs: rt.total_secs,
        ends_at_ms: rt.ends_at_ms,
    }
}

fn apply_keep_awake_locked(
    rt: &mut TimerRuntime,
    active: bool,
    duration_mins: Option<u32>,
    now_ms: i64,
) -> KeepAwakeSnapshot {
    let clamped_mins = duration_mins.map(|m| m.clamp(5, 720));
    rt.awake_active = active;
    if active {
        rt.awake_duration_mins = clamped_mins;
        rt.awake_ends_at_ms = clamped_mins.map(|m| now_ms + i64::from(m).saturating_mul(60_000));
    } else {
        rt.awake_duration_mins = None;
        rt.awake_ends_at_ms = None;
    }
    keep_awake_from_runtime(rt, now_ms)
}

fn format_duration_preset(mins: u32) -> String {
    if mins >= 60 && mins % 60 == 0 {
        format!("{}h", mins / 60)
    } else {
        format!("{mins}m")
    }
}

fn is_manual_awake_active(rt: &TimerRuntime, now_ms: i64) -> bool {
    if !rt.awake_active {
        return false;
    }
    rt.awake_ends_at_ms.is_none_or(|end| end > now_ms)
}

fn keep_awake_from_runtime(rt: &TimerRuntime, now_ms: i64) -> KeepAwakeSnapshot {
    if rt.awake_active {
        if let Some(end) = rt.awake_ends_at_ms {
            let diff_ms = end.saturating_sub(now_ms).max(0);
            let rem_secs = ((diff_ms + 999) / 1000) as u64;
            if rem_secs > 0 {
                return KeepAwakeSnapshot {
                    active: true,
                    duration_mins: rt.awake_duration_mins,
                    ends_at_ms: Some(end),
                    remaining_secs: Some(rem_secs),
                    auto_app: None,
                };
            }
        } else {
            return KeepAwakeSnapshot {
                active: true,
                duration_mins: None,
                ends_at_ms: None,
                remaining_secs: None,
                auto_app: None,
            };
        }
    }
    if let Some(app_name) = &rt.auto_awake_app {
        return KeepAwakeSnapshot {
            active: true,
            duration_mins: None,
            ends_at_ms: None,
            remaining_secs: None,
            auto_app: Some(app_name.clone()),
        };
    }
    KeepAwakeSnapshot::default()
}

#[cfg(windows)]
struct KeepAwakeOsGuard {
    applied: bool,
}

#[cfg(windows)]
impl KeepAwakeOsGuard {
    const fn new() -> Self {
        Self { applied: false }
    }

    fn sync(&mut self, active: bool) {
        if self.applied == active {
            return;
        }
        use windows::Win32::System::Power::{
            ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED, SetThreadExecutionState,
        };
        let state = if active {
            ES_CONTINUOUS | ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED
        } else {
            ES_CONTINUOUS
        };
        // SAFETY: Thread-local Win32 power-state hint owned exclusively by the long-lived
        // `island-timer-reminders` thread and guaranteed cleared via `Drop` on shutdown.
        let prev = unsafe { SetThreadExecutionState(state) };
        if prev.0 != 0 {
            self.applied = active;
        } else {
            tracing::warn!(active, "SetThreadExecutionState returned 0");
        }
    }
}

#[cfg(windows)]
impl Drop for KeepAwakeOsGuard {
    fn drop(&mut self) {
        self.sync(false);
    }
}

#[cfg(not(windows))]
struct KeepAwakeOsGuard;

#[cfg(not(windows))]
impl KeepAwakeOsGuard {
    const fn new() -> Self {
        Self
    }

    const fn sync(&mut self, _active: bool) {}
}

#[expect(
    clippy::too_many_arguments,
    reason = "single background scheduler thread owns timer, Keep Awake, and reminder state"
)]
fn run_scheduler_loop(
    app: &AppHandle,
    store: &Arc<Mutex<IslandStore>>,
    hub: &Arc<ActivityHub>,
    flags: &RuntimeFlags,
    state: &Arc<Mutex<TimerRuntime>>,
    next_due_secs: &AtomicI64,
    wake_rx: &Receiver<()>,
    cancel: &CancellationToken,
) {
    let mut last_published_rem: Option<u64> = None;
    let mut last_awake_bucket: Option<u64> = None;
    let mut awake_guard = KeepAwakeOsGuard::new();

    while !cancel.is_cancelled() {
        let now_ms = chrono::Utc::now().timestamp_millis();
        let now_secs = now_ms / 1000;

        // 0. Sync Keep Awake (Caffeine) execution state & timed auto-expiry on this owning thread.
        let mut awake_active_now = false;
        let mut awake_rem_secs: Option<u64> = None;
        let mut awake_expired_now = false;
        let mut awake_emit: Option<KeepAwakeSnapshot> = None;

        if let Ok(mut rt) = state.lock() {
            if rt.awake_active {
                if let Some(end) = rt.awake_ends_at_ms {
                    if now_ms >= end {
                        rt.awake_active = false;
                        rt.awake_duration_mins = None;
                        rt.awake_ends_at_ms = None;
                        awake_expired_now = true;
                        last_awake_bucket = None;
                        awake_active_now = rt.auto_awake_app.is_some();
                        awake_emit = Some(keep_awake_from_runtime(&rt, now_ms));
                    } else {
                        awake_active_now = true;
                        let snap = keep_awake_from_runtime(&rt, now_ms);
                        awake_rem_secs = snap.remaining_secs;
                        // Emit periodic countdown refresh at ceiling-minute boundaries (matching
                        // UI `ceil(remainingSecs / 60)` labels) and at 15s cadence below 1 minute.
                        let bucket = snap
                            .remaining_secs
                            .map(|s| if s > 60 { 60 + s.div_ceil(60) } else { s });
                        if bucket != last_awake_bucket {
                            last_awake_bucket = bucket;
                            awake_emit = Some(snap);
                        }
                    }
                } else {
                    awake_active_now = true;
                    last_awake_bucket = None;
                }
            } else {
                awake_active_now = rt.auto_awake_app.is_some();
                last_awake_bucket = None;
            }
        }

        awake_guard.sync(awake_active_now);
        if let Some(snap) = awake_emit {
            let _ = app.emit("island://keep-awake-update", snap);
        }
        if awake_expired_now && flags.status_hud_enabled() && !flags.is_screen_locked() {
            let _ = app.emit(
                "island://status-hud",
                StatusHudEvent {
                    kind: "awake".into(),
                    label: "Keep Awake".into(),
                    detail: "Ended".into(),
                    active: false,
                },
            );
        }

        // 1. Advance active Pomodoro countdown.
        let mut timer_running = false;
        let mut completed_now = false;
        let mut emit_snap: Option<TimerSnapshot> = None;

        if let Ok(mut rt) = state.lock()
            && rt.running
        {
            timer_running = true;
            let rem = remaining_from_runtime(&rt, now_ms);
            if rem == 0 {
                rt.running = false;
                rt.remaining_secs = 0;
                rt.ends_at_ms = None;
                completed_now = true;
                last_published_rem = None;
                emit_snap = Some(snapshot_from_runtime(&rt, now_ms));
            } else if last_published_rem != Some(rem) {
                rt.remaining_secs = rem;
                last_published_rem = Some(rem);
                emit_snap = Some(snapshot_from_runtime(&rt, now_ms));
            }
        }

        if let Some(snap) = emit_snap {
            if completed_now {
                hub.remove(ActivityKey::TimerRunning);
                hub.upsert(
                    ActivityKey::TimerAlert,
                    Activity::TimerAlert {
                        label: "Focus timer complete".into(),
                    },
                );
                let _ = app.emit("island://timer-alert", "Focus timer complete");
            } else {
                hub.upsert(
                    ActivityKey::TimerRunning,
                    Activity::TimerRunning {
                        remaining_secs: snap.remaining_secs,
                        total_secs: snap.total_secs,
                    },
                );
            }
            let _ = app.emit("island://timer-update", snap);
        }

        // 2. Check due SQLite reminders ONLY when `now_secs >= cached next_due_secs` (0 idle SQL!).
        let cached_due = next_due_secs.load(Ordering::Acquire);
        if cached_due != i64::MAX && now_secs >= cached_due {
            let due_items = store
                .lock()
                .ok()
                .and_then(|s| s.list_due_reminders(now_secs).ok())
                .unwrap_or_default();

            let mut all_already_alerted = true;
            for item in due_items {
                let newly_alerted = state
                    .lock()
                    .map(|mut rt| rt.alerted_reminders.insert(item.id.0))
                    .unwrap_or(false);
                if newly_alerted {
                    all_already_alerted = false;
                    hub.upsert(
                        ActivityKey::TimerAlert,
                        Activity::TimerAlert {
                            label: item.title.clone(),
                        },
                    );
                    let _ = app.emit("island://reminder-due", item);
                }
            }
            if all_already_alerted {
                // Avoid re-querying every wake while an overdue reminder remains un-dismissed;
                // mutations (`add`/`snooze`/`toggle`/`delete`) refresh `next_due_secs` immediately.
                let next_unalerted = store
                    .lock()
                    .ok()
                    .and_then(|s| s.list_reminders().ok())
                    .and_then(|all| {
                        let alerted = state
                            .lock()
                            .map(|rt| rt.alerted_reminders.clone())
                            .unwrap_or_default();
                        all.into_iter()
                            .filter(|r| !r.completed && !alerted.contains(&r.id.0))
                            .map(|r| r.due_at)
                            .min()
                    })
                    .unwrap_or(i64::MAX);
                next_due_secs.store(next_unalerted, Ordering::Release);
            }
        }

        // Compute exact sleep duration: 1s while Pomodoro runs, bounded by timed Keep Awake and
        // the next due SQLite reminder (up to 30s when idle).
        let next_due = next_due_secs.load(Ordering::Acquire);
        let mut sleep_secs = if timer_running {
            1
        } else if next_due == i64::MAX {
            30
        } else {
            next_due.saturating_sub(now_secs).clamp(1, 30) as u64
        };
        if let Some(rem) = awake_rem_secs {
            let awake_wait = if rem <= 15 { rem.max(1) } else { 15 };
            sleep_secs = sleep_secs.min(awake_wait);
        }
        let sleep_dur = Duration::from_secs(sleep_secs);

        match wake_rx.recv_timeout(sleep_dur) {
            Ok(()) => while wake_rx.try_recv().is_ok() {},
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
}
