//! Win32/DWM borderless top-center overlay controller, 3-state non-focus-stealing machine,
//! global cursor hit-testing, multi-monitor positioning, and fullscreen auto-hide.

use std::sync::atomic::{AtomicBool, AtomicIsize};
use std::sync::{Arc, Mutex};

use island_core::{HitRect, MonitorDescriptor};
use tauri::{AppHandle, WebviewWindow};
use tokio_util::sync::CancellationToken;

/// Logical width of the fixed transparent overlay canvas (logical pixels).
pub const CANVAS_WIDTH: f32 = 840.0;
/// Logical height of the fixed transparent overlay canvas (logical pixels).
pub const CANVAS_HEIGHT: f32 = 460.0;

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
    pub preferred_monitor: Option<String>,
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
                height: 38.0,
            },
            typing_focus: false,
            auto_hide_fullscreen: true,
            preferred_monitor: None,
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

/// Applies initial Win32/DWM borderless hardening and spawns the background cursor/focus monitor.
pub fn init_overlay(
    app: AppHandle,
    window: &WebviewWindow,
    shared: SharedOverlayState,
    last_external_hwnd: Arc<AtomicIsize>,
    island_hidden: Arc<AtomicBool>,
    cancel: CancellationToken,
) {
    #[cfg(windows)]
    {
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
                    island_hidden,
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
            island_hidden,
            cancel,
        );
    }
}

#[cfg(windows)]
mod win32 {
    use std::ffi::c_void;
    use std::mem::{size_of, size_of_val};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
    use std::time::{Duration, Instant};

    use island_core::MonitorDescriptor;
    use tauri::{AppHandle, Emitter};
    use tokio_util::sync::CancellationToken;
    use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT};
    use windows::Win32::Graphics::Dwm::{
        DWMNCRP_DISABLED, DWMWA_BORDER_COLOR, DWMWA_CLOAKED, DWMWA_COLOR_NONE,
        DWMWA_EXTENDED_FRAME_BOUNDS, DWMWA_NCRENDERING_POLICY, DWMWA_WINDOW_CORNER_PREFERENCE,
        DWMWCP_DONOTROUND, DwmGetWindowAttribute, DwmSetWindowAttribute,
    };
    use windows::Win32::Graphics::Gdi::{
        EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITOR_DEFAULTTONEAREST,
        MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MONITORINFOEXW, MonitorFromPoint, MonitorFromWindow,
    };
    use windows::Win32::System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize};
    use windows::Win32::UI::HiDpi::GetDpiForWindow;
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON};
    use windows::Win32::UI::Shell::{
        QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN,
        SHQueryUserNotificationState,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GW_HWNDPREV, GWL_EXSTYLE, GWL_STYLE, GetClassNameW, GetCursorPos, GetDesktopWindow,
        GetForegroundWindow, GetShellWindow, GetWindow, GetWindowLongPtrW, GetWindowRect,
        HWND_TOPMOST, IsIconic, IsWindow, IsWindowVisible, SW_HIDE, SW_SHOWNOACTIVATE,
        SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW,
        SetForegroundWindow, SetWindowLongPtrW, SetWindowPos, ShowWindow, WS_BORDER, WS_CAPTION,
        WS_DLGFRAME, WS_EX_APPWINDOW, WS_EX_CLIENTEDGE, WS_EX_DLGMODALFRAME, WS_EX_LAYERED,
        WS_EX_NOACTIVATE, WS_EX_STATICEDGE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT,
        WS_EX_WINDOWEDGE, WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_POPUP, WS_SYSMENU, WS_THICKFRAME,
    };
    use windows::core::BOOL;

    use super::{
        Bounds, CANVAS_HEIGHT, CANVAS_WIDTH, FocusMode, SharedOverlayState, ShellNotifyState,
        is_desktop_shell_class, is_genuine_fullscreen_window,
    };

    const MONITORINFOF_PRIMARY_FLAG: u32 = 1;
    /// Consecutive positive fullscreen polls required before hiding (prevents transient flicker).
    const FULLSCREEN_CONFIRM_THRESHOLD: u8 = 2;
    const FULLSCREEN_POLL_INTERVAL: Duration = Duration::from_millis(600);

    struct MonitorEntry {
        descriptor: MonitorDescriptor,
        rect: RECT,
    }

    /// Gently hints Windows to trim unused Rust heap pages when entering fullscreen/stealth sleep.
    pub fn trim_working_set() {
        // SAFETY: Passing `usize::MAX` for min/max is the documented Win32 working-set trim signal
        // on our own current process pseudo-handle.
        unsafe {
            let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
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
        let preferred_monitor = shared
            .lock()
            .ok()
            .and_then(|guard| guard.preferred_monitor.clone());

        strip_frame_styles(hwnd);
        disable_dwm_decorations(hwnd);
        apply_focus_mode(hwnd, FocusMode::Passthrough);
        position_top_center(hwnd, preferred_monitor.as_deref());
    }

    pub fn spawn_overlay_worker(
        app: AppHandle,
        hwnd_raw: isize,
        shared: SharedOverlayState,
        last_external_hwnd: Arc<AtomicIsize>,
        island_hidden: Arc<AtomicBool>,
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
                    &island_hidden,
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
        island_hidden: &AtomicBool,
        cancel: &CancellationToken,
    ) {
        let mut focus_mode = FocusMode::Passthrough;
        let mut last_hover = false;
        let mut hidden_for_fullscreen = false;
        let mut fullscreen_confirm_count: u8 = 0;
        let mut last_external_hwnd: Option<HWND> = None;
        let mut last_fullscreen_check = Instant::now();
        let mut last_style_check = Instant::now();
        let mut cached_monitor_rect: Option<RECT> = None;
        let mut cached_monitor_pref: Option<String> = None;
        let mut last_monitor_refresh = Instant::now();

        while !cancel.is_cancelled() {
            // 1. Read shared overlay configuration quickly without holding the lock across Win32 waits.
            let (
                hit_rect,
                want_typing,
                auto_hide,
                preferred_monitor,
                position_dirty,
                capture_suspended,
            ) = if let Ok(mut guard) = shared.lock() {
                let dirty = guard.position_dirty;
                guard.position_dirty = false;
                (
                    guard.hit_rect,
                    guard.typing_focus,
                    guard.auto_hide_fullscreen,
                    guard.preferred_monitor.clone(),
                    dirty,
                    guard.capture_suspended,
                )
            } else {
                std::thread::sleep(Duration::from_millis(80));
                continue;
            };

            if capture_suspended {
                std::thread::sleep(Duration::from_millis(80));
                continue;
            }

            // 2. Periodically re-verify borderless styles, cached monitor placement, and desktop Z-order
            //    (recovers cleanly if `Win+D` / Show Desktop or a shell flyout bumps our overlay).
            if position_dirty || last_style_check.elapsed() >= Duration::from_millis(2500) {
                if strip_frame_styles(hwnd) {
                    disable_dwm_decorations(hwnd);
                }
                let refresh_monitor = position_dirty
                    || cached_monitor_rect.is_none()
                    || cached_monitor_pref != preferred_monitor
                    || last_monitor_refresh.elapsed() >= Duration::from_secs(6);
                if refresh_monitor {
                    cached_monitor_rect = Some(resolve_monitor_rect(preferred_monitor.as_deref()));
                    cached_monitor_pref.clone_from(&preferred_monitor);
                    last_monitor_refresh = Instant::now();
                }
                if let Some(target_rect) = cached_monitor_rect {
                    position_top_center_rect(hwnd, target_rect);
                }
                if !hidden_for_fullscreen && needs_desktop_visibility_recovery(hwnd) {
                    set_overlay_visibility_on_ui_thread(app, hwnd, true);
                }
                last_style_check = Instant::now();
            }

            // 3. Track the last active external foreground window for ExplicitTyping & zero-focus paste.
            // SAFETY: `GetForegroundWindow` is a thread-safe Win32 query returning the current foreground HWND.
            let fg = unsafe { GetForegroundWindow() };
            if !fg.0.is_null() && fg != hwnd {
                last_external_hwnd = Some(fg);
                shared_last_ext.store(fg.0 as isize, Ordering::Release);
            }

            // 4. Verified, debounced same-monitor fullscreen auto-hide check.
            //    Never triggers on Desktop (`Progman`/`WorkerW`), shell overlays, other monitors,
            //    normal maximized windows, or while the user is actively interacting with the island.
            if last_fullscreen_check.elapsed() >= FULLSCREEN_POLL_INTERVAL {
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
                    island_hidden.store(should_hide, Ordering::Release);
                    set_overlay_visibility_on_ui_thread(app, hwnd, !should_hide);
                    let _ = app.emit("island://fullscreen-hidden", should_hide);
                    if should_hide {
                        trim_working_set();
                    }
                }
                last_fullscreen_check = Instant::now();
            }

            if hidden_for_fullscreen {
                std::thread::sleep(Duration::from_millis(200));
                continue;
            }

            // 5. Global cursor hit-testing against live logical pill/panel bounds.
            // Also widen the top-center capture zone while left mouse button is held so dragging
            // files from Explorer onto the top bezel exits Passthrough and triggers native DragDrop.
            let cursor_pos = cursor_in_logical_canvas(hwnd);
            let lbutton_down = is_left_mouse_down();
            let drag_over_bezel = lbutton_down
                && cursor_pos.is_some_and(|(cx, cy)| {
                    (0.0..=56.0).contains(&cy)
                        && ((CANVAS_WIDTH - 420.0) * 0.5..=(CANVAS_WIDTH + 420.0) * 0.5)
                            .contains(&cx)
                });
            let cursor_over = drag_over_bezel
                || cursor_pos.is_some_and(|(cx, cy)| hit_rect.contains_with_margin(cx, cy, 6.0));
            let near_top_bezel = cursor_pos.is_some_and(|(_, cy)| cy <= 180.0);

            if cursor_over != last_hover {
                last_hover = cursor_over;
                let _ = app.emit("island://cursor-hover", cursor_over);
            }

            // 6. Advance 3-state Focus Machine.
            let desired_mode = if want_typing {
                FocusMode::ExplicitTyping
            } else if cursor_over {
                FocusMode::NonActivatingInteractive
            } else {
                FocusMode::Passthrough
            };

            if desired_mode != focus_mode {
                let was_typing = focus_mode == FocusMode::ExplicitTyping;
                focus_mode = desired_mode;
                apply_focus_mode(hwnd, focus_mode);

                if focus_mode == FocusMode::ExplicitTyping {
                    // SAFETY: `hwnd` is valid; focusing our own window was explicitly requested by clicking a text field.
                    unsafe {
                        let _ = SetForegroundWindow(hwnd);
                    }
                } else if was_typing {
                    if let Some(prev) = last_external_hwnd {
                        // SAFETY: Verify `prev` is still a live window before restoring focus.
                        unsafe {
                            if IsWindow(Some(prev)).as_bool() {
                                let _ = SetForegroundWindow(prev);
                            }
                        }
                    }
                }
            }

            // Proximity-adaptive polling:
            // - 40 Hz (25 ms) while hovering, typing, or near the top bezel
            // - 10 Hz (100 ms) when cursor is elsewhere on screen (cuts idle wakeups ~75%)
            let sleep_ms = if cursor_over || want_typing || near_top_bezel {
                25
            } else {
                100
            };
            std::thread::sleep(Duration::from_millis(sleep_ms));
        }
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

    fn position_top_center(hwnd: HWND, preferred_monitor: Option<&str>) {
        position_top_center_rect(hwnd, resolve_monitor_rect(preferred_monitor));
    }

    fn position_top_center_rect(hwnd: HWND, target_rect: RECT) {
        let monitor_width = target_rect.right - target_rect.left;
        let scale = dpi_scale(hwnd);
        let phys_w = (CANVAS_WIDTH * scale).round() as i32;
        let phys_h = (CANVAS_HEIGHT * scale).round() as i32;

        // Flush with top edge of the monitor (`y = 0`) so concave shoulder fillets merge seamlessly.
        let target_x = target_rect.left + (monitor_width - phys_w) / 2;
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
            Ok(state)
                if state == QUNS_RUNNING_D3D_FULL_SCREEN || state == QUNS_PRESENTATION_MODE =>
            {
                ShellNotifyState::ExclusiveD3dOrPresentation
            }
            Ok(state) if state == QUNS_BUSY => ShellNotifyState::Busy,
            _ => ShellNotifyState::Normal,
        }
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
}
