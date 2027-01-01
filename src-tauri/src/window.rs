//! Win32/DWM borderless top-center overlay controller, 3-state non-focus-stealing machine,
//! global cursor hit-testing, multi-monitor positioning, and fullscreen auto-hide.

use std::sync::atomic::AtomicIsize;
use std::sync::{Arc, Mutex};

use island_core::{HitRect, IslandAnchor, MonitorDescriptor, TabBarProtection};
use tauri::{AppHandle, WebviewWindow};
use tokio_util::sync::CancellationToken;

use crate::scheduler::SchedulerHandle;
use crate::state::RuntimeFlags;

/// Logical width of the fixed transparent overlay canvas (logical pixels).
pub const CANVAS_WIDTH: f32 = 840.0;
/// Logical height of the fixed transparent overlay canvas (logical pixels).
pub const CANVAS_HEIGHT: f32 = 460.0;
/// Logical height of the collapsed compact pill (used to size `ReserveTopSpace` AppBar height).
pub const COMPACT_PILL_HEIGHT: f32 = 38.0;

/// Win32 interaction & focus states for the Dynamic Island overlay window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FocusMode {
    /// Cursor is outside the active pill/panel bounds; clicks pass straight through.
    Passthrough,
    /// Cursor is over the pill/panel; clicks work without stealing keyboard focus.
    NonActivatingInteractive,
    /// User explicitly clicked a text input or command bar; island holds keyboard focus until dismissed.
    ExplicitTyping,
}

/// Shared runtime state synchronized between Tauri commands and the Win32 overlay loop.
#[derive(Debug)]
pub struct OverlayState {
    pub hit_rect: HitRect,
    pub typing_focus: bool,
    pub auto_hide_fullscreen: bool,
    pub tab_bar_protection: TabBarProtection,
    pub anchor: IslandAnchor,
    pub scale: f32,
    pub preferred_monitor: Option<String>,
    pub follow_active_monitor: bool,
    pub auto_keep_awake_apps: bool,
    pub active_monitor_bounds: Option<(i32, i32, u32, u32)>,
    pub position_dirty: bool,
    pub capture_suspended: bool,
}

impl Default for OverlayState {
    fn default() -> Self {
        Self {
            hit_rect: HitRect {
                x: (CANVAS_WIDTH - 230.0) * 0.5,
                y: 0.0,
                width: 230.0,
                height: COMPACT_PILL_HEIGHT,
            },
            typing_focus: false,
            auto_hide_fullscreen: true,
            tab_bar_protection: TabBarProtection::SmartDodge,
            anchor: IslandAnchor::Center,
            scale: 1.0,
            preferred_monitor: None,
            follow_active_monitor: false,
            auto_keep_awake_apps: false,
            active_monitor_bounds: None,
            position_dirty: true,
            capture_suspended: false,
        }
    }
}

pub type SharedOverlayState = Arc<Mutex<OverlayState>>;

/// Returns physical `(left, top, width, height)` of the target monitor for screen capture.
#[must_use]
pub fn active_monitor_rect(preferred_monitor: Option<&str>) -> (i32, i32, u32, u32) {
    #[cfg(windows)]
    {
        win32::active_monitor_bounds(preferred_monitor)
    }
    #[cfg(not(windows))]
    {
        let _ = preferred_monitor;
        (0, 0, 1920, 1080)
    }
}

/// Enumerates connected displays for the Settings monitor selector.
#[must_use]
pub fn list_monitors() -> Vec<MonitorDescriptor> {
    #[cfg(windows)]
    {
        win32::enumerate_monitors()
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

/// Gently trims unused freed pages from the Rust process working set back to Windows.
pub fn trim_process_working_set() {
    #[cfg(windows)]
    win32::trim_working_set();
}

/// Hints Chromium/WebView2 (`ICoreWebView2_19::SetMemoryUsageTargetLevel`) to switch between
/// `Low` (aggressive V8/Skia cache release while tucked/stealth/idle/hidden/locked) and `Normal`.
pub fn set_webview_memory_low(app: &AppHandle, low: bool) {
    #[cfg(windows)]
    win32::set_webview_memory_target_low(app, low);
    #[cfg(not(windows))]
    {
        let _ = (app, low);
    }
}

/// Immediately resumes WebView2 and restores `Normal` memory target when woken via tray or hotkey.
pub fn wake_webview(app: &AppHandle) {
    #[cfg(windows)]
    {
        win32::set_webview_suspended(app, false);
        win32::set_webview_memory_target_low(app, false);
    }
    #[cfg(not(windows))]
    {
        let _ = app;
    }
}

/// Synchronously unregisters any active Windows `SHAppBarMessage` top-edge work-area reservation.
/// Safe and idempotent to invoke from shutdown handlers, tray exit, updater handover, and `Drop`.
pub fn cleanup_appbar() {
    #[cfg(windows)]
    win32::cleanup_appbar_sync();
}

/// Applies initial Win32/DWM borderless hardening and spawns the background cursor/focus monitor.
pub fn init_overlay(
    app: AppHandle,
    window: &WebviewWindow,
    shared: SharedOverlayState,
    last_external_hwnd: Arc<AtomicIsize>,
    flags: Arc<RuntimeFlags>,
    scheduler: SchedulerHandle,
    cancel: CancellationToken,
) {
    #[cfg(windows)]
    {
        win32::capture_webview_browser_pid(window);
        match window.hwnd() {
            Ok(raw_hwnd) => {
                let hwnd_raw = raw_hwnd.0 as isize;
                // Harden borderless Win32/DWM attributes synchronously on the UI thread before
                // the worker loop starts so `WS_CAPTION` / frame edges never linger on screen.
                win32::harden_window_initial(hwnd_raw, &shared);
                win32::spawn_overlay_worker(
                    app,
                    hwnd_raw,
                    shared,
                    last_external_hwnd,
                    flags,
                    scheduler,
                    cancel,
                );
            }
            Err(err) => {
                tracing::error!(error = %err, "failed to acquire native HWND for island window");
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (
            app,
            window,
            shared,
            last_external_hwnd,
            flags,
            scheduler,
            cancel,
        );
    }
}

#[cfg(windows)]
mod win32 {
    use std::ffi::c_void;
    use std::mem::{size_of, size_of_val};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicI64, AtomicIsize, AtomicU32, Ordering};
    use std::time::{Duration, Instant};

    use island_core::{
        HitRect, IslandAnchor, MonitorDescriptor, TabBarProtection, is_keep_awake_app_exe,
    };
    use tauri::{AppHandle, Emitter, Manager, WebviewWindow};
    use tokio_util::sync::CancellationToken;
    use windows::Win32::Foundation::{
        CloseHandle, HANDLE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM,
    };
    use windows::Win32::Globalization::LCIDToLocaleName;
    use windows::Win32::Graphics::Dwm::{
        DWMNCRP_DISABLED, DWMWA_BORDER_COLOR, DWMWA_CLOAKED, DWMWA_COLOR_NONE,
        DWMWA_EXTENDED_FRAME_BOUNDS, DWMWA_NCRENDERING_POLICY, DWMWA_WINDOW_CORNER_PREFERENCE,
        DWMWCP_DONOTROUND, DwmGetWindowAttribute, DwmSetWindowAttribute,
    };
    use windows::Win32::Graphics::Gdi::{
        EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITOR_DEFAULTTONEAREST,
        MONITOR_DEFAULTTONULL, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MONITORINFOEXW,
        MonitorFromPoint, MonitorFromWindow,
    };
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };
    use windows::Win32::System::Threading::{
        GetCurrentProcess, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
        PROCESS_SET_QUOTA, QueryFullProcessImageNameW, SetProcessWorkingSetSize,
    };
    use windows::Win32::UI::HiDpi::GetDpiForWindow;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, GetKeyState, GetKeyboardLayout, VK_CAPITAL, VK_LBUTTON, VK_MENU,
    };
    use windows::Win32::UI::Shell::{
        ABE_TOP, ABM_NEW, ABM_QUERYPOS, ABM_REMOVE, ABM_SETPOS, APPBARDATA, QUNS_BUSY,
        QUNS_NOT_PRESENT, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN, SHAppBarMessage,
        SHQueryUserNotificationState,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GW_HWNDPREV, GWL_EXSTYLE,
        GWL_STYLE, GetClassNameW, GetCursorPos, GetDesktopWindow, GetForegroundWindow,
        GetShellWindow, GetWindow, GetWindowLongPtrW, GetWindowRect, GetWindowThreadProcessId,
        HWND_TOPMOST, IsIconic, IsWindow, IsWindowVisible, IsZoomed, MSG, PM_REMOVE, PeekMessageW,
        RegisterClassW, SW_HIDE, SW_SHOWNOACTIVATE, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE,
        SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, SetForegroundWindow, SetWindowLongPtrW,
        SetWindowPos, ShowWindow, WINDOW_EX_STYLE, WINDOW_STYLE, WNDCLASSW, WS_BORDER, WS_CAPTION,
        WS_DLGFRAME, WS_EX_APPWINDOW, WS_EX_CLIENTEDGE, WS_EX_DLGMODALFRAME, WS_EX_LAYERED,
        WS_EX_NOACTIVATE, WS_EX_STATICEDGE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT,
        WS_EX_WINDOWEDGE, WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_POPUP, WS_SYSMENU, WS_THICKFRAME,
    };
    use windows::core::{BOOL, PCWSTR, PWSTR};

    use crate::scheduler::SchedulerHandle;
    use crate::state::RuntimeFlags;

    use super::{
        Bounds, CANVAS_HEIGHT, CANVAS_WIDTH, COMPACT_PILL_HEIGHT, CursorInput, FocusMode,
        SharedOverlayState, ShellNotifyState, compute_anchored_pill_band,
        compute_anchored_window_x, evaluate_cursor_interaction, is_desktop_shell_class,
        is_explorer_or_desktop_window, is_genuine_fullscreen_window, is_ignored_fullscreen_class,
        is_known_browser_exe, window_overlaps_top_pill_band,
    };

    const MONITORINFOF_PRIMARY_FLAG: u32 = 1;
    /// Consecutive positive fullscreen polls required before hiding (prevents transient flicker).
    const FULLSCREEN_CONFIRM_THRESHOLD: u8 = 2;
    const FULLSCREEN_POLL_INTERVAL: Duration = Duration::from_millis(600);
    const FG_OVERLAP_POLL_INTERVAL: Duration = Duration::from_millis(250);
    const FOLLOW_MONITOR_HYSTERESIS: Duration = Duration::from_millis(450);
    const APPBAR_CALLBACK_MSG: u32 = 0x8000 + 42;

    static ACTIVE_APPBAR_HWND: AtomicIsize = AtomicIsize::new(0);
    static WEBVIEW_LOW_MEMORY: AtomicBool = AtomicBool::new(false);
    static WEBVIEW_SUSPENDED: AtomicBool = AtomicBool::new(false);
    static WEBVIEW_BROWSER_PID: AtomicU32 = AtomicU32::new(0);
    static LAST_WORKING_SET_TRIM_MS: AtomicI64 = AtomicI64::new(0);

    /// Records the owning WebView2 browser PID once at startup so idle working-set trims can also
    /// release unused pages from our own `msedgewebview2.exe` browser + renderer/GPU child tree.
    pub fn capture_webview_browser_pid(win: &WebviewWindow) {
        let _ = win.with_webview(|wv| {
            // SAFETY: Executing on the owning WebView2 UI thread; `BrowserProcessId` writes a `u32`.
            unsafe {
                if let Ok(core_wv) = wv.controller().CoreWebView2() {
                    let mut pid = 0u32;
                    if core_wv.BrowserProcessId(&raw mut pid).is_ok() && pid != 0 {
                        WEBVIEW_BROWSER_PID.store(pid, Ordering::Release);
                    }
                }
            }
        });
    }

    /// Switches Chromium/WebView2 memory target between `LOW` (when hidden/tucked/idle/locked) and `NORMAL`.
    pub fn set_webview_memory_target_low(app: &AppHandle, low: bool) {
        if WEBVIEW_LOW_MEMORY.swap(low, Ordering::AcqRel) == low {
            return;
        }
        let Some(win) = app.get_webview_window("island") else {
            return;
        };
        let _ = win.with_webview(move |wv| {
            use webview2_com::Microsoft::Web::WebView2::Win32::{
                COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW,
                COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL, ICoreWebView2_19,
            };
            use windows_core_wv2::Interface as _;
            // SAFETY: Executing on the owning WebView2 UI thread; `cast::<ICoreWebView2_19>()`
            // gracefully returns `Err` on older runtimes without `ICoreWebView2_19`.
            unsafe {
                if let Ok(core_wv) = wv.controller().CoreWebView2() {
                    if WEBVIEW_BROWSER_PID.load(Ordering::Acquire) == 0 {
                        let mut pid = 0u32;
                        if core_wv.BrowserProcessId(&raw mut pid).is_ok() && pid != 0 {
                            WEBVIEW_BROWSER_PID.store(pid, Ordering::Release);
                        }
                    }
                    if let Ok(wv19) = core_wv.cast::<ICoreWebView2_19>() {
                        let target = if low {
                            COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
                        } else {
                            COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
                        };
                        let _ = wv19.SetMemoryUsageTargetLevel(target);
                    }
                }
            }
        });
    }

    /// Suspends (`ICoreWebView2_3::TrySuspend`) or resumes WebView2 when the island window is
    /// completely hidden behind a fullscreen app or Windows Lock Screen (`Win+L`), releasing V8
    /// and GPU compositor working set to near-zero while resuming instantaneously on wake.
    pub fn set_webview_suspended(app: &AppHandle, suspended: bool) {
        if WEBVIEW_SUSPENDED.swap(suspended, Ordering::AcqRel) == suspended {
            return;
        }
        let Some(win) = app.get_webview_window("island") else {
            return;
        };
        let _ = win.with_webview(move |wv| {
            use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_3;
            use webview2_com::TrySuspendCompletedHandler;
            use windows_core_wv2::Interface as _;
            // SAFETY: Executing on the owning WebView2 UI thread. `TrySuspend` requires
            // `SetIsVisible(false)` first; `Resume` + `SetIsVisible(true)` restores painting cleanly.
            unsafe {
                let controller = wv.controller();
                if let Ok(core_wv) = controller.CoreWebView2()
                    && let Ok(wv3) = core_wv.cast::<ICoreWebView2_3>()
                {
                    if suspended {
                        let _ = controller.SetIsVisible(false);
                        let handler =
                            TrySuspendCompletedHandler::create(Box::new(|_res, _ok| Ok(())));
                        let _ = wv3.TrySuspend(&handler);
                    } else {
                        let _ = wv3.Resume();
                        let _ = controller.SetIsVisible(true);
                    }
                }
            }
        });
    }

    fn is_caps_lock_on() -> bool {
        // SAFETY: `GetKeyState(VK_CAPITAL)` is a side-effect-free Win32 toggle-state query.
        unsafe { (GetKeyState(i32::from(VK_CAPITAL.0)) & 1) != 0 }
    }

    /// Queries the active keyboard layout handle (`HKL` as `usize`) of `hwnd`'s owning thread
    /// with zero heap allocations.
    fn window_keyboard_layout_raw(hwnd: HWND) -> usize {
        if hwnd.0.is_null() {
            return 0;
        }
        // SAFETY: Read-only thread-ID and keyboard-layout queries for a live window handle.
        unsafe {
            let tid = GetWindowThreadProcessId(hwnd, None);
            if tid == 0 {
                return 0;
            }
            GetKeyboardLayout(tid).0 as usize
        }
    }

    /// Converts the low-word `LANGID` of a Windows `HKL` into an uppercase BCP-47 tag (e.g. `EN-US`).
    fn format_keyboard_layout_tag(hkl_raw: usize) -> String {
        let lang_id = (hkl_raw & 0xFFFF) as u32;
        if lang_id == 0 {
            return "KEY".to_owned();
        }
        let mut buf = [0u16; 32];
        // SAFETY: `buf` is a valid mutable UTF-16 stack buffer; `LCIDToLocaleName` writes at most `buf.len()`.
        let written = unsafe { LCIDToLocaleName(lang_id, Some(&mut buf), 0) };
        if written > 1 {
            let end = (written as usize - 1).min(buf.len());
            let tag = String::from_utf16_lossy(&buf[..end]).to_ascii_uppercase();
            if !tag.is_empty() {
                return tag;
            }
        }
        format!("0x{lang_id:04X}")
    }

    struct ProcessHandleGuard(HANDLE);

    impl Drop for ProcessHandleGuard {
        fn drop(&mut self) {
            if !self.0.is_invalid() && !self.0.0.is_null() {
                // SAFETY: `self.0` is an owned process handle returned by `OpenProcess`.
                unsafe {
                    let _ = CloseHandle(self.0);
                }
            }
        }
    }

    /// Synchronously unregisters any active AppBar work-area reservation on shutdown.
    pub fn cleanup_appbar_sync() {
        let raw = ACTIVE_APPBAR_HWND.swap(0, Ordering::AcqRel);
        if raw == 0 {
            return;
        }
        let hwnd = HWND(raw as *mut c_void);
        let mut abd = APPBARDATA {
            cbSize: size_of::<APPBARDATA>() as u32,
            hWnd: hwnd,
            ..Default::default()
        };
        // SAFETY: `abd` is properly sized and `hwnd` is our owned AppBar window handle.
        unsafe {
            let _ = SHAppBarMessage(ABM_REMOVE, &raw mut abd);
        }
    }

    unsafe extern "system" fn appbar_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        // SAFETY: Standard default Win32 window procedure forwarding for our hidden AppBar window.
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    }

    /// RAII controller for an invisible top-edge Windows AppBar (`SHAppBarMessage`) that reserves
    /// the collapsed pill's vertical height at the top of the target monitor so maximized browsers
    /// and apps automatically position their tab strips cleanly below the Dynamic Island.
    struct TopAppBarGuard {
        hwnd: HWND,
        registered: bool,
        last_rect: Option<RECT>,
        last_height: i32,
    }

    impl TopAppBarGuard {
        const fn new() -> Self {
            Self {
                hwnd: HWND(std::ptr::null_mut()),
                registered: false,
                last_rect: None,
                last_height: 0,
            }
        }

        fn ensure_created(&mut self, monitor_rect: RECT) -> bool {
            if !self.hwnd.0.is_null() {
                return true;
            }
            let class_name: Vec<u16> = "WindowsDynamicIslandAppBar\0".encode_utf16().collect();
            let wc = WNDCLASSW {
                lpfnWndProc: Some(appbar_wnd_proc),
                lpszClassName: PCWSTR(class_name.as_ptr()),
                ..Default::default()
            };
            // SAFETY: `class_name` is null-terminated UTF-16 and `appbar_wnd_proc` is a valid WNDPROC.
            unsafe {
                let _ = RegisterClassW(&wc);
            }
            // SAFETY: Creates a hidden top-level tool window owned by this thread for `SHAppBarMessage`.
            let created = unsafe {
                CreateWindowExW(
                    WINDOW_EX_STYLE(WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0),
                    PCWSTR(class_name.as_ptr()),
                    PCWSTR::null(),
                    WINDOW_STYLE(WS_POPUP.0),
                    monitor_rect.left,
                    monitor_rect.top,
                    0,
                    0,
                    None,
                    None,
                    None,
                    None,
                )
            };
            let Ok(hwnd) = created else {
                tracing::warn!("failed to create hidden AppBar window for ReserveTopSpace");
                return false;
            };
            self.hwnd = hwnd;
            true
        }

        fn sync(&mut self, enabled: bool, monitor_rect: RECT, reserve_phys_h: i32) {
            if !enabled {
                self.release();
                return;
            }
            let height = reserve_phys_h.clamp(24, 72);
            if !self.ensure_created(monitor_rect) {
                return;
            }
            if !self.registered {
                let mut abd = APPBARDATA {
                    cbSize: size_of::<APPBARDATA>() as u32,
                    hWnd: self.hwnd,
                    uCallbackMessage: APPBAR_CALLBACK_MSG,
                    ..Default::default()
                };
                // SAFETY: `abd.cbSize` is initialized and `self.hwnd` is a valid top-level window.
                let ok = unsafe { SHAppBarMessage(ABM_NEW, &raw mut abd) } != 0;
                if !ok {
                    tracing::warn!("SHAppBarMessage(ABM_NEW) returned failure");
                    return;
                }
                self.registered = true;
                ACTIVE_APPBAR_HWND.store(self.hwnd.0 as isize, Ordering::Release);
            }

            if self.last_rect == Some(monitor_rect) && self.last_height == height {
                return;
            }

            let mut abd = APPBARDATA {
                cbSize: size_of::<APPBARDATA>() as u32,
                hWnd: self.hwnd,
                uEdge: ABE_TOP,
                rc: RECT {
                    left: monitor_rect.left,
                    top: monitor_rect.top,
                    right: monitor_rect.right,
                    bottom: monitor_rect.top + height,
                },
                ..Default::default()
            };
            // SAFETY: Standard MSDN `ABM_QUERYPOS` -> clamp bottom -> `ABM_SETPOS` sequence.
            unsafe {
                let _ = SHAppBarMessage(ABM_QUERYPOS, &raw mut abd);
                abd.rc.bottom = abd.rc.top + height;
                let _ = SHAppBarMessage(ABM_SETPOS, &raw mut abd);
                let _ = SetWindowPos(
                    self.hwnd,
                    None,
                    abd.rc.left,
                    abd.rc.top,
                    (abd.rc.right - abd.rc.left).max(1),
                    (abd.rc.bottom - abd.rc.top).max(1),
                    SWP_NOACTIVATE | SWP_NOZORDER,
                );
            }
            self.last_rect = Some(monitor_rect);
            self.last_height = height;
        }

        fn pump_messages(&self) {
            if !self.registered || self.hwnd.0.is_null() {
                return;
            }
            let mut msg = MSG::default();
            // SAFETY: Non-blocking drain keeps the AppBar HWND responsive to Windows Shell broadcasts.
            unsafe {
                while PeekMessageW(&mut msg, Some(self.hwnd), 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&msg);
                }
            }
        }

        fn release(&mut self) {
            if self.registered {
                let raw = self.hwnd.0 as isize;
                let still_active = ACTIVE_APPBAR_HWND
                    .compare_exchange(raw, 0, Ordering::AcqRel, Ordering::Acquire)
                    .is_ok();
                if still_active {
                    let mut abd = APPBARDATA {
                        cbSize: size_of::<APPBARDATA>() as u32,
                        hWnd: self.hwnd,
                        ..Default::default()
                    };
                    // SAFETY: Paired with a successful `ABM_NEW` for `self.hwnd`.
                    unsafe {
                        let _ = SHAppBarMessage(ABM_REMOVE, &raw mut abd);
                    }
                }
                self.registered = false;
                self.last_rect = None;
                self.last_height = 0;
            }
            if !self.hwnd.0.is_null() {
                // SAFETY: `self.hwnd` was created on this thread and is no longer registered.
                unsafe {
                    let _ = DestroyWindow(self.hwnd);
                }
                self.hwnd = HWND(std::ptr::null_mut());
            }
        }
    }

    impl Drop for TopAppBarGuard {
        fn drop(&mut self) {
            self.release();
        }
    }

    struct FgWindowCache {
        hwnd: HWND,
        class_name: String,
        is_browser: bool,
        is_explorer_or_desktop: bool,
        keep_awake_app: Option<&'static str>,
    }

    struct MonitorEntry {
        descriptor: MonitorDescriptor,
        rect: RECT,
    }

    /// Debounced (10s) working-set trim for BOTH our Rust host process and our owned WebView2
    /// browser + child renderer/GPU process tree so idle Task Manager RAM drops sharply without
    /// thrashing Windows Memory Manager on rapid hover/unhover transitions.
    pub fn trim_working_set() {
        let now_ms = chrono::Utc::now().timestamp_millis();
        let prev_ms = LAST_WORKING_SET_TRIM_MS.load(Ordering::Acquire);
        if prev_ms != 0 && now_ms.saturating_sub(prev_ms) < 10_000 {
            return;
        }
        LAST_WORKING_SET_TRIM_MS.store(now_ms, Ordering::Release);

        // SAFETY: Passing `usize::MAX` for min/max is the documented Win32 working-set trim signal
        // on our own current process pseudo-handle.
        unsafe {
            let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
        }

        let browser_pid = WEBVIEW_BROWSER_PID.load(Ordering::Acquire);
        if browser_pid != 0 {
            trim_webview_process_tree(browser_pid);
        }
    }

    fn trim_webview_process_tree(browser_pid: u32) {
        // SAFETY: Read-only snapshot of system process table closed via RAII `ProcessHandleGuard`.
        let Ok(snap) = (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }) else {
            return;
        };
        let _snap_guard = ProcessHandleGuard(snap);

        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        // SAFETY: `entry.dwSize` is initialized to exact `size_of::<PROCESSENTRY32W>()`.
        if unsafe { Process32FirstW(snap, &raw mut entry) }.is_err() {
            return;
        }

        loop {
            let pid = entry.th32ProcessID;
            if pid == browser_pid || entry.th32ParentProcessID == browser_pid {
                // SAFETY: Opening only our own WebView2 browser/child PIDs with minimal quota rights.
                if let Ok(proc_handle) = unsafe {
                    OpenProcess(
                        PROCESS_SET_QUOTA | PROCESS_QUERY_LIMITED_INFORMATION,
                        false,
                        pid,
                    )
                } {
                    let _proc_guard = ProcessHandleGuard(proc_handle);
                    // SAFETY: Requesting Windows to move unused clean pages out of this WebView2 process's working set.
                    unsafe {
                        let _ = SetProcessWorkingSetSize(proc_handle, usize::MAX, usize::MAX);
                    }
                }
            }
            // SAFETY: Advancing valid snapshot iterator with properly sized `PROCESSENTRY32W`.
            if unsafe { Process32NextW(snap, &raw mut entry) }.is_err() {
                break;
            }
        }
    }

    pub fn active_monitor_bounds(preferred_monitor: Option<&str>) -> (i32, i32, u32, u32) {
        let r = resolve_monitor_rect(preferred_monitor);
        (
            r.left,
            r.top,
            (r.right - r.left).max(1) as u32,
            (r.bottom - r.top).max(1) as u32,
        )
    }

    pub fn enumerate_monitors() -> Vec<MonitorDescriptor> {
        collect_monitor_entries()
            .into_iter()
            .map(|entry| entry.descriptor)
            .collect()
    }

    fn collect_monitor_entries() -> Vec<MonitorEntry> {
        let mut entries: Vec<MonitorEntry> = Vec::new();
        let ptr = (&raw mut entries).cast::<c_void>();

        // SAFETY: `monitor_enum_proc` casts `lparam` back to `&mut Vec<MonitorEntry>` only for the
        // synchronous duration of `EnumDisplayMonitors`, so the pointer remains valid and unique.
        unsafe {
            let _ = EnumDisplayMonitors(None, None, Some(monitor_enum_proc), LPARAM(ptr as isize));
        }

        entries
    }

    unsafe extern "system" fn monitor_enum_proc(
        hmonitor: HMONITOR,
        _hdc: HDC,
        _rect: *mut RECT,
        lparam: LPARAM,
    ) -> BOOL {
        let mut info = MONITORINFOEXW {
            monitorInfo: MONITORINFO {
                cbSize: size_of::<MONITORINFOEXW>() as u32,
                ..Default::default()
            },
            ..Default::default()
        };

        // SAFETY: `info` is properly initialized with `cbSize = size_of::<MONITORINFOEXW>()` and
        // `hmonitor` is supplied directly by Windows during `EnumDisplayMonitors`.
        let ok =
            unsafe { GetMonitorInfoW(hmonitor, (&raw mut info).cast::<MONITORINFO>()).as_bool() };

        if ok {
            let end = info
                .szDevice
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(info.szDevice.len());
            let device_id = String::from_utf16_lossy(&info.szDevice[..end]);
            let clean_name = device_id.trim_start_matches(r"\\.\").to_owned();
            let r = info.monitorInfo.rcMonitor;
            let is_primary = (info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY_FLAG) != 0;

            let descriptor = MonitorDescriptor {
                id: device_id,
                name: if is_primary {
                    format!("{clean_name} (Primary)")
                } else {
                    clean_name
                },
                width: r.right - r.left,
                height: r.bottom - r.top,
                is_primary,
            };

            // SAFETY: `lparam` was constructed from `&raw mut entries` in `collect_monitor_entries`
            // on the same thread and outlives this callback invocation.
            let list = unsafe { &mut *(lparam.0 as *mut Vec<MonitorEntry>) };
            list.push(MonitorEntry {
                descriptor,
                rect: r,
            });
        }

        BOOL(1)
    }

    pub fn harden_window_initial(hwnd_raw: isize, shared: &SharedOverlayState) {
        let hwnd = HWND(hwnd_raw as *mut c_void);
        let (preferred_monitor, anchor) = shared
            .lock()
            .ok()
            .map(|guard| (guard.preferred_monitor.clone(), guard.anchor))
            .unwrap_or((None, island_core::IslandAnchor::Center));

        strip_frame_styles(hwnd);
        disable_dwm_decorations(hwnd);
        apply_focus_mode(hwnd, FocusMode::Passthrough);
        position_top_aligned(hwnd, preferred_monitor.as_deref(), anchor);
    }

    pub fn spawn_overlay_worker(
        app: AppHandle,
        hwnd_raw: isize,
        shared: SharedOverlayState,
        last_external_hwnd: Arc<AtomicIsize>,
        flags: Arc<RuntimeFlags>,
        scheduler: SchedulerHandle,
        cancel: CancellationToken,
    ) {
        let spawn_result = std::thread::Builder::new()
            .name("island-win32-overlay".into())
            .spawn(move || {
                let hwnd = HWND(hwnd_raw as *mut c_void);
                run_overlay_loop(
                    &app,
                    hwnd,
                    &shared,
                    &last_external_hwnd,
                    &flags,
                    &scheduler,
                    &cancel,
                );
            });

        if let Err(err) = spawn_result {
            tracing::error!(error = %err, "failed to spawn win32 overlay worker thread");
        }
    }

    fn run_overlay_loop(
        app: &AppHandle,
        hwnd: HWND,
        shared: &SharedOverlayState,
        shared_last_ext: &AtomicIsize,
        flags: &RuntimeFlags,
        scheduler: &SchedulerHandle,
        cancel: &CancellationToken,
    ) {
        let mut focus_mode = FocusMode::Passthrough;
        let mut last_hover = false;
        let mut last_dodged = false;
        let mut hover_dwell_start: Option<Instant> = None;
        let mut hidden_for_fullscreen = false;
        let mut fullscreen_confirm_count: u8 = 0;
        let mut last_external_hwnd: Option<HWND> = None;
        let mut cached_fg: Option<FgWindowCache> = None;
        let mut fg_overlaps_top = false;
        let mut last_fg_overlap_check = Instant::now() - FG_OVERLAP_POLL_INTERVAL;
        let mut last_fullscreen_check = Instant::now();
        let mut last_style_check = Instant::now();
        let mut cached_monitor_rect: Option<RECT> = None;
        let mut cached_monitor_pref: Option<String> = None;
        let mut pending_follow_rect: Option<(RECT, Instant)> = None;
        let mut last_monitor_refresh = Instant::now();
        let mut appbar = TopAppBarGuard::new();
        let mut last_caps_lock = is_caps_lock_on();
        let mut last_layout_hwnd: Option<HWND> = None;
        let mut last_layout_hkl: usize = 0;
        let mut last_auto_awake: Option<&'static str> = None;

        while !cancel.is_cancelled() {
            // 1. Read shared overlay configuration quickly without holding the lock across Win32 waits.
            let (
                hit_rect,
                want_typing,
                auto_hide,
                tab_bar_protection,
                anchor,
                island_scale,
                preferred_monitor,
                follow_active_monitor,
                auto_keep_awake_apps,
                position_dirty,
                capture_suspended,
            ) = if let Ok(mut guard) = shared.lock() {
                let dirty = guard.position_dirty;
                guard.position_dirty = false;
                (
                    guard.hit_rect,
                    guard.typing_focus,
                    guard.auto_hide_fullscreen,
                    guard.tab_bar_protection,
                    guard.anchor,
                    guard.scale,
                    guard.preferred_monitor.clone(),
                    guard.follow_active_monitor,
                    guard.auto_keep_awake_apps,
                    dirty,
                    guard.capture_suspended,
                )
            } else {
                std::thread::sleep(Duration::from_millis(80));
                continue;
            };

            appbar.pump_messages();

            if capture_suspended {
                std::thread::sleep(Duration::from_millis(80));
                continue;
            }

            // 2. Periodically re-verify borderless styles, cached monitor placement, AppBar reservation,
            //    and desktop Z-order (recovers cleanly if `Win+D` or a shell flyout bumps our overlay).
            let monitor_stale = last_monitor_refresh.elapsed() >= Duration::from_secs(6);
            if follow_active_monitor {
                let disconnected = cached_monitor_rect
                    .is_some_and(|rect| monitor_stale && !is_monitor_rect_connected(rect));
                if cached_monitor_rect.is_none() || disconnected {
                    let resolved = if !flags.is_expanded() && !last_hover && !want_typing {
                        last_external_hwnd
                            .and_then(resolve_window_monitor_rect)
                            .unwrap_or_else(|| resolve_monitor_rect(None))
                    } else {
                        resolve_monitor_rect(None)
                    };
                    cached_monitor_rect = Some(resolved);
                    if let Ok(mut guard) = shared.lock() {
                        guard.active_monitor_bounds = Some(rect_to_capture_bounds(resolved));
                    }
                    if disconnected {
                        position_top_aligned_rect(hwnd, resolved, anchor);
                    }
                    pending_follow_rect = None;
                    last_monitor_refresh = Instant::now();
                } else if monitor_stale {
                    last_monitor_refresh = Instant::now();
                }
            } else {
                let refresh_monitor = position_dirty
                    || cached_monitor_rect.is_none()
                    || cached_monitor_pref != preferred_monitor
                    || monitor_stale;
                if refresh_monitor {
                    let resolved = resolve_monitor_rect(preferred_monitor.as_deref());
                    cached_monitor_rect = Some(resolved);
                    if let Ok(mut guard) = shared.lock() {
                        guard.active_monitor_bounds = Some(rect_to_capture_bounds(resolved));
                    }
                    cached_monitor_pref.clone_from(&preferred_monitor);
                    pending_follow_rect = None;
                    last_monitor_refresh = Instant::now();
                }
            }

            if let Some(target_rect) = cached_monitor_rect {
                let reserve_enabled = tab_bar_protection == TabBarProtection::ReserveTopSpace;
                let reserve_phys_h =
                    (COMPACT_PILL_HEIGHT * island_scale * dpi_scale(hwnd)).round() as i32;
                appbar.sync(reserve_enabled, target_rect, reserve_phys_h);
            }

            if position_dirty || last_style_check.elapsed() >= Duration::from_millis(2500) {
                if strip_frame_styles(hwnd) {
                    disable_dwm_decorations(hwnd);
                }
                if let Some(target_rect) = cached_monitor_rect {
                    position_top_aligned_rect(hwnd, target_rect, anchor);
                }
                if !hidden_for_fullscreen && needs_desktop_visibility_recovery(hwnd) {
                    set_overlay_visibility_on_ui_thread(app, hwnd, true);
                }
                last_style_check = Instant::now();
            }

            // 3. Track the active external foreground window (cached per HWND to avoid repeated OpenProcess).
            // SAFETY: `GetForegroundWindow` is a thread-safe Win32 query returning the current foreground HWND.
            let fg = unsafe { GetForegroundWindow() };
            let mut fg_changed = false;
            if !fg.0.is_null() && fg != hwnd {
                last_external_hwnd = Some(fg);
                shared_last_ext.store(fg.0 as isize, Ordering::Release);
                if cached_fg.as_ref().is_none_or(|c| c.hwnd != fg) {
                    let class_name = window_class_name(fg);
                    let exe_lower = query_process_exe_lower(fg);
                    let is_browser = is_known_browser_exe(&exe_lower);
                    let is_explorer_or_desktop =
                        is_explorer_or_desktop_window(&class_name, &exe_lower);
                    let keep_awake_app = is_keep_awake_app_exe(&exe_lower);
                    cached_fg = Some(FgWindowCache {
                        hwnd: fg,
                        class_name,
                        is_browser,
                        is_explorer_or_desktop,
                        keep_awake_app,
                    });
                    fg_changed = true;
                }
            }

            // 3a. Optional App-Aware Auto Keep Awake (PowerPoint / OBS / Zoom / Teams / VLC / mpv).
            let desired_auto_awake = if auto_keep_awake_apps && !flags.is_screen_locked() {
                cached_fg.as_ref().and_then(|c| c.keep_awake_app)
            } else {
                None
            };
            if desired_auto_awake != last_auto_awake {
                last_auto_awake = desired_auto_awake;
                scheduler.set_auto_keep_awake(desired_auto_awake);
            }

            // 3b. Optional "Follow Active Display" relocation with 450 ms hysteresis so transient
            //     popups or desktop clicks never cause distracting monitor jumping.
            if follow_active_monitor
                && !flags.is_expanded()
                && !last_hover
                && !want_typing
                && !fg.0.is_null()
                && fg != hwnd
                && cached_fg
                    .as_ref()
                    .is_some_and(|m| !is_desktop_shell_class(&m.class_name))
                && let Some(fg_rect) = resolve_window_monitor_rect(fg)
            {
                if cached_monitor_rect != Some(fg_rect) {
                    match pending_follow_rect {
                        Some((pending, started)) if pending == fg_rect => {
                            if started.elapsed() >= FOLLOW_MONITOR_HYSTERESIS {
                                cached_monitor_rect = Some(fg_rect);
                                if let Ok(mut guard) = shared.lock() {
                                    guard.active_monitor_bounds =
                                        Some(rect_to_capture_bounds(fg_rect));
                                }
                                pending_follow_rect = None;
                                position_top_aligned_rect(hwnd, fg_rect, anchor);
                                let reserve_enabled =
                                    tab_bar_protection == TabBarProtection::ReserveTopSpace;
                                let reserve_phys_h =
                                    (COMPACT_PILL_HEIGHT * island_scale * dpi_scale(hwnd)).round()
                                        as i32;
                                appbar.sync(reserve_enabled, fg_rect, reserve_phys_h);
                            }
                        }
                        _ => {
                            pending_follow_rect = Some((fg_rect, Instant::now()));
                        }
                    }
                } else {
                    pending_follow_rect = None;
                }
            } else {
                pending_follow_rect = None;
            }

            // 4. Verified, debounced same-monitor fullscreen auto-hide & lock-screen sleep check.
            if last_fullscreen_check.elapsed() >= FULLSCREEN_POLL_INTERVAL {
                let locked = query_shell_notify_state() == ShellNotifyState::ScreenLocked;
                let was_locked = flags.screen_locked.swap(locked, Ordering::AcqRel);
                if locked != was_locked {
                    if locked {
                        set_webview_memory_target_low(app, true);
                        set_webview_suspended(app, true);
                        trim_working_set();
                    } else if !hidden_for_fullscreen {
                        set_webview_suspended(app, false);
                        if !flags.is_stealth() {
                            set_webview_memory_target_low(app, false);
                        }
                    }
                }
                if locked {
                    last_fullscreen_check = Instant::now();
                    std::thread::sleep(Duration::from_millis(500));
                    continue;
                }

                let detected_fullscreen = auto_hide
                    && !last_hover
                    && !want_typing
                    && is_fullscreen_app_on_island_monitor(hwnd);

                if detected_fullscreen {
                    fullscreen_confirm_count = fullscreen_confirm_count.saturating_add(1);
                } else {
                    fullscreen_confirm_count = 0;
                }

                let should_hide = if hidden_for_fullscreen {
                    detected_fullscreen
                } else {
                    fullscreen_confirm_count >= FULLSCREEN_CONFIRM_THRESHOLD
                };

                if should_hide != hidden_for_fullscreen {
                    hidden_for_fullscreen = should_hide;
                    flags.island_hidden.store(should_hide, Ordering::Release);
                    if !should_hide {
                        set_webview_suspended(app, false);
                    }
                    set_overlay_visibility_on_ui_thread(app, hwnd, !should_hide);
                    let _ = app.emit("island://fullscreen-hidden", should_hide);
                    set_webview_memory_target_low(
                        app,
                        should_hide || (!flags.is_expanded() && flags.is_stealth()),
                    );
                    if should_hide {
                        set_webview_suspended(app, true);
                        if last_dodged {
                            last_dodged = false;
                            let _ = app.emit("island://tab-dodge", false);
                        }
                        trim_working_set();
                    }
                }
                last_fullscreen_check = Instant::now();
            }

            if hidden_for_fullscreen || flags.is_screen_locked() {
                std::thread::sleep(Duration::from_millis(if flags.is_screen_locked() {
                    500
                } else {
                    200
                }));
                continue;
            }

            // 5. Instant Caps Lock & Input Language toggle micro-HUD (zero hooks, zero extra threads).
            let caps_now = is_caps_lock_on();
            if caps_now != last_caps_lock {
                last_caps_lock = caps_now;
                if flags.status_hud_enabled() && !flags.is_expanded() {
                    let _ = app.emit(
                        "island://status-hud",
                        island_core::StatusHudEvent {
                            kind: "capsLock".into(),
                            label: "Caps Lock".into(),
                            detail: if caps_now { "ON".into() } else { "OFF".into() },
                            active: caps_now,
                        },
                    );
                }
            }

            if let Some(ext_fg) = last_external_hwnd {
                let hkl_now = window_keyboard_layout_raw(ext_fg);
                if hkl_now != 0 {
                    if last_layout_hwnd == Some(ext_fg)
                        && last_layout_hkl != 0
                        && hkl_now != last_layout_hkl
                        && flags.status_hud_enabled()
                        && !flags.is_expanded()
                    {
                        let tag = format_keyboard_layout_tag(hkl_now);
                        let _ = app.emit(
                            "island://status-hud",
                            island_core::StatusHudEvent {
                                kind: "keyboard".into(),
                                label: "Keyboard".into(),
                                detail: tag,
                                active: true,
                            },
                        );
                    }
                    last_layout_hwnd = Some(ext_fg);
                    last_layout_hkl = hkl_now;
                }
            }

            // 6. Refresh foreground top-edge overlap when the active window changes or periodically.
            let cursor_pos = cursor_in_logical_canvas(hwnd);
            let near_top_bezel = cursor_pos.is_some_and(|(_, cy)| cy <= 180.0);
            let needs_overlap_check = matches!(
                tab_bar_protection,
                TabBarProtection::SmartDodge | TabBarProtection::AutoTuckBrowsers
            );
            if needs_overlap_check
                && (fg_changed
                    || last_fg_overlap_check.elapsed() >= FG_OVERLAP_POLL_INTERVAL
                    || (near_top_bezel
                        && last_fg_overlap_check.elapsed() >= Duration::from_millis(120)))
            {
                fg_overlaps_top = cached_fg.as_ref().is_some_and(|meta| {
                    inspect_foreground_top_overlap(
                        hwnd,
                        meta,
                        cached_monitor_rect,
                        hit_rect,
                        anchor,
                    )
                });
                last_fg_overlap_check = Instant::now();
            } else if !needs_overlap_check {
                fg_overlaps_top = false;
            }

            // 6. Global cursor hit-testing, Browser Tab Bar Protection (Smart Dodge / Auto-Tuck),
            //    Alt click-through, and browser-safe File Shelf drag detection.
            let lbutton_down = is_left_mouse_down();
            let alt_down = is_alt_down();
            let island_expanded = flags.is_expanded();
            let fg_is_browser = cached_fg.as_ref().is_some_and(|m| m.is_browser);
            let fg_is_explorer_or_desktop =
                cached_fg.as_ref().is_some_and(|m| m.is_explorer_or_desktop);

            let current_dwell_ms = hover_dwell_start
                .map(|started| started.elapsed().as_millis().min(u128::from(u32::MAX)) as u32)
                .unwrap_or(0);

            let decision = evaluate_cursor_interaction(CursorInput {
                cursor: cursor_pos,
                hit_rect,
                anchor,
                island_expanded,
                want_typing,
                lbutton_down,
                alt_down,
                protection: tab_bar_protection,
                fg_overlaps_top,
                fg_is_browser,
                fg_is_explorer_or_desktop,
                was_dodged: last_dodged,
                was_hovering: last_hover,
                hover_dwell_ms: current_dwell_ms,
            });

            if decision.in_trigger_zone {
                if hover_dwell_start.is_none() {
                    hover_dwell_start = Some(Instant::now());
                }
            } else {
                hover_dwell_start = None;
            }

            if decision.dodged != last_dodged {
                last_dodged = decision.dodged;
                let _ = app.emit("island://tab-dodge", decision.dodged);
            }

            if decision.hover != last_hover {
                last_hover = decision.hover;
                let _ = app.emit("island://cursor-hover", decision.hover);
            }

            // 7. Advance 3-state Focus Machine.
            if decision.focus_mode != focus_mode {
                let was_typing = focus_mode == FocusMode::ExplicitTyping;
                focus_mode = decision.focus_mode;
                apply_focus_mode(hwnd, focus_mode);

                if focus_mode == FocusMode::ExplicitTyping {
                    // SAFETY: `hwnd` is valid; focusing our own window was explicitly requested by clicking a text field.
                    unsafe {
                        let _ = SetForegroundWindow(hwnd);
                    }
                } else if was_typing && let Some(prev) = last_external_hwnd {
                    // SAFETY: Verify `prev` is still a live window before restoring focus.
                    unsafe {
                        if IsWindow(Some(prev)).as_bool() {
                            let _ = SetForegroundWindow(prev);
                        }
                    }
                }
            }

            // Proximity-adaptive polling:
            // - 40 Hz (25 ms) while hovering, typing, dodging, or near the top bezel
            // - 10 Hz (100 ms) when cursor is elsewhere on screen (cuts idle wakeups ~75%)
            let sleep_ms = if decision.hover
                || decision.in_trigger_zone
                || decision.dodged
                || want_typing
                || near_top_bezel
            {
                25
            } else {
                100
            };
            std::thread::sleep(Duration::from_millis(sleep_ms));
        }

        // Explicitly release any active `SHAppBarMessage` work-area reservation on clean worker exit.
        appbar.release();
    }

    fn strip_frame_styles(hwnd: HWND) -> bool {
        // SAFETY: `hwnd` is the live island window handle; style manipulation is safe on a valid HWND.
        unsafe {
            let current_style = GetWindowLongPtrW(hwnd, GWL_STYLE);
            let frame_bits = (WS_CAPTION.0
                | WS_THICKFRAME.0
                | WS_BORDER.0
                | WS_DLGFRAME.0
                | WS_SYSMENU.0
                | WS_MINIMIZEBOX.0
                | WS_MAXIMIZEBOX.0) as isize;
            let desired_style = (current_style & !frame_bits) | (WS_POPUP.0 as isize);

            let current_ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            let frame_ex_bits = (WS_EX_WINDOWEDGE.0
                | WS_EX_DLGMODALFRAME.0
                | WS_EX_CLIENTEDGE.0
                | WS_EX_STATICEDGE.0
                | WS_EX_APPWINDOW.0) as isize;
            let desired_ex = current_ex & !frame_ex_bits;

            let mut changed = false;
            if desired_style != current_style {
                SetWindowLongPtrW(hwnd, GWL_STYLE, desired_style);
                changed = true;
            }
            if desired_ex != current_ex {
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, desired_ex);
                changed = true;
            }
            if changed {
                let _ = SetWindowPos(
                    hwnd,
                    Some(HWND_TOPMOST),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
                );
            }
            changed
        }
    }

    /// Disables DWM non-client frame rendering, Windows 11 rounded-corner clipping, and the
    /// 1px structural border. Paired with `WS_EX_NOREDIRECTIONBITMAP` (`noRedirectionBitmap: true`
    /// in `tauri.conf.json`), neither DWM nor legacy GDI `DefWindowProc` can paint a top bar.
    fn disable_dwm_decorations(hwnd: HWND) {
        let nc_policy = DWMNCRP_DISABLED;
        let corner_pref = DWMWCP_DONOTROUND;
        let border_color: u32 = DWMWA_COLOR_NONE;

        // SAFETY: Each attribute value is stack-allocated with matching exact byte size for `hwnd`.
        unsafe {
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_NCRENDERING_POLICY,
                (&raw const nc_policy).cast::<c_void>(),
                size_of_val(&nc_policy) as u32,
            );
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                (&raw const corner_pref).cast::<c_void>(),
                size_of_val(&corner_pref) as u32,
            );
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_BORDER_COLOR,
                (&raw const border_color).cast::<c_void>(),
                size_of_val(&border_color) as u32,
            );
        }
    }

    fn apply_focus_mode(hwnd: HWND, mode: FocusMode) {
        // SAFETY: `hwnd` is the live island window handle owned by this process.
        unsafe {
            let current = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            let mut desired = current;

            desired |= (WS_EX_TOOLWINDOW.0 | WS_EX_TOPMOST.0 | WS_EX_LAYERED.0) as isize;
            desired &= !((WS_EX_APPWINDOW.0
                | WS_EX_WINDOWEDGE.0
                | WS_EX_DLGMODALFRAME.0
                | WS_EX_CLIENTEDGE.0
                | WS_EX_STATICEDGE.0) as isize);

            match mode {
                FocusMode::Passthrough => {
                    desired |= (WS_EX_NOACTIVATE.0 | WS_EX_TRANSPARENT.0) as isize;
                }
                FocusMode::NonActivatingInteractive => {
                    desired |= WS_EX_NOACTIVATE.0 as isize;
                    desired &= !(WS_EX_TRANSPARENT.0 as isize);
                }
                FocusMode::ExplicitTyping => {
                    desired &= !((WS_EX_NOACTIVATE.0 | WS_EX_TRANSPARENT.0) as isize);
                }
            }

            if desired != current {
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, desired);
                // Intentionally omit `SWP_FRAMECHANGED` on ex-style hit-test/activation toggles so
                // Windows never triggers non-client frame repaint (`WM_NCPAINT` / `WM_NCCALCSIZE`).
                let _ = SetWindowPos(
                    hwnd,
                    Some(HWND_TOPMOST),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
            }
        }
    }

    fn position_top_aligned(
        hwnd: HWND,
        preferred_monitor: Option<&str>,
        anchor: island_core::IslandAnchor,
    ) {
        position_top_aligned_rect(hwnd, resolve_monitor_rect(preferred_monitor), anchor);
    }

    fn position_top_aligned_rect(hwnd: HWND, target_rect: RECT, anchor: island_core::IslandAnchor) {
        let monitor_width = target_rect.right - target_rect.left;
        let scale = dpi_scale(hwnd);
        let phys_w = (CANVAS_WIDTH * scale).round() as i32;
        let phys_h = (CANVAS_HEIGHT * scale).round() as i32;

        let target_x = compute_anchored_window_x(target_rect.left, monitor_width, phys_w, anchor);
        let target_y = target_rect.top;

        // SAFETY: `GetWindowRect` and `SetWindowPos` operate on our live island HWND.
        unsafe {
            let mut cur = RECT::default();
            if GetWindowRect(hwnd, &mut cur).is_ok()
                && cur.left == target_x
                && cur.top == target_y
                && (cur.right - cur.left) == phys_w
                && (cur.bottom - cur.top) == phys_h
            {
                return;
            }

            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                target_x,
                target_y,
                phys_w,
                phys_h,
                SWP_NOACTIVATE,
            );
        }
    }

    fn resolve_monitor_rect(preferred_monitor: Option<&str>) -> RECT {
        if let Some(pref) = preferred_monitor {
            let monitors = collect_monitor_entries();
            if let Some(found) = monitors.into_iter().find(|m| m.descriptor.id == pref) {
                return found.rect;
            }
        }

        // SAFETY: `MonitorFromPoint` and `GetMonitorInfoW` with initialized `cbSize` are safe read-only calls.
        unsafe {
            let monitor = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
            let mut info = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if GetMonitorInfoW(monitor, &mut info).as_bool() {
                return info.rcMonitor;
            }
        }

        RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        }
    }

    fn cursor_in_logical_canvas(hwnd: HWND) -> Option<(f32, f32)> {
        // SAFETY: Both `GetCursorPos` and `GetWindowRect` write to stack-allocated structs.
        unsafe {
            let mut pt = POINT::default();
            GetCursorPos(&mut pt).ok()?;

            let mut win_rect = RECT::default();
            GetWindowRect(hwnd, &mut win_rect).ok()?;

            let scale = dpi_scale(hwnd);
            let local_x = (pt.x - win_rect.left) as f32 / scale;
            let local_y = (pt.y - win_rect.top) as f32 / scale;
            Some((local_x, local_y))
        }
    }

    fn dpi_scale(hwnd: HWND) -> f32 {
        // SAFETY: `GetDpiForWindow` returns the DPI for `hwnd` or 0 on error.
        let dpi = unsafe { GetDpiForWindow(hwnd) };
        if dpi == 0 { 1.0 } else { dpi as f32 / 96.0 }
    }

    fn is_left_mouse_down() -> bool {
        // SAFETY: `GetAsyncKeyState` is a stateless Win32 input query.
        unsafe { (GetAsyncKeyState(i32::from(VK_LBUTTON.0)) as u16 & 0x8000) != 0 }
    }

    fn is_alt_down() -> bool {
        // SAFETY: `GetAsyncKeyState` is a stateless Win32 input query.
        unsafe { (GetAsyncKeyState(i32::from(VK_MENU.0)) as u16 & 0x8000) != 0 }
    }

    fn query_process_exe_lower(hwnd: HWND) -> String {
        let mut pid: u32 = 0;
        // SAFETY: `GetWindowThreadProcessId` writes the owning PID to stack variable `pid`.
        unsafe {
            let _ = GetWindowThreadProcessId(hwnd, Some(&raw mut pid));
        }
        if pid == 0 {
            return String::new();
        }
        // SAFETY: Limited query access opens the process handle safely; RAII guard closes it.
        let Ok(handle) = (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) })
        else {
            return String::new();
        };
        let _guard = ProcessHandleGuard(handle);

        let mut buf = [0u16; 260];
        let mut len = buf.len() as u32;
        // SAFETY: `buf` is a stack UTF-16 buffer of `len` elements; `QueryFullProcessImageNameW` updates `len`.
        let ok = unsafe {
            QueryFullProcessImageNameW(
                handle,
                PROCESS_NAME_WIN32,
                PWSTR(buf.as_mut_ptr()),
                &raw mut len,
            )
        }
        .is_ok();
        if !ok || len == 0 {
            return String::new();
        }
        let full = String::from_utf16_lossy(&buf[..(len as usize).min(buf.len())]);
        full.rsplit(['\\', '/'])
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase()
    }

    fn inspect_foreground_top_overlap(
        island_hwnd: HWND,
        fg_meta: &FgWindowCache,
        cached_monitor_rect: Option<RECT>,
        hit_rect: HitRect,
        anchor: IslandAnchor,
    ) -> bool {
        let fg = fg_meta.hwnd;
        if is_ignored_fullscreen_class(&fg_meta.class_name) {
            return false;
        }
        // SAFETY: Read-only Win32 window/monitor/DWM bounds queries on validated handles.
        unsafe {
            if fg.0.is_null()
                || fg == island_hwnd
                || fg == GetDesktopWindow()
                || fg == GetShellWindow()
                || !IsWindow(Some(fg)).as_bool()
                || !IsWindowVisible(fg).as_bool()
                || IsIconic(fg).as_bool()
            {
                return false;
            }

            let mut cloaked: u32 = 0;
            if DwmGetWindowAttribute(
                fg,
                DWMWA_CLOAKED,
                (&raw mut cloaked).cast::<c_void>(),
                size_of_val(&cloaked) as u32,
            )
            .is_ok()
                && cloaked != 0
            {
                return false;
            }

            let island_mon = MonitorFromWindow(island_hwnd, MONITOR_DEFAULTTONEAREST);
            let fg_mon = MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST);
            if island_mon.0.is_null() || fg_mon != island_mon {
                return false;
            }

            let mon_rect = if let Some(r) = cached_monitor_rect {
                r
            } else {
                let mut info = MONITORINFO {
                    cbSize: size_of::<MONITORINFO>() as u32,
                    ..Default::default()
                };
                if !GetMonitorInfoW(island_mon, &mut info).as_bool() {
                    return false;
                }
                info.rcMonitor
            };

            let mut fg_rect = RECT::default();
            if DwmGetWindowAttribute(
                fg,
                DWMWA_EXTENDED_FRAME_BOUNDS,
                (&raw mut fg_rect).cast::<c_void>(),
                size_of_val(&fg_rect) as u32,
            )
            .is_err()
                && GetWindowRect(fg, &mut fg_rect).is_err()
            {
                return false;
            }

            let is_zoomed = IsZoomed(fg).as_bool();
            let scale = dpi_scale(island_hwnd);
            let pill_width_px = (hit_rect.width.max(300.0) * scale).round() as i32;
            let margin_px = (16.0 * scale).round() as i32;
            let (pill_left, pill_right) = compute_anchored_pill_band(
                mon_rect.left,
                mon_rect.right,
                pill_width_px,
                margin_px,
                anchor,
            );

            window_overlaps_top_pill_band(
                rect_to_bounds(fg_rect),
                rect_to_bounds(mon_rect),
                is_zoomed,
                pill_left,
                pill_right,
            )
        }
    }

    /// Dispatches `ShowWindow` + `HWND_TOPMOST` restoration on the main UI thread so WebView2's
    /// DirectComposition visual tree (`WS_EX_NOREDIRECTIONBITMAP`) never desynchronizes cross-thread.
    fn set_overlay_visibility_on_ui_thread(app: &AppHandle, hwnd: HWND, visible: bool) {
        let hwnd_raw = hwnd.0 as isize;
        let _ = app.run_on_main_thread(move || {
            let target = HWND(hwnd_raw as *mut c_void);
            // SAFETY: Executing on the owning UI thread for our validated island HWND.
            unsafe {
                if !IsWindow(Some(target)).as_bool() {
                    return;
                }
                if visible {
                    let _ = ShowWindow(target, SW_SHOWNOACTIVATE);
                    let _ = SetWindowPos(
                        target,
                        Some(HWND_TOPMOST),
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                    );
                } else {
                    let _ = ShowWindow(target, SW_HIDE);
                }
            }
        });
    }

    /// Detects whether Windows Shell (`Win+D`, desktop focus, or a topmost shell band) hid,
    /// minimized, stripped `WS_EX_TOPMOST` from, or pushed the desktop above our island window.
    fn needs_desktop_visibility_recovery(hwnd: HWND) -> bool {
        // SAFETY: Read-only Win32 window state and Z-order queries on our live island HWND.
        unsafe {
            if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
                return true;
            }
            let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            if (ex_style & (WS_EX_TOPMOST.0 as isize)) == 0 {
                return true;
            }
            // Walk a bounded slice of higher-Z windows to detect if `Win+D` / Show Desktop
            // elevated `Progman`/`WorkerW` above our topmost overlay.
            let mut cursor = hwnd;
            for _ in 0..32 {
                let Ok(prev_above) = GetWindow(cursor, GW_HWNDPREV) else {
                    break;
                };
                if prev_above.0.is_null() {
                    break;
                }
                if IsWindowVisible(prev_above).as_bool() {
                    let cls = window_class_name(prev_above);
                    if is_desktop_shell_class(&cls) {
                        return true;
                    }
                }
                cursor = prev_above;
            }
        }
        false
    }

    /// Verifies that the active foreground window is a real fullscreen application on the exact
    /// same monitor as the Dynamic Island (ignoring Desktop `Progman`/`WorkerW`, Shell flyouts,
    /// cloaked virtual-desktop windows, and normal maximized windows).
    fn is_fullscreen_app_on_island_monitor(island_hwnd: HWND) -> bool {
        // SAFETY: Read-only Win32 foreground/monitor/DWM inspection calls with validated stack structs.
        unsafe {
            let fg = GetForegroundWindow();
            if fg.0.is_null()
                || fg == island_hwnd
                || fg == GetDesktopWindow()
                || fg == GetShellWindow()
            {
                return false;
            }
            if !IsWindowVisible(fg).as_bool() || IsIconic(fg).as_bool() {
                return false;
            }

            // Skip windows cloaked on another virtual desktop or suspended UWP shells.
            let mut cloaked: u32 = 0;
            if DwmGetWindowAttribute(
                fg,
                DWMWA_CLOAKED,
                (&raw mut cloaked).cast::<c_void>(),
                size_of_val(&cloaked) as u32,
            )
            .is_ok()
                && cloaked != 0
            {
                return false;
            }

            // Only hide when the fullscreen window occupies the SAME monitor as the Dynamic Island.
            let island_mon = MonitorFromWindow(island_hwnd, MONITOR_DEFAULTTONEAREST);
            let fg_mon = MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST);
            if island_mon.0.is_null() || fg_mon != island_mon {
                return false;
            }

            let mut mon_info = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if !GetMonitorInfoW(island_mon, &mut mon_info).as_bool() {
                return false;
            }

            let mut fg_rect = RECT::default();
            if DwmGetWindowAttribute(
                fg,
                DWMWA_EXTENDED_FRAME_BOUNDS,
                (&raw mut fg_rect).cast::<c_void>(),
                size_of_val(&fg_rect) as u32,
            )
            .is_err()
                && GetWindowRect(fg, &mut fg_rect).is_err()
            {
                return false;
            }

            let class_name = window_class_name(fg);
            let fg_style = GetWindowLongPtrW(fg, GWL_STYLE);
            let caption_bits = WS_CAPTION.0 as isize;
            let has_caption = (fg_style & caption_bits) == caption_bits;
            let notify_state = query_shell_notify_state();

            is_genuine_fullscreen_window(
                &class_name,
                rect_to_bounds(fg_rect),
                rect_to_bounds(mon_info.rcMonitor),
                rect_to_bounds(mon_info.rcWork),
                has_caption,
                notify_state,
            )
        }
    }

    fn window_class_name(hwnd: HWND) -> String {
        let mut buf = [0u16; 128];
        // SAFETY: `buf` is a valid stack UTF-16 buffer of length `buf.len()`.
        let len = unsafe { GetClassNameW(hwnd, &mut buf) };
        if len <= 0 {
            return String::new();
        }
        String::from_utf16_lossy(&buf[..(len as usize).min(buf.len())])
    }

    fn query_shell_notify_state() -> ShellNotifyState {
        // SAFETY: `SHQueryUserNotificationState` is a stateless Windows shell query.
        match unsafe { SHQueryUserNotificationState() } {
            Ok(state) if state == QUNS_NOT_PRESENT => ShellNotifyState::ScreenLocked,
            Ok(state)
                if state == QUNS_RUNNING_D3D_FULL_SCREEN || state == QUNS_PRESENTATION_MODE =>
            {
                ShellNotifyState::ExclusiveD3dOrPresentation
            }
            Ok(state) if state == QUNS_BUSY => ShellNotifyState::Busy,
            _ => ShellNotifyState::Normal,
        }
    }

    fn resolve_window_monitor_rect(target: HWND) -> Option<RECT> {
        if target.0.is_null() {
            return None;
        }
        // SAFETY: Read-only Win32 monitor lookup with validated `MONITORINFO.cbSize`.
        unsafe {
            let hmon = MonitorFromWindow(target, MONITOR_DEFAULTTONEAREST);
            if hmon.0.is_null() {
                return None;
            }
            let mut info = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if GetMonitorInfoW(hmon, &mut info).as_bool() {
                Some(info.rcMonitor)
            } else {
                None
            }
        }
    }

    fn is_monitor_rect_connected(rect: RECT) -> bool {
        let center = POINT {
            x: rect.left + (rect.right - rect.left) / 2,
            y: rect.top + (rect.bottom - rect.top) / 2,
        };
        // SAFETY: Read-only Win32 monitor probe with `MONITOR_DEFAULTTONULL` and validated `cbSize`.
        unsafe {
            let hmon = MonitorFromPoint(center, MONITOR_DEFAULTTONULL);
            if hmon.0.is_null() {
                return false;
            }
            let mut info = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            GetMonitorInfoW(hmon, &mut info).as_bool() && info.rcMonitor == rect
        }
    }

    fn rect_to_capture_bounds(r: RECT) -> (i32, i32, u32, u32) {
        (
            r.left,
            r.top,
            (r.right - r.left).max(1) as u32,
            (r.bottom - r.top).max(1) as u32,
        )
    }

    const fn rect_to_bounds(r: RECT) -> Bounds {
        Bounds {
            left: r.left,
            top: r.top,
            right: r.right,
            bottom: r.bottom,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Bounds {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ShellNotifyState {
    ScreenLocked,
    ExclusiveD3dOrPresentation,
    Busy,
    Normal,
}

/// Windows desktop wallpaper/icon host classes that must never cover or hide the island.
fn is_desktop_shell_class(class_name: &str) -> bool {
    matches!(
        class_name,
        "Progman" | "WorkerW" | "SysListView32" | "SHELLDLL_DefView"
    )
}

/// Shell chrome & desktop classes excluded from fullscreen auto-hide detection.
fn is_ignored_fullscreen_class(class_name: &str) -> bool {
    class_name.is_empty()
        || is_desktop_shell_class(class_name)
        || matches!(
            class_name,
            "Shell_TrayWnd"
                | "Shell_SecondaryTrayWnd"
                | "NotifyIconOverflowWindow"
                | "TopLevelWindowForOverflowXamlIsland"
                | "Windows.UI.Core.CoreWindow"
                | "MultitaskingViewFrame"
                | "TaskListThumbnailWnd"
                | "XamlExplorerHostIslandWindow"
                | "ForegroundStaging"
                | "Shell_InputSwitchTopLevelWindow"
                | "DV2ControlHost"
                | "EdgeUiInputTopWndClass"
        )
}

/// Pure predicate deciding whether a foreground window on the island's monitor is a genuine
/// fullscreen application (game, F11 browser, fullscreen video) rather than the Windows desktop,
/// shell overlay, or a regular maximized window.
fn is_genuine_fullscreen_window(
    class_name: &str,
    fg_bounds: Bounds,
    monitor_bounds: Bounds,
    work_bounds: Bounds,
    has_caption: bool,
    notify_state: ShellNotifyState,
) -> bool {
    if is_ignored_fullscreen_class(class_name) {
        return false;
    }

    const TOLERANCE_PX: i32 = 2;
    let covers_monitor = fg_bounds.left <= monitor_bounds.left + TOLERANCE_PX
        && fg_bounds.top <= monitor_bounds.top + TOLERANCE_PX
        && fg_bounds.right >= monitor_bounds.right - TOLERANCE_PX
        && fg_bounds.bottom >= monitor_bounds.bottom - TOLERANCE_PX;
    if !covers_monitor {
        return false;
    }

    if notify_state == ShellNotifyState::ExclusiveD3dOrPresentation {
        return true;
    }

    // Borderless fullscreen games, F11 browsers, YouTube/Netflix fullscreen, and VLC/mpv strip `WS_CAPTION`.
    if !has_caption {
        return true;
    }

    // UWP fullscreen (`ApplicationFrameWindow`) can retain `WS_CAPTION` while reporting `QUNS_BUSY`.
    // Only accept that when the taskbar reserves real work-area inset (>= 8px) so normal maximized
    // windows on an auto-hidden taskbar never trigger false hides.
    let taskbar_inset = (work_bounds.left - monitor_bounds.left).max(0)
        + (work_bounds.top - monitor_bounds.top).max(0)
        + (monitor_bounds.right - work_bounds.right).max(0)
        + (monitor_bounds.bottom - work_bounds.bottom).max(0);

    notify_state == ShellNotifyState::Busy && taskbar_inset >= 8
}

/// Top screen-bezel height (logical px) that deliberately wakes the island when dodged/tucked.
const BEZEL_WAKE_Y: f32 = 4.0;
/// Half-width of the centered top-bezel wake zone (272 logical px total).
const BEZEL_WAKE_HALF_W: f32 = 136.0;
/// Vertical cursor band (`y <= 68`) where Smart Dodge retracts the pill to reveal browser tabs.
const DODGE_ENTER_Y: f32 = 68.0;
/// Vertical hysteresis exit threshold (`y <= 78`) while already dodged to prevent edge flicker.
const DODGE_EXIT_Y: f32 = 78.0;
/// Fixed minimum dodge-zone half-width so tucking the pill to 96px never causes horizontal flicker.
const DODGE_MIN_HALF_W: f32 = 186.0;
/// Dwell time on the 4px top bezel before expanding when dodged/tucked (snappy yet accidental-proof).
const BEZEL_DWELL_MS: u32 = 100;
/// Dwell time on the compact pill before hover-expanding when tab protection is enabled.
const PILL_DWELL_MS: u32 = 160;

/// Computes the physical X coordinate of the fixed transparent overlay window on `monitor_left`
/// for the requested horizontal anchor (`Left`, `Center`, or `Right`).
const fn compute_anchored_window_x(
    monitor_left: i32,
    monitor_width: i32,
    phys_w: i32,
    anchor: IslandAnchor,
) -> i32 {
    match anchor {
        IslandAnchor::Left => monitor_left,
        IslandAnchor::Center => monitor_left + (monitor_width - phys_w) / 2,
        IslandAnchor::Right => {
            let offset = monitor_width - phys_w;
            if offset > 0 {
                monitor_left + offset
            } else {
                monitor_left
            }
        }
    }
}

/// Computes the physical horizontal `[pill_left, pill_right]` span of the compact pill on screen
/// so Smart Dodge and Auto-Tuck only activate when a top-snapped window actually overlaps it.
const fn compute_anchored_pill_band(
    monitor_left: i32,
    monitor_right: i32,
    pill_width_px: i32,
    margin_px: i32,
    anchor: IslandAnchor,
) -> (i32, i32) {
    match anchor {
        IslandAnchor::Left => (
            monitor_left + margin_px,
            monitor_left + margin_px + pill_width_px,
        ),
        IslandAnchor::Center => {
            let center = (monitor_left + monitor_right) / 2;
            let half = pill_width_px / 2;
            (center - half, center + half)
        }
        IslandAnchor::Right => (
            monitor_right - margin_px - pill_width_px,
            monitor_right - margin_px,
        ),
    }
}

/// Maps a logical interaction band of width `span_w` onto the 840px canvas for `anchor`.
fn anchored_x_range(anchor: IslandAnchor, span_w: f32) -> (f32, f32) {
    let clamped = span_w.clamp(0.0, CANVAS_WIDTH);
    match anchor {
        IslandAnchor::Left => (0.0, clamped),
        IslandAnchor::Center => {
            let half = clamped * 0.5;
            (
                (CANVAS_WIDTH * 0.5 - half).max(0.0),
                (CANVAS_WIDTH * 0.5 + half).min(CANVAS_WIDTH),
            )
        }
        IslandAnchor::Right => ((CANVAS_WIDTH - clamped).max(0.0), CANVAS_WIDTH),
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct CursorInput {
    cursor: Option<(f32, f32)>,
    hit_rect: HitRect,
    anchor: IslandAnchor,
    island_expanded: bool,
    want_typing: bool,
    lbutton_down: bool,
    alt_down: bool,
    protection: TabBarProtection,
    fg_overlaps_top: bool,
    fg_is_browser: bool,
    fg_is_explorer_or_desktop: bool,
    was_dodged: bool,
    was_hovering: bool,
    hover_dwell_ms: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct CursorDecision {
    dodged: bool,
    hover: bool,
    focus_mode: FocusMode,
    in_trigger_zone: bool,
}

/// Recognizes common Windows desktop web browsers whose tab strips occupy the top bezel.
fn is_known_browser_exe(exe_name_lower: &str) -> bool {
    matches!(
        exe_name_lower,
        "chrome.exe"
            | "msedge.exe"
            | "brave.exe"
            | "firefox.exe"
            | "opera.exe"
            | "opera_gx.exe"
            | "vivaldi.exe"
            | "arc.exe"
            | "zen.exe"
            | "chromium.exe"
            | "waterfox.exe"
            | "librewolf.exe"
            | "floorp.exe"
            | "thorium.exe"
            | "comet.exe"
            | "dia.exe"
            | "sidekick.exe"
            | "maxthon.exe"
            | "browser.exe"
    )
}

/// Identifies Windows Explorer or Desktop windows so file drag-and-drop onto the Shelf gets a
/// generous top capture band while browser tab reordering never hijacks the mouse.
fn is_explorer_or_desktop_window(class_name: &str, exe_name_lower: &str) -> bool {
    is_desktop_shell_class(class_name)
        || matches!(class_name, "CabinetWClass" | "ExploreWClass")
        || exe_name_lower == "explorer.exe"
}

/// Returns true when the foreground window on the island's monitor either is maximized or sits
/// flush against the top edge overlapping the horizontal span of the top-center pill.
fn window_overlaps_top_pill_band(
    fg_bounds: Bounds,
    monitor_bounds: Bounds,
    is_zoomed: bool,
    pill_left: i32,
    pill_right: i32,
) -> bool {
    if is_zoomed {
        return true;
    }
    fg_bounds.top <= monitor_bounds.top + 16
        && fg_bounds.bottom > monitor_bounds.top + 24
        && fg_bounds.left < pill_right
        && fg_bounds.right > pill_left
}

/// Pure, flicker-free cursor/dodge/hover state machine for Browser Tab Bar Protection.
fn evaluate_cursor_interaction(input: CursorInput) -> CursorDecision {
    let (bezel_min_x, bezel_max_x) = anchored_x_range(input.anchor, BEZEL_WAKE_HALF_W * 2.0);
    let in_bezel_wake = input.cursor.is_some_and(|(cx, cy)| {
        (0.0..=BEZEL_WAKE_Y).contains(&cy) && (bezel_min_x..=bezel_max_x).contains(&cx)
    });

    // Only widen File Shelf drag capture when dragging from File Explorer / Desktop; for browsers
    // and other apps, require pushing flush against the top 6px bezel so tab reordering never pops the island.
    let (explorer_drag_min_x, explorer_drag_max_x) = anchored_x_range(input.anchor, 420.0);
    let (other_drag_min_x, other_drag_max_x) = anchored_x_range(input.anchor, 280.0);
    let drag_over_bezel = input.lbutton_down
        && input.cursor.is_some_and(|(cx, cy)| {
            if input.fg_is_explorer_or_desktop {
                (0.0..=44.0).contains(&cy)
                    && (explorer_drag_min_x..=explorer_drag_max_x).contains(&cx)
            } else {
                (0.0..=6.0).contains(&cy) && (other_drag_min_x..=other_drag_max_x).contains(&cx)
            }
        });

    let in_hit_rect = drag_over_bezel
        || input
            .cursor
            .is_some_and(|(cx, cy)| input.hit_rect.contains_with_margin(cx, cy, 6.0));

    // 1. Active expanded panel or explicit typing focus: never dodge away mid-interaction.
    if input.want_typing || input.island_expanded {
        let focus_mode = if input.want_typing {
            FocusMode::ExplicitTyping
        } else if in_hit_rect {
            FocusMode::NonActivatingInteractive
        } else {
            FocusMode::Passthrough
        };
        return CursorDecision {
            dodged: false,
            hover: in_hit_rect,
            focus_mode,
            in_trigger_zone: in_hit_rect,
        };
    }

    // 2. Always-available Hold-Alt instant ghost click-through (works in every mode, including Off).
    if input.alt_down {
        return CursorDecision {
            dodged: true,
            hover: false,
            focus_mode: FocusMode::Passthrough,
            in_trigger_zone: false,
        };
    }

    // 3. Bridge the brief IPC window between emitting `cursor-hover = true` and React reporting
    //    `island_expanded = true` so moving downward off the 4px top bezel never re-dodges mid-open.
    if input.was_hovering && (in_hit_rect || in_bezel_wake) {
        return CursorDecision {
            dodged: false,
            hover: true,
            focus_mode: FocusMode::NonActivatingInteractive,
            in_trigger_zone: true,
        };
    }

    // 4. Collapsed pill behavior per configured `TabBarProtection` mode.
    match input.protection {
        TabBarProtection::SmartDodge if input.fg_overlaps_top => {
            if drag_over_bezel || in_bezel_wake {
                let hover = drag_over_bezel || input.hover_dwell_ms >= BEZEL_DWELL_MS;
                return CursorDecision {
                    dodged: false,
                    hover,
                    focus_mode: FocusMode::NonActivatingInteractive,
                    in_trigger_zone: true,
                };
            }

            let dodge_span_w = ((input.hit_rect.width * 0.5 + 36.0).max(DODGE_MIN_HALF_W)) * 2.0;
            let (dodge_min_x, dodge_max_x) = anchored_x_range(input.anchor, dodge_span_w);
            let dodge_max_y = if input.was_dodged {
                DODGE_EXIT_Y
            } else {
                DODGE_ENTER_Y
            };
            let in_dodge_zone = input.cursor.is_some_and(|(cx, cy)| {
                cy > BEZEL_WAKE_Y && cy <= dodge_max_y && (dodge_min_x..=dodge_max_x).contains(&cx)
            });

            CursorDecision {
                dodged: in_dodge_zone,
                hover: false,
                focus_mode: FocusMode::Passthrough,
                in_trigger_zone: false,
            }
        }
        TabBarProtection::AutoTuckBrowsers if input.fg_overlaps_top && input.fg_is_browser => {
            if drag_over_bezel || in_bezel_wake {
                let hover = drag_over_bezel || input.hover_dwell_ms >= BEZEL_DWELL_MS;
                CursorDecision {
                    dodged: false,
                    hover,
                    focus_mode: FocusMode::NonActivatingInteractive,
                    in_trigger_zone: true,
                }
            } else {
                CursorDecision {
                    dodged: true,
                    hover: false,
                    focus_mode: FocusMode::Passthrough,
                    in_trigger_zone: false,
                }
            }
        }
        _ => {
            let dwell_needed = if input.protection == TabBarProtection::Off {
                0
            } else {
                PILL_DWELL_MS
            };
            let hover = drag_over_bezel || (in_hit_rect && input.hover_dwell_ms >= dwell_needed);
            let focus_mode = if in_hit_rect {
                FocusMode::NonActivatingInteractive
            } else {
                FocusMode::Passthrough
            };
            CursorDecision {
                dodged: false,
                hover,
                focus_mode,
                in_trigger_zone: in_hit_rect,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MON_1080P: Bounds = Bounds {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1080,
    };
    const WORK_NORMAL_TASKBAR: Bounds = Bounds {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1032,
    };
    const WORK_AUTOHIDE_TASKBAR: Bounds = Bounds {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1078,
    };

    #[test]
    fn desktop_and_shell_windows_never_trigger_fullscreen_hide_even_on_quns_busy() {
        for cls in [
            "Progman",
            "WorkerW",
            "Shell_TrayWnd",
            "Windows.UI.Core.CoreWindow",
            "",
        ] {
            assert!(
                !is_genuine_fullscreen_window(
                    cls,
                    MON_1080P,
                    MON_1080P,
                    WORK_NORMAL_TASKBAR,
                    false,
                    ShellNotifyState::Busy,
                ),
                "shell class {cls:?} must never hide the island"
            );
        }
    }

    #[test]
    fn maximized_app_never_hides_with_normal_or_autohide_taskbar() {
        assert!(!is_genuine_fullscreen_window(
            "Chrome_WidgetWin_1",
            WORK_NORMAL_TASKBAR,
            MON_1080P,
            WORK_NORMAL_TASKBAR,
            true,
            ShellNotifyState::Busy,
        ));
        assert!(!is_genuine_fullscreen_window(
            "Chrome_WidgetWin_1",
            MON_1080P,
            MON_1080P,
            WORK_AUTOHIDE_TASKBAR,
            true,
            ShellNotifyState::Busy,
        ));
    }

    #[test]
    fn borderless_f11_video_d3d_and_uwp_fullscreen_apps_hide_cleanly() {
        // F11 browser / YouTube fullscreen / borderless game (no caption)
        assert!(is_genuine_fullscreen_window(
            "Chrome_WidgetWin_1",
            MON_1080P,
            MON_1080P,
            WORK_AUTOHIDE_TASKBAR,
            false,
            ShellNotifyState::Normal,
        ));
        // Exclusive Direct3D game
        assert!(is_genuine_fullscreen_window(
            "UnrealWindow",
            MON_1080P,
            MON_1080P,
            WORK_NORMAL_TASKBAR,
            true,
            ShellNotifyState::ExclusiveD3dOrPresentation,
        ));
        // UWP fullscreen video covering taskbar on standard desktop
        assert!(is_genuine_fullscreen_window(
            "ApplicationFrameWindow",
            MON_1080P,
            MON_1080P,
            WORK_NORMAL_TASKBAR,
            true,
            ShellNotifyState::Busy,
        ));
    }

    #[test]
    fn reserve_top_space_maximized_window_never_triggers_fullscreen_hide() {
        let work_reserved = Bounds {
            left: 0,
            top: 38,
            right: 1920,
            bottom: 1032,
        };
        assert!(!is_genuine_fullscreen_window(
            "Chrome_WidgetWin_1",
            work_reserved,
            MON_1080P,
            work_reserved,
            true,
            ShellNotifyState::Busy,
        ));
    }

    const COMPACT_HIT: HitRect = HitRect {
        x: (CANVAS_WIDTH - 304.0) * 0.5,
        y: 0.0,
        width: 304.0,
        height: 38.0,
    };

    const DODGED_HIT: HitRect = HitRect {
        x: (CANVAS_WIDTH - 102.0) * 0.5,
        y: 0.0,
        width: 102.0,
        height: 4.0,
    };

    fn base_cursor_input() -> CursorInput {
        CursorInput {
            cursor: Some((CANVAS_WIDTH * 0.5, 240.0)),
            hit_rect: COMPACT_HIT,
            anchor: IslandAnchor::Center,
            island_expanded: false,
            want_typing: false,
            lbutton_down: false,
            alt_down: false,
            protection: TabBarProtection::SmartDodge,
            fg_overlaps_top: true,
            fg_is_browser: true,
            fg_is_explorer_or_desktop: false,
            was_dodged: false,
            was_hovering: false,
            hover_dwell_ms: 0,
        }
    }

    #[test]
    fn smart_dodge_retracts_over_browser_tabs_and_wakes_on_top_bezel() {
        // Cursor down on webpage: compact pill stays visible and passive.
        let idle = evaluate_cursor_interaction(base_cursor_input());
        assert!(!idle.dodged);
        assert!(!idle.hover);
        assert_eq!(idle.focus_mode, FocusMode::Passthrough);

        // Cursor moves up into browser tab bar (y = 20): retracts & turns click-through immediately!
        let over_tabs = evaluate_cursor_interaction(CursorInput {
            cursor: Some((CANVAS_WIDTH * 0.5, 20.0)),
            ..base_cursor_input()
        });
        assert!(over_tabs.dodged);
        assert!(!over_tabs.hover);
        assert_eq!(over_tabs.focus_mode, FocusMode::Passthrough);

        // Hysteresis keeps dodged at y = 74 while already dodged, and never oscillates when hit_rect shrinks.
        let stable_dodged = evaluate_cursor_interaction(CursorInput {
            cursor: Some((CANVAS_WIDTH * 0.5 + 120.0, 20.0)),
            hit_rect: DODGED_HIT,
            was_dodged: true,
            ..base_cursor_input()
        });
        assert!(stable_dodged.dodged);
        assert_eq!(stable_dodged.focus_mode, FocusMode::Passthrough);

        let hysteresis = evaluate_cursor_interaction(CursorInput {
            cursor: Some((CANVAS_WIDTH * 0.5, 74.0)),
            hit_rect: DODGED_HIT,
            was_dodged: true,
            ..base_cursor_input()
        });
        assert!(hysteresis.dodged);

        // Pushing cursor to the top 4px bezel wakes the island; dwelling 120ms opens it.
        let bezel_touch = evaluate_cursor_interaction(CursorInput {
            cursor: Some((CANVAS_WIDTH * 0.5, 2.0)),
            hit_rect: DODGED_HIT,
            was_dodged: true,
            hover_dwell_ms: 25,
            ..base_cursor_input()
        });
        assert!(!bezel_touch.dodged);
        assert!(bezel_touch.in_trigger_zone);
        assert!(!bezel_touch.hover);

        let bezel_open = evaluate_cursor_interaction(CursorInput {
            cursor: Some((CANVAS_WIDTH * 0.5, 2.0)),
            hit_rect: DODGED_HIT,
            was_dodged: true,
            hover_dwell_ms: 120,
            ..base_cursor_input()
        });
        assert!(!bezel_open.dodged);
        assert!(bezel_open.hover);
        assert_eq!(bezel_open.focus_mode, FocusMode::NonActivatingInteractive);

        // Once hovering/opening, moving downward into the panel at y = 25 does NOT re-dodge.
        let moving_into_panel = evaluate_cursor_interaction(CursorInput {
            cursor: Some((CANVAS_WIDTH * 0.5, 25.0)),
            was_hovering: true,
            ..base_cursor_input()
        });
        assert!(!moving_into_panel.dodged);
        assert!(moving_into_panel.hover);
        assert_eq!(
            moving_into_panel.focus_mode,
            FocusMode::NonActivatingInteractive
        );
    }

    #[test]
    fn auto_tuck_browsers_tucks_on_browsers_and_stays_normal_on_other_apps() {
        assert!(is_known_browser_exe("chrome.exe"));
        assert!(is_known_browser_exe("msedge.exe"));
        assert!(is_known_browser_exe("brave.exe"));
        assert!(is_known_browser_exe("firefox.exe"));
        assert!(is_known_browser_exe("zen.exe"));
        assert!(!is_known_browser_exe("code.exe"));

        // Maximized browser focused, cursor anywhere on page -> stays tucked as 4px sliver.
        let on_browser = evaluate_cursor_interaction(CursorInput {
            protection: TabBarProtection::AutoTuckBrowsers,
            cursor: Some((CANVAS_WIDTH * 0.5, 360.0)),
            fg_is_browser: true,
            fg_overlaps_top: true,
            ..base_cursor_input()
        });
        assert!(on_browser.dodged);
        assert!(!on_browser.hover);
        assert_eq!(on_browser.focus_mode, FocusMode::Passthrough);

        // Non-browser app focused -> compact pill displays normally.
        let on_editor = evaluate_cursor_interaction(CursorInput {
            protection: TabBarProtection::AutoTuckBrowsers,
            cursor: Some((CANVAS_WIDTH * 0.5, 360.0)),
            fg_is_browser: false,
            fg_overlaps_top: true,
            ..base_cursor_input()
        });
        assert!(!on_editor.dodged);
    }

    #[test]
    fn browser_tab_drag_never_hijacks_mouse_while_explorer_drag_opens_shelf() {
        // Dragging a browser tab at y = 22px across center must NOT hijack the mouse.
        let browser_tab_drag = evaluate_cursor_interaction(CursorInput {
            cursor: Some((CANVAS_WIDTH * 0.5, 22.0)),
            lbutton_down: true,
            fg_is_browser: true,
            fg_is_explorer_or_desktop: false,
            ..base_cursor_input()
        });
        assert!(browser_tab_drag.dodged);
        assert!(!browser_tab_drag.hover);
        assert_eq!(browser_tab_drag.focus_mode, FocusMode::Passthrough);

        // Dragging a file from File Explorer onto the top bezel at y = 22px opens File Shelf!
        let explorer_file_drag = evaluate_cursor_interaction(CursorInput {
            cursor: Some((CANVAS_WIDTH * 0.5, 22.0)),
            lbutton_down: true,
            fg_is_browser: false,
            fg_is_explorer_or_desktop: true,
            ..base_cursor_input()
        });
        assert!(!explorer_file_drag.dodged);
        assert!(explorer_file_drag.hover);
        assert_eq!(
            explorer_file_drag.focus_mode,
            FocusMode::NonActivatingInteractive
        );
    }

    #[test]
    fn alt_key_grants_instant_click_through_without_blocking_command_bar() {
        let alt_ghost = evaluate_cursor_interaction(CursorInput {
            protection: TabBarProtection::Off,
            cursor: Some((CANVAS_WIDTH * 0.5, 18.0)),
            alt_down: true,
            ..base_cursor_input()
        });
        assert!(alt_ghost.dodged);
        assert!(!alt_ghost.hover);
        assert_eq!(alt_ghost.focus_mode, FocusMode::Passthrough);

        // Command Bar (`Alt+Space`) sets `want_typing = true` and must never dodge away.
        let typing_active = evaluate_cursor_interaction(CursorInput {
            protection: TabBarProtection::SmartDodge,
            alt_down: true,
            want_typing: true,
            island_expanded: true,
            ..base_cursor_input()
        });
        assert!(!typing_active.dodged);
        assert_eq!(typing_active.focus_mode, FocusMode::ExplicitTyping);
    }

    #[test]
    fn window_overlap_detects_maximized_and_top_snapped_windows_only() {
        let pill_left = 800;
        let pill_right = 1120;

        // Maximized window always overlaps top band.
        assert!(window_overlaps_top_pill_band(
            WORK_NORMAL_TASKBAR,
            MON_1080P,
            true,
            pill_left,
            pill_right,
        ));
        // Top-snapped half-screen window overlapping center pill.
        assert!(window_overlaps_top_pill_band(
            Bounds {
                left: 0,
                top: 0,
                right: 960,
                bottom: 1032
            },
            MON_1080P,
            false,
            pill_left,
            pill_right,
        ));
        // Floating window lower on screen does NOT overlap top pill.
        assert!(!window_overlaps_top_pill_band(
            Bounds {
                left: 400,
                top: 120,
                right: 1500,
                bottom: 900
            },
            MON_1080P,
            false,
            pill_left,
            pill_right,
        ));
        // Narrow left-edge window that stops before pill_left does NOT overlap.
        assert!(!window_overlaps_top_pill_band(
            Bounds {
                left: 0,
                top: 0,
                right: 600,
                bottom: 1032
            },
            MON_1080P,
            false,
            pill_left,
            pill_right,
        ));
    }

    #[test]
    fn anchored_window_x_and_pill_band_cover_left_center_right_including_negative_monitors() {
        // Primary 1920px monitor with 840px physical overlay canvas
        assert_eq!(
            compute_anchored_window_x(0, 1920, 840, IslandAnchor::Left),
            0
        );
        assert_eq!(
            compute_anchored_window_x(0, 1920, 840, IslandAnchor::Center),
            540
        );
        assert_eq!(
            compute_anchored_window_x(0, 1920, 840, IslandAnchor::Right),
            1080
        );

        // Secondary monitor positioned to the left of primary (`left = -2560`, width = 2560)
        assert_eq!(
            compute_anchored_window_x(-2560, 2560, 1050, IslandAnchor::Left),
            -2560
        );
        assert_eq!(
            compute_anchored_window_x(-2560, 2560, 1050, IslandAnchor::Center),
            -1805
        );
        assert_eq!(
            compute_anchored_window_x(-2560, 2560, 1050, IslandAnchor::Right),
            -1050
        );

        // Anchored physical pill band for top-edge overlap detection
        assert_eq!(
            compute_anchored_pill_band(0, 1920, 300, 16, IslandAnchor::Left),
            (16, 316)
        );
        assert_eq!(
            compute_anchored_pill_band(0, 1920, 300, 16, IslandAnchor::Center),
            (810, 1110)
        );
        assert_eq!(
            compute_anchored_pill_band(0, 1920, 300, 16, IslandAnchor::Right),
            (1604, 1904)
        );
    }

    #[test]
    fn smart_dodge_and_bezel_wake_respect_left_and_right_anchors() {
        let left_hit = HitRect {
            x: 16.0,
            y: 0.0,
            width: 304.0,
            height: 38.0,
        };
        let left_dodge = evaluate_cursor_interaction(CursorInput {
            cursor: Some((120.0, 22.0)),
            hit_rect: left_hit,
            anchor: IslandAnchor::Left,
            ..base_cursor_input()
        });
        assert!(left_dodge.dodged);
        assert_eq!(left_dodge.focus_mode, FocusMode::Passthrough);

        let left_wake = evaluate_cursor_interaction(CursorInput {
            cursor: Some((40.0, 2.0)),
            hit_rect: left_hit,
            anchor: IslandAnchor::Left,
            was_dodged: true,
            hover_dwell_ms: 120,
            ..base_cursor_input()
        });
        assert!(!left_wake.dodged);
        assert!(left_wake.hover);

        let right_hit = HitRect {
            x: CANVAS_WIDTH - 304.0 - 16.0,
            y: 0.0,
            width: 304.0,
            height: 38.0,
        };
        let right_wake = evaluate_cursor_interaction(CursorInput {
            cursor: Some((CANVAS_WIDTH - 40.0, 2.0)),
            hit_rect: right_hit,
            anchor: IslandAnchor::Right,
            was_dodged: true,
            hover_dwell_ms: 120,
            ..base_cursor_input()
        });
        assert!(!right_wake.dodged);
        assert!(right_wake.hover);
    }
}
