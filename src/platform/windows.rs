//! Win32 window controller:
//! - Frameless always-on-top (`HWND_TOPMOST`) overlay
//! - Hidden from taskbar and Alt+Tab (`WS_EX_TOOLWINDOW`, removing `WS_EX_APPWINDOW`)
//! - Non-activating (`WS_EX_NOACTIVATE`) so clicking media buttons never steals active focus
//! - DPI-aware horizontal centering at the top of the primary monitor (`y = 8px`)
//! - Dynamic click-through (`WS_EX_TRANSPARENT | WS_EX_LAYERED`) outside the animated pill,
//!   paired with global `GetCursorPos` hit-testing so hover detection still fires when passthrough is on.

use std::ffi::c_void;
use std::mem::size_of;

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Dwm::{
    DWMNCRP_DISABLED, DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE, DWMWA_NCRENDERING_POLICY,
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND, DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromPoint,
};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    GWL_EXSTYLE, GWL_STYLE, GetCursorPos, GetWindowLongPtrW, GetWindowRect, HWND_TOPMOST,
    SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetWindowLongPtrW, SetWindowPos,
    WS_BORDER, WS_CAPTION, WS_DLGFRAME, WS_EX_APPWINDOW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_POPUP,
    WS_SYSMENU, WS_THICKFRAME,
};

use crate::spring::{CANVAS_HEIGHT, CANVAS_WIDTH, TOP_MARGIN_PX};

pub struct WindowController {
    hwnd: Option<HWND>,
    passthrough: bool,
    dwm_configured: bool,
}

impl WindowController {
    pub fn from_creation_context(cc: &eframe::CreationContext<'_>) -> Self {
        let hwnd = cc
            .window_handle()
            .ok()
            .and_then(|handle| match handle.as_raw() {
                RawWindowHandle::Win32(win32) => {
                    Some(HWND(win32.hwnd.get() as *mut c_void))
                }
                _ => None,
            });

        let mut controller = Self {
            hwnd,
            // Start in click-through mode so transparent space outside the pill never intercepts clicks.
            passthrough: true,
            dwm_configured: false,
        };

        controller.ensure_configured();
        controller
    }

    /// Idempotently enforces pure `WS_POPUP` borderless styling, Windows 11 DWM border/shadow
    /// suppression, `WS_EX_TOOLWINDOW`, `HWND_TOPMOST`, `WS_EX_NOACTIVATE`, passthrough state,
    /// and primary-monitor top-center (`y = 8px`) placement.
    ///
    /// Running a lightweight check each frame protects against `winit` resetting styles or
    /// default window position when it first shows the window after `AppCreator` finishes.
    pub fn ensure_configured(&mut self) {
        let Some(hwnd) = self.hwnd else {
            return;
        };

        let style_changed = self.sync_window_style(hwnd);
        self.sync_extended_styles(hwnd);
        if !self.dwm_configured || style_changed {
            self.disable_dwm_decorations(hwnd);
            self.dwm_configured = true;
        }
        self.sync_top_center_position(hwnd);
    }

    /// Toggles mouse click-through for the transparent overlay window.
    pub fn set_mouse_passthrough(&mut self, passthrough: bool) {
        if self.passthrough == passthrough {
            return;
        }
        self.passthrough = passthrough;
        if let Some(hwnd) = self.hwnd {
            self.sync_extended_styles(hwnd);
        }
    }

    /// Queries the global Win32 cursor position and converts it into logical canvas coordinates.
    /// Works reliably even while `WS_EX_TRANSPARENT` click-through is enabled.
    pub fn cursor_pos_in_canvas(
        &self,
        _ctx: &egui::Context,
        pixels_per_point: f32,
    ) -> Option<egui::Pos2> {
        let hwnd = self.hwnd?;
        unsafe {
            let mut cursor = POINT::default();
            GetCursorPos(&mut cursor).ok()?;

            let mut win_rect = RECT::default();
            GetWindowRect(hwnd, &mut win_rect).ok()?;

            let scale = if pixels_per_point.is_finite() && pixels_per_point > 0.0 {
                pixels_per_point
            } else {
                self.dpi_scale(hwnd)
            };

            let local_x = (cursor.x - win_rect.left) as f32 / scale;
            let local_y = (cursor.y - win_rect.top) as f32 / scale;
            Some(egui::pos2(local_x, local_y))
        }
    }

    /// Strips all standard Win32 non-client frame bits that `winit` leaves on undecorated
    /// windows so Windows 11 DWM never strokes a resize border or non-client frame around the
    /// transparent overlay canvas.
    fn sync_window_style(&self, hwnd: HWND) -> bool {
        // SAFETY: `hwnd` is a live Win32 window handle owned by this eframe viewport.
        unsafe {
            let current = GetWindowLongPtrW(hwnd, GWL_STYLE);
            let frame_bits = (WS_CAPTION.0
                | WS_THICKFRAME.0
                | WS_BORDER.0
                | WS_DLGFRAME.0
                | WS_SYSMENU.0
                | WS_MINIMIZEBOX.0
                | WS_MAXIMIZEBOX.0) as isize;
            let desired = (current & !frame_bits) | (WS_POPUP.0 as isize);

            if desired != current {
                SetWindowLongPtrW(hwnd, GWL_STYLE, desired);
                let _ = SetWindowPos(
                    hwnd,
                    Some(HWND_TOPMOST),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
                );
                true
            } else {
                false
            }
        }
    }

    /// Suppresses Windows 11 DWM 1px structural border, rounded-corner clipping, and default
    /// rectangular non-client drop shadow so only the custom-painted capsule is visible.
    fn disable_dwm_decorations(&self, hwnd: HWND) {
        let nc_policy = DWMNCRP_DISABLED;
        let corner_pref = DWMWCP_DONOTROUND;
        let border_color: u32 = DWMWA_COLOR_NONE;

        // SAFETY: Each `DwmSetWindowAttribute` call passes a valid stack-allocated attribute value
        // whose byte size matches the documented Win32 attribute type for `hwnd`.
        unsafe {
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_NCRENDERING_POLICY,
                (&raw const nc_policy).cast::<c_void>(),
                size_of::<u32>() as u32,
            );
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                (&raw const corner_pref).cast::<c_void>(),
                size_of::<u32>() as u32,
            );
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_BORDER_COLOR,
                (&raw const border_color).cast::<c_void>(),
                size_of::<u32>() as u32,
            );
        }
    }

    fn sync_extended_styles(&self, hwnd: HWND) {
        // SAFETY: `hwnd` is a live Win32 window handle owned by this eframe viewport.
        unsafe {
            let current = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            let mut desired = current;

            // Hide from taskbar & Alt+Tab, stay topmost, avoid stealing focus, and keep
            // WS_EX_LAYERED stable so toggling WS_EX_TRANSPARENT never triggers frame flashes.
            desired |=
                (WS_EX_TOOLWINDOW.0 | WS_EX_TOPMOST.0 | WS_EX_NOACTIVATE.0 | WS_EX_LAYERED.0)
                    as isize;
            desired &= !(WS_EX_APPWINDOW.0 as isize);

            let transparent_bit = WS_EX_TRANSPARENT.0 as isize;
            if self.passthrough {
                desired |= transparent_bit;
            } else {
                desired &= !transparent_bit;
            }

            if desired != current {
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, desired);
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
        }
    }

    fn sync_top_center_position(&self, hwnd: HWND) {
        unsafe {
            let monitor = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
            let mut info = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if !GetMonitorInfoW(monitor, &mut info).as_bool() {
                return;
            }

            let monitor_rect = info.rcMonitor;
            let monitor_width = monitor_rect.right - monitor_rect.left;
            let scale = self.dpi_scale(hwnd);
            let phys_w = (CANVAS_WIDTH * scale).round() as i32;
            let phys_h = (CANVAS_HEIGHT * scale).round() as i32;

            let target_x = monitor_rect.left + (monitor_width - phys_w) / 2;
            let target_y = monitor_rect.top + (TOP_MARGIN_PX * scale).round() as i32;

            let mut cur_rect = RECT::default();
            if GetWindowRect(hwnd, &mut cur_rect).is_ok()
                && cur_rect.left == target_x
                && cur_rect.top == target_y
                && (cur_rect.right - cur_rect.left) == phys_w
                && (cur_rect.bottom - cur_rect.top) == phys_h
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
                SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
        }
    }

    fn dpi_scale(&self, hwnd: HWND) -> f32 {
        unsafe {
            let dpi = GetDpiForWindow(hwnd);
            if dpi == 0 {
                1.0
            } else {
                dpi as f32 / 96.0
            }
        }
    }
}
