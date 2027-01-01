//! Phase 7 Command Bar backend:
//! - Fast Start Menu `.lnk` application scanner & allowlist-verified launcher
//! - Global `Alt+Space` Win32 hotkey listener (`RegisterHotKey`) waking the Command Bar anywhere

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use island_core::ToolHotkeys;
use serde::{Deserialize, Serialize};
use tauri::AppHandle;
use tokio_util::sync::CancellationToken;

use crate::audio::{AudioBridge, AudioCommand};

/// Single indexed Start Menu application entry shown in the Command Bar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandAppEntry {
    pub name: String,
    pub path: String,
}

/// Lazily populated Start Menu application index shared across Tauri commands (0 ms cold startup).
#[derive(Debug, Default)]
pub struct CommandIndex {
    entries: Mutex<Option<Vec<CommandAppEntry>>>,
}

impl CommandIndex {
    #[must_use]
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    /// Re-scans Windows Start Menu folders for `.lnk` shortcuts.
    pub fn refresh(&self) {
        let scanned = scan_start_menu_shortcuts();
        if let Ok(mut guard) = self.entries.lock() {
            *guard = Some(scanned);
        }
    }

    /// Frees the cached Start Menu `.lnk` list when idle so unused heap pages return to the OS.
    pub fn evict_cache(&self) {
        if let Ok(mut guard) = self.entries.try_lock() {
            *guard = None;
        }
    }

    fn ensure_loaded(&self) {
        let needs_scan = self.entries.lock().is_ok_and(|g| g.is_none());
        if needs_scan {
            self.refresh();
        }
    }

    /// Returns indexed Start Menu entries filtered by `query` (zero-allocation ASCII case-insensitive match).
    #[must_use]
    pub fn search(&self, query: &str, limit: usize) -> Vec<CommandAppEntry> {
        self.ensure_loaded();
        let q = query.trim().to_ascii_lowercase();
        let Ok(guard) = self.entries.lock() else {
            return Vec::new();
        };
        let Some(items) = guard.as_ref() else {
            return Vec::new();
        };
        if q.is_empty() {
            return items.iter().take(limit).cloned().collect();
        }
        let q_bytes = q.as_bytes();
        let mut prefix_hits = Vec::with_capacity(limit);
        let mut substr_hits = Vec::with_capacity(limit);
        for entry in items {
            if starts_with_ascii_lower(entry.name.as_bytes(), q_bytes) {
                prefix_hits.push(entry.clone());
                if prefix_hits.len() >= limit {
                    return prefix_hits;
                }
            } else if substr_hits.len() < limit
                && contains_ascii_lower(entry.name.as_bytes(), q_bytes)
            {
                substr_hits.push(entry.clone());
            }
        }
        let remaining = limit.saturating_sub(prefix_hits.len());
        prefix_hits.extend(substr_hits.into_iter().take(remaining));
        prefix_hits
    }

    /// Launches a Start Menu shortcut ONLY if `path` exists in the verified scanned index.
    pub fn launch_verified(&self, path: &str) -> Result<(), String> {
        self.ensure_loaded();
        let allowed = self.entries.lock().ok().is_some_and(|guard| {
            guard
                .as_ref()
                .is_some_and(|items| items.iter().any(|e| e.path == path))
        });
        if !allowed {
            return Err("requested app is not in the verified Start Menu index".into());
        }
        crate::dock::launch_app(path)
    }
}

fn scan_start_menu_shortcuts() -> Vec<CommandAppEntry> {
    let mut roots: Vec<PathBuf> = Vec::new();
    if let Some(pd) = std::env::var_os("ProgramData") {
        roots.push(PathBuf::from(pd).join(r"Microsoft\Windows\Start Menu\Programs"));
    }
    if let Some(ad) = std::env::var_os("APPDATA") {
        roots.push(PathBuf::from(ad).join(r"Microsoft\Windows\Start Menu\Programs"));
    }

    let mut seen_names: HashSet<String> = HashSet::new();
    let mut out: Vec<CommandAppEntry> = Vec::new();

    for root in roots {
        if root.exists() {
            collect_lnk_recursive(&root, 0, &mut seen_names, &mut out);
        }
    }

    out.sort_by(|a, b| {
        a.name
            .to_ascii_lowercase()
            .cmp(&b.name.to_ascii_lowercase())
    });
    out
}

fn collect_lnk_recursive(
    dir: &Path,
    depth: u8,
    seen: &mut HashSet<String>,
    out: &mut Vec<CommandAppEntry>,
) {
    if depth > 4 || out.len() >= 400 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_lnk_recursive(&path, depth + 1, seen, out);
            continue;
        }
        let is_lnk = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("lnk"));
        if !is_lnk {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let lower = stem.to_ascii_lowercase();
        if lower.contains("uninstall") || lower.contains("readme") || lower.contains("help") {
            continue;
        }
        if seen.insert(lower) {
            out.push(CommandAppEntry {
                name: stem.to_owned(),
                path: path.to_string_lossy().into_owned(),
            });
        }
    }
}

/// Zero-allocation check whether `haystack` starts with pre-lowercased ASCII `needle_lower`.
fn starts_with_ascii_lower(haystack: &[u8], needle_lower: &[u8]) -> bool {
    haystack.len() >= needle_lower.len()
        && haystack[..needle_lower.len()]
            .iter()
            .zip(needle_lower)
            .all(|(&h, &n)| h.to_ascii_lowercase() == n)
}

/// Zero-allocation check whether `haystack` contains pre-lowercased ASCII `needle_lower`.
fn contains_ascii_lower(haystack: &[u8], needle_lower: &[u8]) -> bool {
    if needle_lower.is_empty() {
        return true;
    }
    haystack.windows(needle_lower.len()).any(|win| {
        win.iter()
            .zip(needle_lower)
            .all(|(&h, &n)| h.to_ascii_lowercase() == n)
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct HotkeyDesiredConfig {
    command_shortcut: String,
    quick_tool_hotkeys: bool,
    tool_hotkeys: ToolHotkeys,
}

/// Controller for live-rebinding global Command Bar & Quick Tool hotkeys without restarting.
#[derive(Debug, Clone)]
pub struct HotkeyController {
    desired: Arc<Mutex<HotkeyDesiredConfig>>,
    thread_id: Arc<AtomicU32>,
}

impl HotkeyController {
    /// Applies updated global hotkey settings (`command_shortcut`, `quick_tool_hotkeys`, and `tool_hotkeys`).
    pub fn configure(&self, shortcut: &str, quick_tool_hotkeys: bool, tool_hotkeys: &ToolHotkeys) {
        let next = HotkeyDesiredConfig {
            command_shortcut: shortcut.to_owned(),
            quick_tool_hotkeys,
            tool_hotkeys: tool_hotkeys.clone(),
        };
        if let Ok(mut g) = self.desired.lock() {
            if *g == next {
                return;
            }
            *g = next;
        }
        #[cfg(windows)]
        win32::notify_hotkey_reload(self.thread_id.load(Ordering::Acquire));
    }
}

/// Spawns a zero-idle-CPU Win32 global hotkey listener supporting live rebinding for the
/// Command Bar (`Alt+Space` etc.) and customizable per-tool hotkeys.
pub fn spawn_command_hotkey_listener(
    app: AppHandle,
    audio: AudioBridge,
    initial_shortcut: String,
    initial_quick_tools: bool,
    initial_tool_hotkeys: ToolHotkeys,
    cancel: CancellationToken,
) -> HotkeyController {
    let desired = Arc::new(Mutex::new(HotkeyDesiredConfig {
        command_shortcut: initial_shortcut,
        quick_tool_hotkeys: initial_quick_tools,
        tool_hotkeys: initial_tool_hotkeys,
    }));
    let thread_id = Arc::new(AtomicU32::new(0));

    #[cfg(windows)]
    win32::spawn_hotkey_thread(
        app,
        audio,
        Arc::clone(&desired),
        Arc::clone(&thread_id),
        cancel,
    );

    #[cfg(not(windows))]
    {
        let _ = (app, audio, cancel);
    }

    HotkeyController { desired, thread_id }
}

/// Safely opens an external `http://` or `https://` URL in the user's default browser.
pub fn open_http_url(url: &str) -> Result<(), String> {
    let trimmed = url.trim();
    let lower = trimmed.to_ascii_lowercase();
    if !(lower.starts_with("https://") || lower.starts_with("http://"))
        || trimmed.chars().any(char::is_control)
    {
        return Err("Only http:// and https:// URLs can be opened".into());
    }
    #[cfg(windows)]
    {
        win32::shell_open_url(trimmed)
    }
    #[cfg(not(windows))]
    {
        let _ = trimmed;
        Ok(())
    }
}

#[cfg(windows)]
mod win32 {
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::{Arc, Mutex};

    use island_core::{HotkeyChord, ToolHotkeys, parse_hotkey_chord};
    use tauri::{AppHandle, Emitter};
    use tokio_util::sync::CancellationToken;
    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows::Win32::System::Threading::GetCurrentThreadId;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, RegisterHotKey,
        UnregisterHotKey,
    };
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::{
        GetMessageW, MSG, PostThreadMessageW, SW_SHOWNORMAL, WM_APP, WM_HOTKEY, WM_QUIT,
    };
    use windows::core::PCWSTR;

    use super::{AudioBridge, AudioCommand, HotkeyDesiredConfig};

    const HOTKEY_ID_COMMAND_BAR: i32 = 1;
    const HOTKEY_ID_AREA: i32 = 2;
    const HOTKEY_ID_OCR: i32 = 3;
    const HOTKEY_ID_MIC_MUTE: i32 = 4;
    const HOTKEY_ID_CLIPBOARD: i32 = 5;
    const HOTKEY_ID_SWITCH_AUDIO: i32 = 6;
    const WM_RELOAD_HOTKEY: u32 = WM_APP + 1;

    struct HotkeyGuard {
        registered_ids: Vec<i32>,
    }

    impl HotkeyGuard {
        const fn new() -> Self {
            Self {
                registered_ids: Vec::new(),
            }
        }

        fn clear_all(&mut self) {
            for id in self.registered_ids.drain(..) {
                // SAFETY: Unregistering previously active thread-bound hotkey ID.
                unsafe {
                    let _ = UnregisterHotKey(None, id);
                }
            }
        }

        fn register(&mut self, id: i32, mods: HOT_KEY_MODIFIERS, vk: u32, label: &str) {
            // SAFETY: Registering thread-bound global hotkey tracked in `self.registered_ids`.
            if unsafe { RegisterHotKey(None, id, mods, vk) }.is_ok() {
                self.registered_ids.push(id);
            } else {
                tracing::info!(
                    hotkey = label,
                    "global hotkey already claimed by another app; skipping"
                );
            }
        }
    }

    impl Drop for HotkeyGuard {
        fn drop(&mut self) {
            self.clear_all();
        }
    }

    fn chord_to_win32(chord: HotkeyChord) -> (HOT_KEY_MODIFIERS, u32) {
        let mut mods = MOD_NOREPEAT;
        if chord.alt {
            mods |= MOD_ALT;
        }
        if chord.ctrl {
            mods |= MOD_CONTROL;
        }
        if chord.shift {
            mods |= MOD_SHIFT;
        }
        (mods, chord.vk)
    }

    fn apply_registration(guard: &mut HotkeyGuard, cfg: &HotkeyDesiredConfig) {
        guard.clear_all();
        let mut claimed: Vec<HotkeyChord> = Vec::with_capacity(6);
        let mut register_unique = |id: i32, spec: &str| {
            if let Some(chord) = parse_hotkey_chord(spec)
                && !claimed.contains(&chord)
            {
                let (mods, vk) = chord_to_win32(chord);
                guard.register(id, mods, vk, spec);
                claimed.push(chord);
            }
        };

        register_unique(HOTKEY_ID_COMMAND_BAR, &cfg.command_shortcut);
        if cfg.quick_tool_hotkeys {
            register_unique(HOTKEY_ID_AREA, &cfg.tool_hotkeys.area);
            register_unique(HOTKEY_ID_OCR, &cfg.tool_hotkeys.ocr);
            register_unique(HOTKEY_ID_MIC_MUTE, &cfg.tool_hotkeys.mic_mute);
            register_unique(HOTKEY_ID_CLIPBOARD, &cfg.tool_hotkeys.clipboard);
            register_unique(HOTKEY_ID_SWITCH_AUDIO, &cfg.tool_hotkeys.switch_audio);
        }
    }

    pub fn notify_hotkey_reload(tid: u32) {
        if tid != 0 {
            // SAFETY: Posts custom `WM_RELOAD_HOTKEY` message to the hotkey Win32 thread.
            unsafe {
                let _ = PostThreadMessageW(tid, WM_RELOAD_HOTKEY, WPARAM(0), LPARAM(0));
            }
        }
    }

    pub fn spawn_hotkey_thread(
        app: AppHandle,
        audio: AudioBridge,
        desired: Arc<Mutex<HotkeyDesiredConfig>>,
        thread_id: Arc<AtomicU32>,
        cancel: CancellationToken,
    ) {
        let _ = std::thread::Builder::new()
            .name("island-command-hotkey".into())
            .spawn(move || {
                // SAFETY: Obtaining current Win32 thread ID.
                let tid = unsafe { GetCurrentThreadId() };
                thread_id.store(tid, Ordering::Release);

                let mut guard = HotkeyGuard::new();
                let initial = desired
                    .lock()
                    .map(|g| g.clone())
                    .unwrap_or(HotkeyDesiredConfig {
                        command_shortcut: "alt+space".into(),
                        quick_tool_hotkeys: true,
                        tool_hotkeys: ToolHotkeys::default(),
                    });
                apply_registration(&mut guard, &initial);

                // Post `WM_QUIT` when the app shuts down so `GetMessageW` unblocks immediately.
                let cancel_watcher = cancel.clone();
                tauri::async_runtime::spawn(async move {
                    cancel_watcher.cancelled().await;
                    // SAFETY: Posts `WM_QUIT` cleanly to the owning hotkey message thread.
                    unsafe {
                        let _ = PostThreadMessageW(tid, WM_QUIT, WPARAM(0), LPARAM(0));
                    }
                });

                let mut msg = MSG::default();
                // SAFETY: Standard Win32 blocking message loop (0% idle CPU).
                while unsafe { GetMessageW(&mut msg, None, 0, 0) }.as_bool() {
                    if msg.message == WM_HOTKEY {
                        match msg.wParam.0 as i32 {
                            HOTKEY_ID_COMMAND_BAR => {
                                crate::window::wake_webview(&app);
                                let _ = app.emit("island://open-command-bar", ());
                            }
                            HOTKEY_ID_AREA => {
                                crate::window::wake_webview(&app);
                                let _ = app.emit("island://quick-hotkey", "area");
                            }
                            HOTKEY_ID_OCR => {
                                crate::window::wake_webview(&app);
                                let _ = app.emit("island://quick-hotkey", "ocr");
                            }
                            HOTKEY_ID_MIC_MUTE => {
                                audio.send(AudioCommand::ToggleMicMuteWithHud);
                            }
                            HOTKEY_ID_CLIPBOARD => {
                                crate::window::wake_webview(&app);
                                let _ = app.emit("island://quick-hotkey", "clipboard");
                            }
                            HOTKEY_ID_SWITCH_AUDIO => {
                                audio.send(AudioCommand::CycleDefaultDeviceWithHud);
                            }
                            _ => {}
                        }
                    } else if msg.message == WM_RELOAD_HOTKEY {
                        let next =
                            desired
                                .lock()
                                .map(|g| g.clone())
                                .unwrap_or(HotkeyDesiredConfig {
                                    command_shortcut: "off".into(),
                                    quick_tool_hotkeys: false,
                                    tool_hotkeys: ToolHotkeys::default(),
                                });
                        apply_registration(&mut guard, &next);
                    }
                }
            });
    }

    pub fn shell_open_url(url: &str) -> Result<(), String> {
        let op: Vec<u16> = "open".encode_utf16().chain(std::iter::once(0)).collect();
        let target: Vec<u16> = url.encode_utf16().chain(std::iter::once(0)).collect();
        // SAFETY: `url` is strictly scheme-validated (`http://` or `https://`) and null-terminated.
        let code = unsafe {
            ShellExecuteW(
                Some(HWND::default()),
                PCWSTR(op.as_ptr()),
                PCWSTR(target.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            )
        };
        if (code.0 as isize) > 32 {
            Ok(())
        } else {
            Err("failed to open URL in default browser".into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_alloc_ascii_case_insensitive_search_helpers_match_accurately() {
        assert!(starts_with_ascii_lower(b"Visual Studio Code", b"visual"));
        assert!(!starts_with_ascii_lower(b"Code", b"visual"));
        assert!(contains_ascii_lower(b"Visual Studio Code", b"studio"));
        assert!(contains_ascii_lower(b"PowerShell", b"shell"));
        assert!(!contains_ascii_lower(b"Notepad", b"calc"));
    }
}
