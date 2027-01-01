//! Event-driven live desktop activity monitors:
//! - Downloads progress (`ReadDirectoryChangesW` via `notify` — 0% idle CPU)
//! - AI Coding Agents (Claude Code & Codex transcript watcher + lightweight `127.0.0.1:47821` webhook)
//! - Microphone & Camera privacy indicators (`ConsentStore` registry)
//! - VPN tunnel adapter status (`GetAdaptersAddresses`)

use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use island_core::{
    Activity, ActivityKey, ActivityQueue, AgentEvent, CalendarEvent, IslandStore, fetch_ics_events,
    next_upcoming_meeting, parse_agent_jsonl_line,
};
use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher};
use tauri::{AppHandle, Emitter};
use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;

use crate::state::RuntimeFlags;

/// Shared activity state coordinating all live pill signals.
#[derive(Debug)]
pub struct ActivityHub {
    queue: Mutex<ActivityQueue>,
    app: AppHandle,
    last_primary: Mutex<Activity>,
}

impl ActivityHub {
    pub fn new(app: AppHandle) -> Arc<Self> {
        Arc::new(Self {
            queue: Mutex::new(ActivityQueue::new()),
            app,
            last_primary: Mutex::new(Activity::Idle),
        })
    }

    pub fn upsert(&self, key: ActivityKey, activity: Activity) {
        let primary = {
            let Ok(mut q) = self.queue.lock() else {
                return;
            };
            q.upsert(key, activity);
            q.primary()
        };
        self.emit_if_changed(primary);
    }

    pub fn remove(&self, key: ActivityKey) {
        let primary = {
            let Ok(mut q) = self.queue.lock() else {
                return;
            };
            q.remove(key);
            q.primary()
        };
        self.emit_if_changed(primary);
    }

    #[must_use]
    pub fn primary(&self) -> Activity {
        self.queue
            .lock()
            .map(|q| q.primary())
            .unwrap_or(Activity::Idle)
    }

    pub fn emit_status_hud(&self, event: island_core::StatusHudEvent) {
        let _ = self.app.emit("island://status-hud", event);
    }

    fn emit_if_changed(&self, next: Activity) {
        let changed = if let Ok(mut last) = self.last_primary.lock() {
            if *last != next {
                *last = next.clone();
                true
            } else {
                false
            }
        } else {
            false
        };

        if changed {
            let _ = self.app.emit("island://activity-update", next);
        }
    }
}

/// Returns the friendly name of the currently active VPN tunnel adapter, if any.
#[must_use]
pub fn active_vpn_name() -> Option<String> {
    #[cfg(windows)]
    {
        win32::detect_active_vpn()
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// Zero-thread async controller for optional read-only `.ics` calendar meeting countdowns.
/// Parks indefinitely with 0 network calls and 0 cached events whenever `calendar_ics_url` is `None`.
#[derive(Debug, Clone)]
pub struct CalendarWatcher {
    url: Arc<Mutex<Option<String>>>,
    notify: Arc<Notify>,
}

const CALENDAR_CACHE_KEY: &str = "calendar_events_cache";

impl CalendarWatcher {
    pub fn spawn(
        hub: Arc<ActivityHub>,
        store: Arc<Mutex<IslandStore>>,
        initial_url: Option<String>,
        cancel: CancellationToken,
    ) -> Self {
        let url = Arc::new(Mutex::new(initial_url));
        let notify = Arc::new(Notify::new());
        let watcher = Self {
            url: Arc::clone(&url),
            notify: Arc::clone(&notify),
        };

        tauri::async_runtime::spawn(async move {
            let mut cached_url: Option<String> = None;
            let mut events: Vec<CalendarEvent> = Vec::new();
            let mut last_fetch: Option<Instant> = None;

            loop {
                let desired_url = url.lock().ok().and_then(|g| g.clone());
                let Some(active_url) = desired_url else {
                    if !events.is_empty() || cached_url.is_some() {
                        events.clear();
                        events.shrink_to_fit();
                        cached_url = None;
                        last_fetch = None;
                        hub.remove(ActivityKey::Meeting);
                    }
                    tokio::select! {
                        () = cancel.cancelled() => break,
                        () = notify.notified() => continue,
                    }
                };
                let url_changed = cached_url.as_deref() != Some(active_url.as_str());
                if url_changed {
                    cached_url = Some(active_url.clone());
                    last_fetch = None;
                    events = store
                        .lock()
                        .ok()
                        .and_then(|s| s.get_kv_raw(CALENDAR_CACHE_KEY).ok().flatten())
                        .and_then(|(json, _)| {
                            serde_json::from_str::<Vec<CalendarEvent>>(&json).ok()
                        })
                        .unwrap_or_default();
                }

                let needs_fetch =
                    last_fetch.is_none_or(|ts| ts.elapsed() >= Duration::from_secs(15 * 60));
                if needs_fetch {
                    match fetch_ics_events(&active_url).await {
                        Ok(fetched) => {
                            if let Ok(json) = serde_json::to_string(&fetched)
                                && let Ok(guard) = store.lock()
                            {
                                let _ = guard.set_kv_raw(CALENDAR_CACHE_KEY, &json);
                            }
                            events = fetched;
                        }
                        Err(err) => {
                            tracing::debug!(error = %err, "calendar ICS refresh skipped");
                        }
                    }
                    last_fetch = Some(Instant::now());
                }

                let now_ts = chrono::Utc::now().timestamp();
                if let Some(meeting) = next_upcoming_meeting(&events, now_ts) {
                    hub.upsert(
                        ActivityKey::Meeting,
                        Activity::Meeting {
                            title: meeting.title,
                            starts_in_mins: meeting.starts_in_mins,
                            in_progress: meeting.in_progress,
                            join_url: meeting.join_url,
                        },
                    );
                } else {
                    hub.remove(ActivityKey::Meeting);
                }

                tokio::select! {
                    () = cancel.cancelled() => break,
                    () = notify.notified() => {},
                    () = tokio::time::sleep(Duration::from_secs(60)) => {},
                }
            }
        });

        watcher
    }

    pub fn configure(&self, next_url: Option<String>) {
        if let Ok(mut guard) = self.url.lock() {
            if *guard == next_url {
                return;
            }
            *guard = next_url;
        }
        self.notify.notify_one();
    }
}

/// Spawns all low-overhead desktop activity watchers.
pub fn spawn_all_monitors(
    hub: Arc<ActivityHub>,
    flags: Arc<RuntimeFlags>,
    cancel: CancellationToken,
) {
    spawn_downloads_watcher(Arc::clone(&hub), cancel.clone());
    spawn_agent_fs_watcher(Arc::clone(&hub), cancel.clone());
    spawn_agent_loopback_webhook(Arc::clone(&hub), cancel.clone());

    #[cfg(windows)]
    win32::spawn_privacy_and_vpn_monitor(hub, flags, cancel);

    #[cfg(not(windows))]
    {
        let _ = flags;
    }
}

fn spawn_downloads_watcher(hub: Arc<ActivityHub>, cancel: CancellationToken) {
    let Some(downloads_dir) = user_profile_dir().map(|p| p.join("Downloads")) else {
        return;
    };
    if !downloads_dir.exists() {
        return;
    }

    let _ = std::thread::Builder::new()
        .name("island-downloads-watch".into())
        .spawn(move || {
            let (tx, rx) = std::sync::mpsc::channel::<notify::Result<Event>>();
            let Ok(mut watcher) = RecommendedWatcher::new(
                move |res| {
                    let _ = tx.send(res);
                },
                notify::Config::default(),
            ) else {
                return;
            };
            if watcher
                .watch(&downloads_dir, RecursiveMode::NonRecursive)
                .is_err()
            {
                return;
            }

            let mut tracked: HashMap<PathBuf, (u64, Instant)> = HashMap::new();
            let mut last_active: Option<Instant> = None;

            while !cancel.is_cancelled() {
                match rx.recv_timeout(Duration::from_millis(1200)) {
                    Ok(Ok(event)) => {
                        for path in event.paths {
                            if !is_active_download_temp(&path) {
                                continue;
                            }
                            if let Ok(meta) = std::fs::metadata(&path) {
                                let size = meta.len();
                                let now = Instant::now();
                                let speed_mbps =
                                    tracked.get(&path).map_or(0.0, |(prev_size, prev_time)| {
                                        let dt = now.duration_since(*prev_time).as_secs_f32();
                                        if dt > 0.1 {
                                            let delta = size.saturating_sub(*prev_size) as f32;
                                            delta / (1024.0 * 1024.0) / dt
                                        } else {
                                            0.0
                                        }
                                    });
                                tracked.insert(path.clone(), (size, now));
                                last_active = Some(now);

                                let display_name = clean_download_name(&path);
                                hub.upsert(
                                    ActivityKey::Download,
                                    Activity::Download {
                                        file_name: display_name,
                                        size_label: format_bytes(size),
                                        speed_mbps: speed_mbps.max(0.0),
                                        progress: None,
                                    },
                                );
                            }
                        }
                    }
                    Ok(Err(_)) | Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                        if let Some(t) = last_active
                            && t.elapsed() >= Duration::from_secs(4)
                        {
                            tracked.clear();
                            last_active = None;
                            hub.remove(ActivityKey::Download);
                        }
                    }
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                }
            }
        });
}

fn spawn_agent_fs_watcher(hub: Arc<ActivityHub>, cancel: CancellationToken) {
    let Some(home) = user_profile_dir() else {
        return;
    };
    let targets = [
        ("Claude Code", home.join(".claude").join("projects")),
        ("Codex", home.join(".codex").join("sessions")),
    ];
    let existing: Vec<(&'static str, PathBuf)> =
        targets.into_iter().filter(|(_, p)| p.exists()).collect();
    if existing.is_empty() {
        return;
    }

    let _ = std::thread::Builder::new()
        .name("island-agent-fs-watch".into())
        .spawn(move || {
            let (tx, rx) = std::sync::mpsc::channel::<notify::Result<Event>>();
            let Ok(mut watcher) = RecommendedWatcher::new(
                move |res| {
                    let _ = tx.send(res);
                },
                notify::Config::default(),
            ) else {
                return;
            };
            for (_, dir) in &existing {
                let _ = watcher.watch(dir, RecursiveMode::Recursive);
            }

            let mut last_agent_update: Option<Instant> = None;

            while !cancel.is_cancelled() {
                match rx.recv_timeout(Duration::from_secs(3)) {
                    Ok(Ok(event)) => {
                        for path in event.paths {
                            if path.extension().and_then(|e| e.to_str()) != Some("jsonl") {
                                continue;
                            }
                            let agent_name = existing
                                .iter()
                                .find(|(_, root)| path.starts_with(root))
                                .map_or("AI Agent", |(name, _)| *name);

                            if let Some(tail) = read_last_line(&path)
                                && let Some(ev) = parse_agent_jsonl_line(agent_name, &tail)
                            {
                                apply_agent_event(&hub, &ev);
                                last_agent_update = Some(Instant::now());
                            }
                        }
                    }
                    Ok(Err(_)) | Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                        if let Some(t) = last_agent_update
                            && t.elapsed() >= Duration::from_secs(20)
                        {
                            last_agent_update = None;
                            hub.remove(ActivityKey::AgentAttention);
                        }
                    }
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                }
            }
        });
}

/// Maximum simultaneous loopback webhook connections to bound memory & task count.
const MAX_WEBHOOK_CONCURRENCY: usize = 8;
/// Read timeout per loopback webhook connection so hung sockets cannot leak tasks.
const WEBHOOK_READ_TIMEOUT: Duration = Duration::from_secs(2);
const MAX_AGENT_NAME_CHARS: usize = 48;
const MAX_AGENT_SUMMARY_CHARS: usize = 160;

/// Zero-dependency loopback HTTP webhook on `127.0.0.1:47821` accepting `POST /agent` JSON
/// payloads (`{"agentName":"Claude Code","summary":"Running tests","waitingApproval":false}`).
fn spawn_agent_loopback_webhook(hub: Arc<ActivityHub>, cancel: CancellationToken) {
    // shortcut: minimal single-request HTTP/1.1 parser over loopback `tokio::net::TcpListener`
    // avoids pulling `axum`/`hyper` into the binary; upgrade only if full REST routing is needed.
    tauri::async_runtime::spawn(async move {
        let Ok(listener) = tokio::net::TcpListener::bind("127.0.0.1:47821").await else {
            return;
        };
        let permits = Arc::new(tokio::sync::Semaphore::new(MAX_WEBHOOK_CONCURRENCY));
        loop {
            tokio::select! {
                () = cancel.cancelled() => break,
                accepted = listener.accept() => {
                    let Ok((mut stream, _)) = accepted else { continue };
                    let Ok(permit) = Arc::clone(&permits).try_acquire_owned() else {
                        // Drop immediately under flood without spawning unbounded tasks.
                        continue;
                    };
                    let hub_ref = Arc::clone(&hub);
                    tokio::spawn(async move {
                        let _permit = permit;
                        use tokio::io::{AsyncReadExt, AsyncWriteExt};
                        let mut buf = Vec::with_capacity(1024);
                        let mut chunk = [0u8; 1024];
                        let deadline = tokio::time::Instant::now() + WEBHOOK_READ_TIMEOUT;

                        // Read until full HTTP headers + `Content-Length` bytes arrive (bounded to 4 KB),
                        // handling split TCP writes from PowerShell / Python / curl cleanly.
                        loop {
                            let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
                            if remaining.is_zero() || buf.len() >= 4096 {
                                break;
                            }
                            let cap = (4096 - buf.len()).min(chunk.len());
                            let read_res =
                                tokio::time::timeout(remaining, stream.read(&mut chunk[..cap]))
                                    .await;
                            match read_res {
                                Ok(Ok(0)) | Err(_) => break,
                                Ok(Ok(n)) => {
                                    buf.extend_from_slice(&chunk[..n]);
                                    if webhook_request_complete(&buf) {
                                        break;
                                    }
                                }
                                Ok(Err(_)) => return,
                            }
                        }

                        if buf.is_empty() {
                            return;
                        }
                        let req = String::from_utf8_lossy(&buf);
                        let response: &[u8] = match parse_webhook_request(&req) {
                            Ok(ev) => {
                                apply_agent_event(&hub_ref, &ev);
                                b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok"
                            }
                            Err(WebhookReject::ForbiddenOrigin) => {
                                b"HTTP/1.1 403 Forbidden\r\nContent-Length: 9\r\nConnection: close\r\n\r\nforbidden"
                            }
                            Err(WebhookReject::InvalidRoute) => {
                                b"HTTP/1.1 404 Not Found\r\nContent-Length: 9\r\nConnection: close\r\n\r\nnot found"
                            }
                            Err(WebhookReject::BadPayload) => {
                                b"HTTP/1.1 400 Bad Request\r\nContent-Length: 11\r\nConnection: close\r\n\r\nbad request"
                            }
                        };
                        let _ = stream.write_all(response).await;
                    });
                }
            }
        }
    });
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WebhookReject {
    ForbiddenOrigin,
    InvalidRoute,
    BadPayload,
}

fn webhook_request_complete(buf: &[u8]) -> bool {
    let Some(header_end) = buf.windows(4).position(|w| w == b"\r\n\r\n") else {
        return false;
    };
    let body_start = header_end + 4;
    let headers = String::from_utf8_lossy(&buf[..header_end]);
    let content_len = headers
        .lines()
        .skip(1)
        .find_map(|line| {
            let (name, val) = line.split_once(':')?;
            name.trim()
                .eq_ignore_ascii_case("content-length")
                .then(|| val.trim().parse::<usize>().ok())
                .flatten()
        })
        .unwrap_or(0);
    buf.len().saturating_sub(body_start) >= content_len
}

fn is_allowed_loopback_host(val: &str) -> bool {
    let lower = val.trim().to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "127.0.0.1:47821" | "localhost:47821" | "[::1]:47821" | "127.0.0.1" | "localhost"
    )
}

fn parse_webhook_request(raw: &str) -> Result<AgentEvent, WebhookReject> {
    let (head, body) = raw
        .split_once("\r\n\r\n")
        .ok_or(WebhookReject::BadPayload)?;
    let mut lines = head.lines();
    let request_line = lines.next().ok_or(WebhookReject::InvalidRoute)?;
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or_default();
    let path = parts.next().unwrap_or_default();
    if method != "POST" || path != "/agent" {
        return Err(WebhookReject::InvalidRoute);
    }

    // Reject browser cross-origin / `no-cors` / DNS-rebinding requests to prevent web-page pill spoofing.
    for header in lines {
        if let Some((name, val)) = header.split_once(':') {
            let clean_name = name.trim();
            if clean_name.eq_ignore_ascii_case("origin")
                || clean_name.eq_ignore_ascii_case("sec-fetch-site")
            {
                return Err(WebhookReject::ForbiddenOrigin);
            }
            if clean_name.eq_ignore_ascii_case("host") && !is_allowed_loopback_host(val) {
                return Err(WebhookReject::ForbiddenOrigin);
            }
        }
    }

    serde_json::from_str::<AgentEvent>(body.trim()).map_err(|_| WebhookReject::BadPayload)
}

fn clamp_chars(s: &str, max_chars: usize) -> String {
    s.trim().chars().take(max_chars).collect()
}

fn apply_agent_event(hub: &ActivityHub, ev: &AgentEvent) {
    if ev.finished {
        hub.remove(ActivityKey::AgentAttention);
    } else {
        let agent_name = clamp_chars(&ev.agent_name, MAX_AGENT_NAME_CHARS);
        let summary = clamp_chars(&ev.summary, MAX_AGENT_SUMMARY_CHARS);
        hub.upsert(
            ActivityKey::AgentAttention,
            Activity::AgentAttention {
                agent_name: if agent_name.is_empty() {
                    "AI Agent".into()
                } else {
                    agent_name
                },
                summary,
                waiting_approval: ev.waiting_approval,
            },
        );
    }
}

fn read_last_line(path: &Path) -> Option<String> {
    let mut file = File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    let start = len.saturating_sub(4096);
    file.seek(SeekFrom::Start(start)).ok()?;
    let mut buf = String::new();
    file.read_to_string(&mut buf).ok()?;
    buf.lines()
        .rev()
        .find(|line| !line.trim().is_empty())
        .map(str::to_owned)
}

fn is_active_download_temp(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "crdownload" | "part" | "tmp" | "download"
    )
}

fn clean_download_name(path: &Path) -> String {
    let raw = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("Download");
    for suffix in [".crdownload", ".part", ".tmp", ".download"] {
        if let Some(stripped) = raw.strip_suffix(suffix)
            && !stripped.is_empty()
        {
            return stripped.to_owned();
        }
    }
    raw.to_owned()
}

fn format_bytes(bytes: u64) -> String {
    const GIB: f64 = 1024.0 * 1024.0 * 1024.0;
    const MIB: f64 = 1024.0 * 1024.0;
    const KIB: f64 = 1024.0;
    let b = bytes as f64;
    if b >= GIB {
        format!("{:.1} GB", b / GIB)
    } else if b >= MIB {
        format!("{:.0} MB", b / MIB)
    } else {
        format!("{:.0} KB", (b / KIB).max(1.0))
    }
}

fn user_profile_dir() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
}

#[cfg(windows)]
mod win32 {
    use std::ffi::c_void;
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use island_core::{Activity, ActivityKey, PrivacySource};
    use tokio_util::sync::CancellationToken;
    use windows::Win32::Foundation::{
        CloseHandle, ERROR_BUFFER_OVERFLOW, ERROR_NO_MORE_ITEMS, ERROR_SUCCESS, HANDLE,
        WAIT_OBJECT_0,
    };
    use windows::Win32::NetworkManagement::IpHelper::{
        GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_DNS_SERVER, GAA_FLAG_SKIP_MULTICAST,
        GetAdaptersAddresses, IF_TYPE_PPP, IF_TYPE_TUNNEL, IP_ADAPTER_ADDRESSES_LH,
    };
    use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
    use windows::Win32::Networking::WinSock::AF_UNSPEC;
    use windows::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_NOTIFY, KEY_READ, REG_NOTIFY_CHANGE_LAST_SET,
        REG_NOTIFY_CHANGE_NAME, REG_VALUE_TYPE, RegCloseKey, RegEnumKeyExW,
        RegNotifyChangeKeyValue, RegOpenKeyExW, RegQueryValueExW,
    };
    use windows::Win32::System::Threading::{
        CreateEventW, ResetEvent, SetEvent, WaitForMultipleObjects,
    };
    use windows::core::PCWSTR;

    use crate::state::RuntimeFlags;

    use super::ActivityHub;

    const MIC_CONSENT_KEY: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone";
    const CAM_CONSENT_KEY: &str =
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\webcam";
    const VPN_POLL_MS: u32 = 12_000;

    struct RegGuard(HKEY);

    impl Drop for RegGuard {
        fn drop(&mut self) {
            // SAFETY: `self.0` is an open HKEY acquired from `RegOpenKeyExW`.
            unsafe {
                let _ = RegCloseKey(self.0);
            }
        }
    }

    struct EventGuard(HANDLE);

    impl Drop for EventGuard {
        fn drop(&mut self) {
            if !self.0.is_invalid() && !self.0.0.is_null() {
                // SAFETY: `self.0` is an owned Win32 event handle returned by `CreateEventW`.
                unsafe {
                    let _ = CloseHandle(self.0);
                }
            }
        }
    }

    fn open_notify_key(subkey: &str) -> Option<RegGuard> {
        let wide = to_wide(subkey);
        let mut hkey = HKEY::default();
        // SAFETY: Opening read/notify HKCU ConsentStore key.
        let status = unsafe {
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(wide.as_ptr()),
                Some(0),
                KEY_READ | KEY_NOTIFY,
                &mut hkey,
            )
        };
        if status == ERROR_SUCCESS {
            Some(RegGuard(hkey))
        } else {
            None
        }
    }

    fn arm_registry_watch(hkey: HKEY, event: HANDLE) -> bool {
        // SAFETY: `hkey` is a valid HKCU key opened with `KEY_NOTIFY` and `event` is a live auto/manual-reset event.
        unsafe {
            let _ = ResetEvent(event);
            RegNotifyChangeKeyValue(
                hkey,
                true,
                REG_NOTIFY_CHANGE_NAME | REG_NOTIFY_CHANGE_LAST_SET,
                Some(event),
                true,
            ) == ERROR_SUCCESS
        }
    }

    fn refresh_privacy_activity(hub: &ActivityHub) {
        let mic_app = active_capability_app(MIC_CONSENT_KEY);
        let cam_app = active_capability_app(CAM_CONSENT_KEY);
        match (mic_app, cam_app) {
            (Some(app), Some(_)) => hub.upsert(
                ActivityKey::Privacy,
                Activity::Privacy {
                    source: PrivacySource::Both,
                    app_name: app,
                },
            ),
            (Some(app), None) => hub.upsert(
                ActivityKey::Privacy,
                Activity::Privacy {
                    source: PrivacySource::Microphone,
                    app_name: app,
                },
            ),
            (None, Some(app)) => hub.upsert(
                ActivityKey::Privacy,
                Activity::Privacy {
                    source: PrivacySource::Camera,
                    app_name: app,
                },
            ),
            (None, None) => hub.remove(ActivityKey::Privacy),
        }
    }

    fn refresh_vpn_activity(hub: &ActivityHub, adapter_buf: &mut Vec<u8>) {
        if let Some(vpn_name) = detect_active_vpn_with_buf(adapter_buf) {
            hub.upsert(
                ActivityKey::Vpn,
                Activity::Vpn {
                    name: vpn_name,
                    connected: true,
                },
            );
        } else {
            hub.remove(ActivityKey::Vpn);
        }
    }

    pub fn spawn_privacy_and_vpn_monitor(
        hub: Arc<ActivityHub>,
        flags: Arc<RuntimeFlags>,
        cancel: CancellationToken,
    ) {
        let _ = std::thread::Builder::new()
            .name("island-privacy-vpn".into())
            .spawn(move || {
                // Create Win32 kernel events for zero-CPU event-driven mic/cam detection + clean shutdown.
                // SAFETY: Creating unnamed Win32 event objects owned by this worker via `EventGuard`.
                let Ok(stop_ev) = (unsafe { CreateEventW(None, true, false, PCWSTR::null()) })
                else {
                    return;
                };
                let stop_guard = EventGuard(stop_ev);
                let stop_raw = stop_ev.0 as isize;
                let cancel_watcher = cancel.clone();
                tauri::async_runtime::spawn(async move {
                    cancel_watcher.cancelled().await;
                    // SAFETY: Signaling `stop_ev` wakes `WaitForMultipleObjects` cleanly on shutdown.
                    unsafe {
                        let _ = SetEvent(HANDLE(stop_raw as *mut c_void));
                    }
                });

                let mic_key = open_notify_key(MIC_CONSENT_KEY);
                let cam_key = open_notify_key(CAM_CONSENT_KEY);
                let mic_ev = mic_key.as_ref().and_then(|_| {
                    // SAFETY: Creating unnamed manual-reset event owned via `EventGuard`.
                    unsafe { CreateEventW(None, true, false, PCWSTR::null()) }
                        .ok()
                        .map(EventGuard)
                });
                let cam_ev = cam_key.as_ref().and_then(|_| {
                    // SAFETY: Creating unnamed manual-reset event owned via `EventGuard`.
                    unsafe { CreateEventW(None, true, false, PCWSTR::null()) }
                        .ok()
                        .map(EventGuard)
                });

                if let (Some(k), Some(ev)) = (&mic_key, &mic_ev) {
                    let _ = arm_registry_watch(k.0, ev.0);
                }
                if let (Some(k), Some(ev)) = (&cam_key, &cam_ev) {
                    let _ = arm_registry_watch(k.0, ev.0);
                }

                // Reuse a single adapter buffer across VPN checks (zero per-poll 16 KB allocations).
                let mut adapter_buf = vec![0u8; 16 * 1024];
                let mut last_vpn_check = Instant::now();
                let mut bt_tick_counter: u8 = 0;
                let mut seen_bt_names: std::collections::HashSet<String> =
                    crate::toggles::query_bluetooth_batteries()
                        .into_iter()
                        .map(|d| d.name)
                        .collect();

                refresh_privacy_activity(&hub);
                refresh_vpn_activity(&hub, &mut adapter_buf);

                let mut wait_handles: Vec<HANDLE> = Vec::with_capacity(3);
                wait_handles.push(stop_guard.0);
                let mic_wait_idx = mic_ev.as_ref().map(|ev| {
                    let idx = wait_handles.len() as u32;
                    wait_handles.push(ev.0);
                    idx
                });
                let cam_wait_idx = cam_ev.as_ref().map(|ev| {
                    let idx = wait_handles.len() as u32;
                    wait_handles.push(ev.0);
                    idx
                });

                while !cancel.is_cancelled() {
                    // Block in kernel with 0% CPU until mic/cam registry changes, shutdown fires,
                    // or the 12-second VPN refresh window elapses.
                    // SAFETY: All handles in `wait_handles` are owned by guards alive across this wait.
                    let wait_res =
                        unsafe { WaitForMultipleObjects(&wait_handles, false, VPN_POLL_MS) };
                    if cancel.is_cancelled() || wait_res == WAIT_OBJECT_0 {
                        break;
                    }

                    let mut privacy_changed = false;
                    if let Some(idx) = mic_wait_idx
                        && wait_res.0 == WAIT_OBJECT_0.0 + idx
                    {
                        if let (Some(k), Some(ev)) = (&mic_key, &mic_ev) {
                            let _ = arm_registry_watch(k.0, ev.0);
                        }
                        privacy_changed = true;
                    }
                    if let Some(idx) = cam_wait_idx
                        && wait_res.0 == WAIT_OBJECT_0.0 + idx
                    {
                        if let (Some(k), Some(ev)) = (&cam_key, &cam_ev) {
                            let _ = arm_registry_watch(k.0, ev.0);
                        }
                        privacy_changed = true;
                    }

                    if privacy_changed && !flags.is_screen_locked() {
                        refresh_privacy_activity(&hub);
                    }

                    if last_vpn_check.elapsed() >= Duration::from_millis(u64::from(VPN_POLL_MS)) {
                        if !flags.is_sleeping() {
                            refresh_vpn_activity(&hub, &mut adapter_buf);
                            // Fallback scan only if registry watch handles could not be opened.
                            if mic_wait_idx.is_none() || cam_wait_idx.is_none() {
                                refresh_privacy_activity(&hub);
                            }
                            // Piggyback lightweight Bluetooth battery connect check every 24s (0 extra threads).
                            bt_tick_counter = bt_tick_counter.wrapping_add(1);
                            if bt_tick_counter % 2 == 0 {
                                let current_bt = crate::toggles::query_bluetooth_batteries();
                                let mut next_seen =
                                    std::collections::HashSet::with_capacity(current_bt.len());
                                for dev in &current_bt {
                                    if !seen_bt_names.contains(&dev.name)
                                        && flags.status_hud_enabled()
                                        && !flags.is_expanded()
                                    {
                                        hub.emit_status_hud(island_core::StatusHudEvent {
                                            kind: "bluetooth".into(),
                                            label: dev.name.clone(),
                                            detail: format!("{}%", dev.battery_percent),
                                            active: true,
                                        });
                                    }
                                    next_seen.insert(dev.name.clone());
                                }
                                seen_bt_names = next_seen;
                            }
                        }
                        last_vpn_check = Instant::now();
                    }
                }
            });
    }

    fn active_capability_app(base_subkey: &str) -> Option<String> {
        // Check both packaged UWP apps and `NonPackaged` Win32 apps.
        find_active_in_key(base_subkey)
            .or_else(|| find_active_in_key(&format!(r"{base_subkey}\NonPackaged")))
    }

    fn find_active_in_key(subkey: &str) -> Option<String> {
        let wide = to_wide(subkey);
        let mut hkey = HKEY::default();
        // SAFETY: Opening read-only HKCU ConsentStore key.
        if unsafe {
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(wide.as_ptr()),
                Some(0),
                KEY_READ,
                &mut hkey,
            )
        }
        .is_err()
        {
            return None;
        }
        let _guard = RegGuard(hkey);

        let mut idx = 0u32;
        let mut name_buf = [0u16; 256];
        loop {
            let mut len = name_buf.len() as u32;
            // SAFETY: Enumerating subkey names into `name_buf`.
            let err = unsafe {
                RegEnumKeyExW(
                    hkey,
                    idx,
                    Some(windows::core::PWSTR(name_buf.as_mut_ptr())),
                    &mut len,
                    None,
                    None,
                    None,
                    None,
                )
            };
            if err == ERROR_NO_MORE_ITEMS {
                break;
            }
            idx += 1;
            if err != ERROR_SUCCESS {
                continue;
            }

            let entry_name = String::from_utf16_lossy(&name_buf[..len as usize]);
            if entry_name.eq_ignore_ascii_case("NonPackaged") {
                continue;
            }

            let child_path = format!(r"{subkey}\{entry_name}");
            if is_capability_in_use(&child_path) {
                return Some(clean_capability_app_name(&entry_name));
            }
        }
        None
    }

    fn is_capability_in_use(subkey: &str) -> bool {
        let wide = to_wide(subkey);
        let mut hkey = HKEY::default();
        // SAFETY: Read-only HKCU registry lookup for `LastUsedTimeStart` & `LastUsedTimeStop`.
        if unsafe {
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(wide.as_ptr()),
                Some(0),
                KEY_READ,
                &mut hkey,
            )
        }
        .is_err()
        {
            return false;
        }
        let _guard = RegGuard(hkey);

        let start = query_qword(hkey, "LastUsedTimeStart").unwrap_or(0);
        let stop = query_qword(hkey, "LastUsedTimeStop").unwrap_or(1);
        start > 0 && stop == 0
    }

    fn query_qword(hkey: HKEY, name: &str) -> Option<u64> {
        let wide = to_wide(name);
        let mut val = 0u64;
        let mut size = size_of::<u64>() as u32;
        let mut reg_type = REG_VALUE_TYPE(0);
        // SAFETY: Querying 8-byte REG_QWORD into stack-allocated `val`.
        let err = unsafe {
            RegQueryValueExW(
                hkey,
                PCWSTR(wide.as_ptr()),
                None,
                Some(&mut reg_type),
                Some((&raw mut val).cast::<u8>()),
                Some(&mut size),
            )
        };
        if err == ERROR_SUCCESS {
            Some(val)
        } else {
            None
        }
    }

    fn clean_capability_app_name(raw: &str) -> String {
        // NonPackaged uses `#` in place of `\`, e.g. `C:#Program Files#...#chrome.exe`
        let last = raw.rsplit(['#', '\\', '/']).next().unwrap_or(raw);
        let stem = last
            .strip_suffix(".exe")
            .or_else(|| last.strip_suffix(".EXE"))
            .unwrap_or(last);
        let base = stem.split('_').next().unwrap_or(stem);
        if base.is_empty() {
            "App".into()
        } else {
            base.to_owned()
        }
    }

    pub fn detect_active_vpn() -> Option<String> {
        let mut buf = vec![0u8; 16 * 1024];
        detect_active_vpn_with_buf(&mut buf)
    }

    fn detect_active_vpn_with_buf(buf: &mut Vec<u8>) -> Option<String> {
        let flags = GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER;
        if buf.len() < 16 * 1024 {
            buf.resize(16 * 1024, 0);
        }
        let mut buf_len = buf.len() as u32;

        // SAFETY: `GetAdaptersAddresses` writes linked `IP_ADAPTER_ADDRESSES_LH` records into `buf`.
        let mut status = unsafe {
            GetAdaptersAddresses(
                AF_UNSPEC.0 as u32,
                flags,
                None,
                Some(buf.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>()),
                &mut buf_len,
            )
        };
        if status == ERROR_BUFFER_OVERFLOW.0 {
            buf.resize(buf_len as usize, 0);
            // SAFETY: Retrying with exact OS-requested byte length.
            status = unsafe {
                GetAdaptersAddresses(
                    AF_UNSPEC.0 as u32,
                    flags,
                    None,
                    Some(buf.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>()),
                    &mut buf_len,
                )
            };
        }
        if status != ERROR_SUCCESS.0 {
            return None;
        }

        let mut ptr = buf.as_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
        while !ptr.is_null() {
            // SAFETY: Each node in the OS-allocated linked list lies within `buf`.
            let adapter = unsafe { &*ptr };
            if adapter.OperStatus == IfOperStatusUp {
                // SAFETY: `Description` is a valid OS-populated null-terminated PWSTR inside `buf`.
                let desc = unsafe { adapter.Description.to_string() }.unwrap_or_default();
                // SAFETY: `FriendlyName` is a valid OS-populated null-terminated PWSTR inside `buf`.
                let friendly = unsafe { adapter.FriendlyName.to_string() }.unwrap_or_default();
                let lower = format!("{desc} {friendly}").to_ascii_lowercase();
                let is_vpn = adapter.IfType == IF_TYPE_PPP
                    || lower.contains("wireguard")
                    || lower.contains("wintun")
                    || lower.contains("tailscale")
                    || lower.contains("openvpn")
                    || lower.contains("cloudflare")
                    || lower.contains("nordlynx")
                    || lower.contains("mullvad")
                    || lower.contains("proton")
                    || lower.contains("vpn")
                    || (adapter.IfType == IF_TYPE_TUNNEL
                        && !lower.contains("teredo")
                        && !lower.contains("isatap"));

                if is_vpn {
                    return Some(if friendly.is_empty() {
                        "VPN".into()
                    } else {
                        friendly
                    });
                }
            }
            ptr = adapter.Next;
        }
        None
    }

    fn to_wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn webhook_parser_allows_local_cli_and_blocks_browser_origin_and_bad_routes() {
        let valid = "POST /agent HTTP/1.1\r\nHost: 127.0.0.1:47821\r\nContent-Type: application/json\r\n\r\n{\"agentName\":\"Claude Code\",\"summary\":\"Running tests\"}";
        let ev = parse_webhook_request(valid);
        assert!(ev.is_ok());

        let with_origin = "POST /agent HTTP/1.1\r\nHost: 127.0.0.1:47821\r\nOrigin: https://evil.example\r\n\r\n{\"agentName\":\"Spoof\",\"summary\":\"Fake\"}";
        assert_eq!(
            parse_webhook_request(with_origin),
            Err(WebhookReject::ForbiddenOrigin)
        );

        let dns_rebind = "POST /agent HTTP/1.1\r\nHost: evil.example:47821\r\n\r\n{\"agentName\":\"Spoof\",\"summary\":\"Fake\"}";
        assert_eq!(
            parse_webhook_request(dns_rebind),
            Err(WebhookReject::ForbiddenOrigin)
        );

        let sec_fetch = "POST /agent HTTP/1.1\r\nHost: 127.0.0.1:47821\r\nSec-Fetch-Site: cross-site\r\n\r\n{\"agentName\":\"Spoof\",\"summary\":\"Fake\"}";
        assert_eq!(
            parse_webhook_request(sec_fetch),
            Err(WebhookReject::ForbiddenOrigin)
        );

        assert!(!webhook_request_complete(
            b"POST /agent HTTP/1.1\r\nContent-Length: 10\r\n\r\n{\"a\":1"
        ));
        assert!(webhook_request_complete(
            b"POST /agent HTTP/1.1\r\nContent-Length: 7\r\n\r\n{\"a\":1}"
        ));

        let wrong_method = "GET /agent HTTP/1.1\r\nHost: 127.0.0.1:47821\r\n\r\n{}";
        assert_eq!(
            parse_webhook_request(wrong_method),
            Err(WebhookReject::InvalidRoute)
        );

        let bad_json = "POST /agent HTTP/1.1\r\nHost: 127.0.0.1:47821\r\n\r\nnot-json";
        assert_eq!(
            parse_webhook_request(bad_json),
            Err(WebhookReject::BadPayload)
        );

        assert_eq!(clamp_chars("  hello world  ", 5), "hello");
    }
}
