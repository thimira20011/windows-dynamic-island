//! Event-driven Win32 clipboard history listener (`WM_CLIPBOARDUPDATE` on `HWND_MESSAGE`),
//! zero-focus-stealing `SendInput(Ctrl+V)` paster, and 1-click Plain Text stripper.

use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{Arc, Mutex};

use island_core::IslandStore;
use tauri::AppHandle;
use tokio_util::sync::CancellationToken;

/// Suppresses self-recording when the island itself writes to the clipboard for pasting.
static IGNORE_NEXT_CLIP_EVENT: AtomicBool = AtomicBool::new(false);

/// Spawns a zero-idle-CPU Win32 message-only window subscribed to `WM_CLIPBOARDUPDATE`.
pub fn spawn_clipboard_listener(
    app: AppHandle,
    store: Arc<Mutex<IslandStore>>,
    cancel: CancellationToken,
) {
    #[cfg(windows)]
    win32::spawn(app, store, cancel);

    #[cfg(not(windows))]
    {
        let _ = (app, store, cancel);
    }
}

/// Copies `text` to the system clipboard and injects `Ctrl+V` into `target_hwnd` without stealing focus.
pub fn paste_text_without_stealing_focus(
    text: &str,
    last_external_hwnd: &AtomicIsize,
) -> Result<(), String> {
    #[cfg(windows)]
    {
        win32::paste_text(text, last_external_hwnd.load(Ordering::Acquire))
    }
    #[cfg(not(windows))]
    {
        let _ = (text, last_external_hwnd);
        Ok(())
    }
}

/// Replaces rich clipboard content (HTML/RTF) with pure unformatted plain Unicode text.
pub fn strip_clipboard_to_plain_text() -> Result<bool, String> {
    #[cfg(windows)]
    {
        win32::strip_to_plain_text()
    }
    #[cfg(not(windows))]
    {
        Ok(false)
    }
}

/// Writes plain Unicode text to the Windows clipboard (skipping self-recording if requested).
pub fn copy_text_to_clipboard(text: &str, record_in_history: bool) -> Result<(), String> {
    #[cfg(windows)]
    {
        win32::copy_text(text, record_in_history)
    }
    #[cfg(not(windows))]
    {
        let _ = (text, record_in_history);
        Ok(())
    }
}

/// Writes an annotated or cropped screenshot as both `CF_DIB` (32-bit BGRA) and `"PNG"` to clipboard.
pub fn copy_png_to_clipboard(
    png_bytes: &[u8],
    width: u32,
    height: u32,
    rgba: &[u8],
) -> Result<(), String> {
    #[cfg(windows)]
    {
        win32::copy_image_dib_and_png(png_bytes, width, height, rgba)
    }
    #[cfg(not(windows))]
    {
        let _ = (png_bytes, width, height, rgba);
        Ok(())
    }
}

#[cfg(windows)]
mod win32 {
    use std::ffi::c_void;
    use std::mem::size_of;
    use std::sync::atomic::Ordering;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use island_core::IslandStore;
    use tauri::{AppHandle, Emitter};
    use tokio_util::sync::CancellationToken;
    use windows::Win32::Foundation::{HANDLE, HGLOBAL, HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::Graphics::Gdi::{BI_RGB, BITMAPINFOHEADER};
    use windows::Win32::System::DataExchange::{
        AddClipboardFormatListener, CloseClipboard, EmptyClipboard, GetClipboardData,
        IsClipboardFormatAvailable, OpenClipboard, RegisterClipboardFormatW,
        RemoveClipboardFormatListener, SetClipboardData,
    };
    use windows::Win32::System::Memory::{
        GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock,
    };
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput, VIRTUAL_KEY,
        VK_CONTROL, VK_V,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW,
        HWND_MESSAGE, IsWindow, MSG, PostMessageW, RegisterClassW, SetForegroundWindow,
        TranslateMessage, WINDOW_EX_STYLE, WINDOW_STYLE, WM_CLIPBOARDUPDATE, WM_QUIT, WNDCLASSW,
    };
    use windows::core::PCWSTR;

    use super::IGNORE_NEXT_CLIP_EVENT;

    const CF_UNICODETEXT: u32 = 13;
    const CF_DIB: u32 = 8;
    const MAX_CLIP_CHARS: usize = 65_536;

    struct ClipboardGuard;

    impl Drop for ClipboardGuard {
        fn drop(&mut self) {
            // SAFETY: Paired with a successful `OpenClipboard` call on this thread.
            unsafe {
                let _ = CloseClipboard();
            }
        }
    }

    struct GlobalLockGuard(HGLOBAL);

    impl Drop for GlobalLockGuard {
        fn drop(&mut self) {
            // SAFETY: Paired with a successful `GlobalLock` on `self.0`.
            unsafe {
                let _ = GlobalUnlock(self.0);
            }
        }
    }

    struct ListenerContext {
        app: AppHandle,
        store: Arc<Mutex<IslandStore>>,
        exclude_fmt: u32,
        history_fmt: u32,
    }

    pub fn spawn(app: AppHandle, store: Arc<Mutex<IslandStore>>, cancel: CancellationToken) {
        let res = std::thread::Builder::new()
            .name("island-clipboard-win32".into())
            .spawn(move || run_message_loop(app, store, cancel));

        if let Err(err) = res {
            tracing::error!(error = %err, "failed to spawn clipboard listener thread");
        }
    }

    fn run_message_loop(app: AppHandle, store: Arc<Mutex<IslandStore>>, cancel: CancellationToken) {
        let class_name: Vec<u16> = "IslandClipboardSink\0".encode_utf16().collect();
        let wc = WNDCLASSW {
            lpfnWndProc: Some(clipboard_wnd_proc),
            lpszClassName: PCWSTR(class_name.as_ptr()),
            ..Default::default()
        };

        // SAFETY: Registering a simple message-only window class for `WM_CLIPBOARDUPDATE`.
        unsafe {
            let _ = RegisterClassW(&wc);
        }

        // SAFETY: Creating a hidden `HWND_MESSAGE` window that consumes zero visual resources.
        let Ok(hwnd) = (unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(class_name.as_ptr()),
                PCWSTR::null(),
                WINDOW_STYLE(0),
                0,
                0,
                0,
                0,
                Some(HWND_MESSAGE),
                None,
                None,
                None,
            )
        }) else {
            tracing::warn!("failed to create HWND_MESSAGE clipboard listener");
            return;
        };

        // SAFETY: `hwnd` is a valid message-only window owned by this thread.
        let subscribed = unsafe { AddClipboardFormatListener(hwnd) }.is_ok();
        if !subscribed {
            // SAFETY: Cleaning up unused `hwnd`.
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
            return;
        }

        let exclude_name: Vec<u16> = "ExcludeClipboardContentFromMonitorProcessing\0"
            .encode_utf16()
            .collect();
        let history_name: Vec<u16> = "CanIncludeInClipboardHistory\0".encode_utf16().collect();

        // SAFETY: `exclude_name` is null-terminated UTF-16.
        let exclude_fmt = unsafe { RegisterClipboardFormatW(PCWSTR(exclude_name.as_ptr())) };
        // SAFETY: `history_name` is null-terminated UTF-16.
        let history_fmt = unsafe { RegisterClipboardFormatW(PCWSTR(history_name.as_ptr())) };

        let ctx = ListenerContext {
            app,
            store,
            exclude_fmt,
            history_fmt,
        };

        // Wake the blocking `GetMessageW` loop cleanly on shutdown via CancellationToken.
        let hwnd_raw = hwnd.0 as isize;
        let _ = std::thread::Builder::new()
            .name("island-clipboard-shutdown".into())
            .spawn(move || {
                while !cancel.is_cancelled() {
                    std::thread::sleep(Duration::from_millis(250));
                }
                // SAFETY: Posting `WM_QUIT` wakes the clipboard message thread cleanly.
                unsafe {
                    let _ = PostMessageW(
                        Some(HWND(hwnd_raw as *mut c_void)),
                        WM_QUIT,
                        WPARAM(0),
                        LPARAM(0),
                    );
                }
            });

        let mut msg = MSG::default();
        // SAFETY: Standard blocking Win32 message loop; consumes 0% CPU between clipboard updates.
        while unsafe { GetMessageW(&mut msg, None, 0, 0) }.as_bool() {
            if msg.message == WM_CLIPBOARDUPDATE {
                handle_clipboard_update(&ctx);
            } else {
                // SAFETY: Standard message dispatch for our message-only window.
                unsafe {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        }

        // SAFETY: Unsubscribing and destroying our message-only window on exit.
        unsafe {
            let _ = RemoveClipboardFormatListener(hwnd);
            let _ = DestroyWindow(hwnd);
        }
    }

    unsafe extern "system" fn clipboard_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        // SAFETY: Standard default window procedure forwarding.
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    }

    fn handle_clipboard_update(ctx: &ListenerContext) {
        if IGNORE_NEXT_CLIP_EVENT.swap(false, Ordering::AcqRel) {
            return;
        }

        // Respect password-manager exclusion markers (1Password, Bitwarden, KeePass, Windows).
        if is_clipboard_excluded(ctx.exclude_fmt, ctx.history_fmt) {
            return;
        }

        let Some(text) = read_clipboard_unicode_text() else {
            return;
        };

        if let Ok(store) = ctx.store.lock()
            && let Ok(Some(item)) = store.record_clipboard_text(&text)
        {
            let _ = ctx.app.emit("island://clipboard-update", item);
        }
    }

    fn is_clipboard_excluded(exclude_fmt: u32, history_fmt: u32) -> bool {
        // SAFETY: Read-only Win32 clipboard format queries.
        unsafe {
            if exclude_fmt != 0 && IsClipboardFormatAvailable(exclude_fmt).is_ok() {
                return true;
            }
            if history_fmt != 0
                && IsClipboardFormatAvailable(history_fmt).is_ok()
                && OpenClipboard(None).is_ok()
            {
                let _guard = ClipboardGuard;
                if let Ok(handle) = GetClipboardData(history_fmt) {
                    let hglobal = HGLOBAL(handle.0);
                    if GlobalSize(hglobal) >= size_of::<u32>() {
                        let ptr = GlobalLock(hglobal);
                        if !ptr.is_null() {
                            let _lock = GlobalLockGuard(hglobal);
                            let flag = std::ptr::read_unaligned(ptr.cast::<u32>());
                            if flag == 0 {
                                return true;
                            }
                        }
                    }
                }
            }
            false
        }
    }

    fn read_clipboard_unicode_text() -> Option<String> {
        // SAFETY: Short-lived clipboard read guarded by RAII `ClipboardGuard` and `GlobalLockGuard`.
        unsafe {
            if IsClipboardFormatAvailable(CF_UNICODETEXT).is_err() {
                return None;
            }
            if OpenClipboard(None).is_err() {
                return None;
            }
            let _guard = ClipboardGuard;

            let handle = GetClipboardData(CF_UNICODETEXT).ok()?;
            let hglobal = HGLOBAL(handle.0);
            let max_units = (GlobalSize(hglobal) / size_of::<u16>()).min(MAX_CLIP_CHARS);
            if max_units == 0 {
                return None;
            }
            let ptr = GlobalLock(hglobal).cast::<u16>();
            if ptr.is_null() {
                return None;
            }
            let _lock = GlobalLockGuard(hglobal);

            let mut len = 0usize;
            while len < max_units && *ptr.add(len) != 0 {
                len += 1;
            }
            let slice = std::slice::from_raw_parts(ptr, len);
            Some(String::from_utf16_lossy(slice))
        }
    }

    pub fn copy_text(text: &str, record_in_history: bool) -> Result<(), String> {
        if record_in_history {
            // Allow WM_CLIPBOARDUPDATE listener to capture it once written.
            write_clipboard_unicode_text_inner(text, false)
        } else {
            write_clipboard_unicode_text_inner(text, true)
        }
    }

    pub fn copy_image_dib_and_png(
        png_bytes: &[u8],
        width: u32,
        height: u32,
        rgba: &[u8],
    ) -> Result<(), String> {
        let pixel_bytes = (width as usize)
            .checked_mul(height as usize)
            .and_then(|n| n.checked_mul(4))
            .ok_or_else(|| "image dimensions overflow".to_owned())?;
        if width == 0 || height == 0 || rgba.len() < pixel_bytes {
            return Err("invalid image pixel buffer".into());
        }

        // Build standard bottom-up 32bpp BI_RGB DIB for universal Windows app paste support.
        let header = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width as i32,
            biHeight: height as i32,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            biSizeImage: pixel_bytes as u32,
            ..Default::default()
        };
        let header_size = size_of::<BITMAPINFOHEADER>();
        let mut dib = vec![0u8; header_size + pixel_bytes];
        // SAFETY: `BITMAPINFOHEADER` is a plain C POD struct of `header_size` initialized bytes.
        let header_bytes =
            unsafe { std::slice::from_raw_parts((&raw const header).cast::<u8>(), header_size) };
        dib[..header_size].copy_from_slice(header_bytes);

        let row_stride = (width as usize) * 4;
        for y in 0..(height as usize) {
            let src_row = &rgba[y * row_stride..(y + 1) * row_stride];
            let dst_y = (height as usize - 1) - y;
            let dst_row =
                &mut dib[header_size + dst_y * row_stride..header_size + (dst_y + 1) * row_stride];
            for (src_px, dst_px) in src_row.chunks_exact(4).zip(dst_row.chunks_exact_mut(4)) {
                dst_px[0] = src_px[2]; // B
                dst_px[1] = src_px[1]; // G
                dst_px[2] = src_px[0]; // R
                dst_px[3] = src_px[3]; // A
            }
        }

        IGNORE_NEXT_CLIP_EVENT.store(true, Ordering::Release);
        let png_fmt_name: Vec<u16> = "PNG".encode_utf16().chain(std::iter::once(0)).collect();

        // SAFETY: Allocates movable HGLOBAL buffers and hands ownership to Windows clipboard.
        unsafe {
            let png_fmt = RegisterClipboardFormatW(PCWSTR(png_fmt_name.as_ptr()));
            OpenClipboard(None).map_err(|e| format!("OpenClipboard failed: {e}"))?;
            let _guard = ClipboardGuard;
            EmptyClipboard().map_err(|e| format!("EmptyClipboard failed: {e}"))?;

            let dib_hglobal = alloc_clipboard_bytes(&dib)?;
            SetClipboardData(CF_DIB, Some(HANDLE(dib_hglobal.0)))
                .map_err(|e| format!("SetClipboardData(CF_DIB) failed: {e}"))?;

            if png_fmt != 0 && !png_bytes.is_empty() {
                if let Ok(png_hglobal) = alloc_clipboard_bytes(png_bytes) {
                    let _ = SetClipboardData(png_fmt, Some(HANDLE(png_hglobal.0)));
                }
            }
        }
        Ok(())
    }

    unsafe fn alloc_clipboard_bytes(data: &[u8]) -> Result<HGLOBAL, String> {
        // SAFETY: Caller has opened clipboard and passes a valid byte slice.
        unsafe {
            let hglobal = GlobalAlloc(GMEM_MOVEABLE, data.len())
                .map_err(|e| format!("GlobalAlloc failed: {e}"))?;
            let dst = GlobalLock(hglobal);
            if dst.is_null() {
                return Err("GlobalLock returned null".into());
            }
            std::ptr::copy_nonoverlapping(data.as_ptr(), dst.cast::<u8>(), data.len());
            let _ = GlobalUnlock(hglobal);
            Ok(hglobal)
        }
    }

    fn write_clipboard_unicode_text(text: &str) -> Result<(), String> {
        write_clipboard_unicode_text_inner(text, true)
    }

    fn write_clipboard_unicode_text_inner(text: &str, ignore_self: bool) -> Result<(), String> {
        let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
        let byte_len = wide.len() * size_of::<u16>();

        if ignore_self {
            IGNORE_NEXT_CLIP_EVENT.store(true, Ordering::Release);
        }

        // SAFETY: Allocates movable HGLOBAL, copies null-terminated UTF-16, and transfers ownership to OS.
        unsafe {
            OpenClipboard(None).map_err(|e| format!("OpenClipboard failed: {e}"))?;
            let _guard = ClipboardGuard;

            EmptyClipboard().map_err(|e| format!("EmptyClipboard failed: {e}"))?;
            let hglobal = GlobalAlloc(GMEM_MOVEABLE, byte_len)
                .map_err(|e| format!("GlobalAlloc failed: {e}"))?;
            let dst = GlobalLock(hglobal);
            if dst.is_null() {
                return Err("GlobalLock returned null".into());
            }
            std::ptr::copy_nonoverlapping(wide.as_ptr().cast::<u8>(), dst.cast::<u8>(), byte_len);
            let _ = GlobalUnlock(hglobal);

            SetClipboardData(CF_UNICODETEXT, Some(HANDLE(hglobal.0)))
                .map_err(|e| format!("SetClipboardData failed: {e}"))?;
        }
        Ok(())
    }

    pub fn strip_to_plain_text() -> Result<bool, String> {
        let Some(text) = read_clipboard_unicode_text() else {
            return Ok(false);
        };
        write_clipboard_unicode_text(&text)?;
        Ok(true)
    }

    pub fn paste_text(text: &str, target_hwnd_raw: isize) -> Result<(), String> {
        write_clipboard_unicode_text(text)?;

        // Restore the user's previous foreground window if needed before injecting Ctrl+V.
        if target_hwnd_raw != 0 {
            let target = HWND(target_hwnd_raw as *mut c_void);
            // SAFETY: Verify `target` is still a valid live window handle before restoring focus.
            unsafe {
                if IsWindow(Some(target)).as_bool() {
                    let _ = SetForegroundWindow(target);
                }
            }
            std::thread::sleep(Duration::from_millis(25));
        }

        let inputs = [
            key_input(VK_CONTROL, false),
            key_input(VK_V, false),
            key_input(VK_V, true),
            key_input(VK_CONTROL, true),
        ];

        // SAFETY: `inputs` is a valid stack array of 4 `INPUT` structs with exact `size_of::<INPUT>()`.
        let sent = unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) };
        if sent == 0 {
            return Err("SendInput failed to inject Ctrl+V".into());
        }
        Ok(())
    }

    fn key_input(vk: VIRTUAL_KEY, key_up: bool) -> INPUT {
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    dwFlags: if key_up {
                        KEYEVENTF_KEYUP
                    } else {
                        Default::default()
                    },
                    ..Default::default()
                },
            },
        }
    }
}
