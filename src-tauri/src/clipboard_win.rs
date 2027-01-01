//! Event-driven Win32 clipboard history listener (`WM_CLIPBOARDUPDATE` on `HWND_MESSAGE`),
//! zero-focus-stealing `SendInput(Ctrl+V)` paster, and 1-click Plain Text stripper.

use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::mpsc::SyncSender;
use std::sync::{Arc, Mutex};

use island_core::IslandStore;
use tauri::AppHandle;
use tokio_util::sync::CancellationToken;

use crate::state::RuntimeFlags;

/// Suppresses self-recording when the island itself writes to the clipboard for pasting.
static IGNORE_NEXT_CLIP_EVENT: AtomicBool = AtomicBool::new(false);

/// Spawns a zero-idle-CPU hidden Win32 window loop subscribed to `WM_CLIPBOARDUPDATE`,
/// `WM_POWERBROADCAST` (instant charger alerts), and `WM_DEVICECHANGE` (USB volume HUDs).
pub fn spawn_clipboard_listener(
    app: AppHandle,
    store: Arc<Mutex<IslandStore>>,
    flags: Arc<RuntimeFlags>,
    power_wake_tx: SyncSender<()>,
    cancel: CancellationToken,
) {
    #[cfg(windows)]
    win32::spawn(app, store, flags, power_wake_tx, cancel);

    #[cfg(not(windows))]
    {
        let _ = (app, store, flags, power_wake_tx, cancel);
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

/// Copies a saved PNG clipboard image back onto Windows clipboard and injects `Ctrl+V` into `target_hwnd`.
pub fn paste_image_file_without_stealing_focus(
    png_path: &str,
    last_external_hwnd: &AtomicIsize,
) -> Result<(), String> {
    #[cfg(windows)]
    {
        win32::paste_image_file(png_path, last_external_hwnd.load(Ordering::Acquire))
    }
    #[cfg(not(windows))]
    {
        let _ = (png_path, last_external_hwnd);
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
    use std::io::Cursor;
    use std::mem::size_of;
    use std::path::PathBuf;
    use std::sync::atomic::Ordering;
    use std::sync::mpsc::SyncSender;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    use base64::Engine as _;
    use base64::engine::general_purpose::STANDARD as BASE64;
    use image::codecs::png::{CompressionType, FilterType, PngEncoder};
    use image::{ColorType, ImageEncoder as _, ImageFormat};
    use island_core::{IslandStore, StatusHudEvent, decode_volume_drive_letters};
    use sha2::{Digest, Sha256};
    use tauri::{AppHandle, Emitter};
    use tokio_util::sync::CancellationToken;
    use windows::Win32::Foundation::{HANDLE, HGLOBAL, HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::Graphics::Gdi::{BI_RGB, BITMAPINFOHEADER};
    use windows::Win32::Storage::FileSystem::GetVolumeInformationW;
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
        CreateWindowExW, DBT_DEVICEARRIVAL, DBT_DEVICEREMOVECOMPLETE, DefWindowProcW,
        DestroyWindow, DispatchMessageW, GetMessageW, IsWindow, MSG, PBT_APMPOWERSTATUSCHANGE,
        PostMessageW, RegisterClassW, SetForegroundWindow, TranslateMessage, WM_CLIPBOARDUPDATE,
        WM_DEVICECHANGE, WM_POWERBROADCAST, WM_QUIT, WNDCLASSW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
        WS_POPUP,
    };
    use windows::core::PCWSTR;

    use super::IGNORE_NEXT_CLIP_EVENT;

    const CF_UNICODETEXT: u32 = 13;
    const CF_DIB: u32 = 8;
    const MAX_CLIP_CHARS: usize = 65_536;
    const DBT_DEVTYP_VOLUME: u32 = 2;

    #[repr(C)]
    struct DevBroadcastHdr {
        dbch_size: u32,
        dbch_devicetype: u32,
        _dbch_reserved: u32,
    }

    #[repr(C)]
    struct DevBroadcastVolume {
        _dbcv_size: u32,
        _dbcv_devicetype: u32,
        _dbcv_reserved: u32,
        dbcv_unitmask: u32,
        _dbcv_flags: u16,
    }

    struct BroadcastSink {
        app: AppHandle,
        flags: Arc<crate::state::RuntimeFlags>,
        power_wake_tx: SyncSender<()>,
    }

    static BROADCAST_SINK: Mutex<Option<BroadcastSink>> = Mutex::new(None);

    struct BroadcastSinkGuard;

    impl Drop for BroadcastSinkGuard {
        fn drop(&mut self) {
            if let Ok(mut slot) = BROADCAST_SINK.lock() {
                *slot = None;
            }
        }
    }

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
        flags: Arc<crate::state::RuntimeFlags>,
        exclude_fmt: u32,
        history_fmt: u32,
        cloud_fmt: u32,
        viewer_ignore_fmt: u32,
    }

    pub fn spawn(
        app: AppHandle,
        store: Arc<Mutex<IslandStore>>,
        flags: Arc<crate::state::RuntimeFlags>,
        power_wake_tx: SyncSender<()>,
        cancel: CancellationToken,
    ) {
        let res = std::thread::Builder::new()
            .name("island-clipboard-win32".into())
            .spawn(move || run_message_loop(app, store, flags, power_wake_tx, cancel));

        if let Err(err) = res {
            tracing::error!(error = %err, "failed to spawn clipboard listener thread");
        }
    }

    fn run_message_loop(
        app: AppHandle,
        store: Arc<Mutex<IslandStore>>,
        flags: Arc<crate::state::RuntimeFlags>,
        power_wake_tx: SyncSender<()>,
        cancel: CancellationToken,
    ) {
        if let Ok(mut slot) = BROADCAST_SINK.lock() {
            *slot = Some(BroadcastSink {
                app: app.clone(),
                flags: Arc::clone(&flags),
                power_wake_tx,
            });
        }
        let _sink_guard = BroadcastSinkGuard;

        let class_name: Vec<u16> = "IslandClipboardSink\0".encode_utf16().collect();
        let wc = WNDCLASSW {
            lpfnWndProc: Some(clipboard_wnd_proc),
            lpszClassName: PCWSTR(class_name.as_ptr()),
            ..Default::default()
        };

        // SAFETY: Registering a hidden window class for clipboard, power, and USB broadcast events.
        unsafe {
            let _ = RegisterClassW(&wc);
        }

        // Unshown top-level `WS_POPUP` (never `ShowWindow`) receives `WM_CLIPBOARDUPDATE` AND
        // top-level broadcast messages (`WM_POWERBROADCAST`, `WM_DEVICECHANGE`) that `HWND_MESSAGE`
        // does not receive, while staying completely invisible with 0% idle CPU.
        // SAFETY: Creating a 0x0 unshown top-level window owned exclusively by this thread.
        let Ok(hwnd) = (unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                PCWSTR(class_name.as_ptr()),
                PCWSTR::null(),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                None,
                None,
            )
        }) else {
            tracing::warn!("failed to create hidden clipboard/broadcast listener window");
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
        let cloud_name: Vec<u16> = "CanUploadToCloudClipboard\0".encode_utf16().collect();
        let viewer_ignore_name: Vec<u16> = "Clipboard Viewer Ignore\0".encode_utf16().collect();

        // SAFETY: All format names are null-terminated UTF-16.
        let exclude_fmt = unsafe { RegisterClipboardFormatW(PCWSTR(exclude_name.as_ptr())) };
        // SAFETY: Null-terminated UTF-16 format name.
        let history_fmt = unsafe { RegisterClipboardFormatW(PCWSTR(history_name.as_ptr())) };
        // SAFETY: Null-terminated UTF-16 format name.
        let cloud_fmt = unsafe { RegisterClipboardFormatW(PCWSTR(cloud_name.as_ptr())) };
        // SAFETY: Null-terminated UTF-16 format name (KeePass / LastPass exclusion marker).
        let viewer_ignore_fmt =
            unsafe { RegisterClipboardFormatW(PCWSTR(viewer_ignore_name.as_ptr())) };

        let ctx = ListenerContext {
            app,
            store,
            flags,
            exclude_fmt,
            history_fmt,
            cloud_fmt,
            viewer_ignore_fmt,
        };

        // Wake the blocking `GetMessageW` loop cleanly on shutdown via async cancellation (0 idle wakeups).
        let hwnd_raw = hwnd.0 as isize;
        tauri::async_runtime::spawn(async move {
            cancel.cancelled().await;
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

    fn read_volume_label(drive: char) -> Option<String> {
        let root: Vec<u16> = format!("{drive}:\\\0").encode_utf16().collect();
        let mut name_buf = [0u16; 64];
        // SAFETY: `root` is null-terminated UTF-16 and `name_buf` is a writable stack buffer.
        if unsafe {
            GetVolumeInformationW(
                PCWSTR(root.as_ptr()),
                Some(&mut name_buf),
                None,
                None,
                None,
                None,
            )
        }
        .is_err()
        {
            return None;
        }
        let end = name_buf
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(name_buf.len());
        let label = String::from_utf16_lossy(&name_buf[..end]).trim().to_owned();
        (!label.is_empty()).then_some(label)
    }

    unsafe extern "system" fn clipboard_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if msg == WM_POWERBROADCAST && wparam.0 as u32 == PBT_APMPOWERSTATUSCHANGE {
            if let Ok(slot) = BROADCAST_SINK.lock()
                && let Some(sink) = slot.as_ref()
            {
                let _ = sink.power_wake_tx.try_send(());
            }
            return LRESULT(1);
        }

        if msg == WM_DEVICECHANGE {
            let ev = wparam.0 as u32;
            let arrival = ev == DBT_DEVICEARRIVAL;
            let removal = ev == DBT_DEVICEREMOVECOMPLETE;
            if (arrival || removal) && lparam.0 != 0 {
                let hdr_ptr = lparam.0 as *const DevBroadcastHdr;
                // SAFETY: Windows supplies a valid `DEV_BROADCAST_HDR` pointer for `DBT_DEVICEARRIVAL`
                // and `DBT_DEVICEREMOVECOMPLETE` for the synchronous duration of `WndProc`.
                let hdr = unsafe { &*hdr_ptr };
                if hdr.dbch_devicetype == DBT_DEVTYP_VOLUME
                    && (hdr.dbch_size as usize) >= size_of::<DevBroadcastVolume>()
                {
                    let vol_ptr = lparam.0 as *const DevBroadcastVolume;
                    // SAFETY: Verified `dbch_devicetype == DBT_DEVTYP_VOLUME` and `dbch_size >= size_of::<DevBroadcastVolume>()`.
                    let unit_mask = unsafe { (*vol_ptr).dbcv_unitmask };
                    let drives = decode_volume_drive_letters(unit_mask);
                    if let Some(&first_drive) = drives.first()
                        && let Ok(slot) = BROADCAST_SINK.lock()
                        && let Some(sink) = slot.as_ref()
                        && sink.flags.status_hud_enabled()
                        && !sink.flags.is_screen_locked()
                    {
                        let detail = if arrival {
                            read_volume_label(first_drive).map_or_else(
                                || format!("{first_drive}: Drive"),
                                |lbl| format!("{first_drive}: · {lbl}"),
                            )
                        } else {
                            format!("{first_drive}: Drive")
                        };
                        let _ = sink.app.emit(
                            "island://status-hud",
                            StatusHudEvent {
                                kind: "usb".into(),
                                label: if arrival {
                                    "USB Connected".into()
                                } else {
                                    "USB Removed".into()
                                },
                                detail,
                                active: arrival,
                            },
                        );
                    }
                }
            }
        }

        // SAFETY: Standard default window procedure forwarding.
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    }

    enum CapturedClipboard {
        Text(String),
        Image(u32, u32, Vec<u8>),
    }

    fn open_clipboard_with_retry() -> Option<ClipboardGuard> {
        for attempt in 0..3 {
            // SAFETY: Standard Win32 clipboard lock paired with RAII `ClipboardGuard`.
            if unsafe { OpenClipboard(None) }.is_ok() {
                return Some(ClipboardGuard);
            }
            if attempt < 2 {
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        None
    }

    /// Reads clipboard exclusion flags and payload atomically under a single `OpenClipboard` lock
    /// to eliminate TOCTOU races with password managers and reduce contention with other apps.
    fn capture_clipboard_atomically(ctx: &ListenerContext) -> Option<CapturedClipboard> {
        let _guard = open_clipboard_with_retry()?;

        if is_clipboard_excluded_locked(
            ctx.exclude_fmt,
            ctx.history_fmt,
            ctx.cloud_fmt,
            ctx.viewer_ignore_fmt,
        ) {
            return None;
        }

        if let Some(text) = read_clipboard_unicode_text_locked() {
            return Some(CapturedClipboard::Text(text));
        }

        read_clipboard_dib_rgba_locked().map(|(w, h, rgba)| CapturedClipboard::Image(w, h, rgba))
    }

    fn handle_clipboard_update(ctx: &ListenerContext) {
        if IGNORE_NEXT_CLIP_EVENT.swap(false, Ordering::AcqRel) {
            return;
        }

        let retention_hours = ctx.flags.clipboard_retention_hours();
        match capture_clipboard_atomically(ctx) {
            Some(CapturedClipboard::Text(text)) => {
                if let Ok(store) = ctx.store.lock()
                    && let Ok(Some((item, mut evicted))) = store.record_clipboard_text(&text)
                {
                    if retention_hours > 0
                        && let Ok(expired) = store.prune_expired_clipboard(retention_hours)
                    {
                        evicted.extend(expired);
                    }
                    for old_asset in evicted {
                        let _ = std::fs::remove_file(old_asset);
                    }
                    let _ = ctx.app.emit("island://clipboard-update", item);
                }
            }
            Some(CapturedClipboard::Image(width, height, rgba)) => {
                if let Some((hash, asset_path, thumb_url)) =
                    save_clipboard_image_assets(width, height, rgba)
                {
                    let label = format!("Image {width}×{height}");
                    if let Ok(store) = ctx.store.lock()
                        && let Ok((item, mut evicted)) =
                            store.record_clipboard_image(&label, &hash, &asset_path, &thumb_url)
                    {
                        if retention_hours > 0
                            && let Ok(expired) = store.prune_expired_clipboard(retention_hours)
                        {
                            evicted.extend(expired);
                        }
                        for old_asset in evicted {
                            let _ = std::fs::remove_file(old_asset);
                        }
                        let _ = ctx.app.emit("island://clipboard-update", item);
                    }
                }
            }
            None => {}
        }
    }

    const MAX_CLIP_DIB_BYTES: usize = 32 * 1024 * 1024;

    /// Caller must already hold `OpenClipboard`.
    fn read_clipboard_dib_rgba_locked() -> Option<(u32, u32, Vec<u8>)> {
        // SAFETY: Caller holds `OpenClipboard`; global lock guarded by `GlobalLockGuard`
        // and strictly bounded by `GlobalSize(hglobal)`.
        unsafe {
            if IsClipboardFormatAvailable(CF_DIB).is_err() {
                return None;
            }

            let handle = GetClipboardData(CF_DIB).ok()?;
            let hglobal = HGLOBAL(handle.0);
            let total_bytes = GlobalSize(hglobal);
            if total_bytes < size_of::<BITMAPINFOHEADER>() || total_bytes > MAX_CLIP_DIB_BYTES {
                return None;
            }
            let ptr = GlobalLock(hglobal).cast::<u8>();
            if ptr.is_null() {
                return None;
            }
            let _lock = GlobalLockGuard(hglobal);
            let data = std::slice::from_raw_parts(ptr, total_bytes);

            let mut hdr = BITMAPINFOHEADER::default();
            std::ptr::copy_nonoverlapping(
                data.as_ptr(),
                (&raw mut hdr).cast::<u8>(),
                size_of::<BITMAPINFOHEADER>(),
            );
            if hdr.biCompression != BI_RGB.0 || (hdr.biBitCount != 24 && hdr.biBitCount != 32) {
                return None;
            }
            let width = u32::try_from(hdr.biWidth).ok()?;
            let top_down = hdr.biHeight < 0;
            let height = hdr.biHeight.unsigned_abs();
            if width == 0 || height == 0 || width > 7680 || height > 4320 {
                return None;
            }

            let bpp = usize::from(hdr.biBitCount / 8);
            let row_stride = ((width as usize) * bpp).div_ceil(4) * 4;
            let pixel_offset = (hdr.biSize as usize).max(size_of::<BITMAPINFOHEADER>());
            let required = pixel_offset.checked_add(row_stride.checked_mul(height as usize)?)?;
            if required > data.len() {
                return None;
            }

            let pixels = &data[pixel_offset..required];
            let mut rgba = vec![0u8; (width as usize) * (height as usize) * 4];
            for y in 0..(height as usize) {
                let src_y = if top_down {
                    y
                } else {
                    (height as usize - 1) - y
                };
                let src_row = &pixels[src_y * row_stride..(src_y + 1) * row_stride];
                let dst_row = &mut rgba[y * (width as usize) * 4..(y + 1) * (width as usize) * 4];
                for x in 0..(width as usize) {
                    let si = x * bpp;
                    let di = x * 4;
                    dst_row[di] = src_row[si + 2];
                    dst_row[di + 1] = src_row[si + 1];
                    dst_row[di + 2] = src_row[si];
                    dst_row[di + 3] = 255;
                }
            }
            Some((width, height, rgba))
        }
    }

    fn save_clipboard_image_assets(
        width: u32,
        height: u32,
        rgba: Vec<u8>,
    ) -> Option<(String, String, String)> {
        let digest = Sha256::digest(&rgba);
        let mut hash = String::with_capacity(64);
        for b in digest {
            use std::fmt::Write as _;
            let _ = write!(&mut hash, "{b:02x}");
        }

        let dir = clipboard_images_dir()?;
        std::fs::create_dir_all(&dir).ok()?;
        let file_path = dir.join(format!("{}.png", &hash[..16]));
        if !file_path.exists() {
            let mut png_bytes = Cursor::new(Vec::with_capacity(rgba.len() / 6));
            let enc = PngEncoder::new_with_quality(
                &mut png_bytes,
                CompressionType::Fast,
                FilterType::Sub,
            );
            enc.write_image(&rgba, width, height, ColorType::Rgba8.into())
                .ok()?;
            std::fs::write(&file_path, png_bytes.into_inner()).ok()?;
        }

        // Move owned `rgba` directly into `RgbaImage` (avoids cloning up to 32 MB on 4K screenshots).
        let img = image::RgbaImage::from_raw(width, height, rgba)?;
        let thumb = image::DynamicImage::ImageRgba8(img)
            .thumbnail(168, 88)
            .to_rgba8();
        let (tw, th) = thumb.dimensions();
        let mut thumb_png = Cursor::new(Vec::with_capacity(4096));
        let enc =
            PngEncoder::new_with_quality(&mut thumb_png, CompressionType::Fast, FilterType::Sub);
        enc.write_image(thumb.as_raw(), tw, th, ColorType::Rgba8.into())
            .ok()?;
        let thumb_url = format!(
            "data:image/png;base64,{}",
            BASE64.encode(thumb_png.into_inner())
        );
        Some((hash, file_path.to_string_lossy().into_owned(), thumb_url))
    }

    fn clipboard_images_dir() -> Option<PathBuf> {
        std::env::var_os("LOCALAPPDATA").map(|base| {
            PathBuf::from(base)
                .join("dev.thimira.windows-dynamic-island")
                .join("clip-images")
        })
    }

    pub fn paste_image_file(png_path: &str, target_hwnd_raw: isize) -> Result<(), String> {
        let bytes =
            std::fs::read(png_path).map_err(|e| format!("cached image unavailable: {e}"))?;
        let img = image::load_from_memory_with_format(&bytes, ImageFormat::Png)
            .map_err(|e| format!("failed to decode cached PNG: {e}"))?;
        let rgba = img.to_rgba8();
        let (w, h) = rgba.dimensions();
        copy_image_dib_and_png(&bytes, w, h, rgba.as_raw())?;
        inject_ctrl_v(target_hwnd_raw)
    }

    /// Caller must already hold `OpenClipboard`.
    fn read_dword_flag_locked(fmt: u32) -> Option<u32> {
        if fmt == 0 {
            return None;
        }
        // SAFETY: Caller holds `OpenClipboard`; bounds checked against `GlobalSize`.
        unsafe {
            if IsClipboardFormatAvailable(fmt).is_err() {
                return None;
            }
            let handle = GetClipboardData(fmt).ok()?;
            let hglobal = HGLOBAL(handle.0);
            if GlobalSize(hglobal) < size_of::<u32>() {
                return None;
            }
            let ptr = GlobalLock(hglobal);
            if ptr.is_null() {
                return None;
            }
            let _lock = GlobalLockGuard(hglobal);
            Some(std::ptr::read_unaligned(ptr.cast::<u32>()))
        }
    }

    /// Checks password-manager exclusion markers atomically while clipboard is already locked.
    fn is_clipboard_excluded_locked(
        exclude_fmt: u32,
        history_fmt: u32,
        cloud_fmt: u32,
        viewer_ignore_fmt: u32,
    ) -> bool {
        // SAFETY: Read-only Win32 clipboard format queries under active `OpenClipboard` lock.
        unsafe {
            if exclude_fmt != 0 && IsClipboardFormatAvailable(exclude_fmt).is_ok() {
                return true;
            }
            if viewer_ignore_fmt != 0 && IsClipboardFormatAvailable(viewer_ignore_fmt).is_ok() {
                return true;
            }
        }
        if read_dword_flag_locked(history_fmt) == Some(0) {
            return true;
        }
        if read_dword_flag_locked(cloud_fmt) == Some(0) {
            return true;
        }
        false
    }

    /// Caller must already hold `OpenClipboard`.
    fn read_clipboard_unicode_text_locked() -> Option<String> {
        // SAFETY: Caller holds `OpenClipboard`; lock guarded by `GlobalLockGuard`.
        unsafe {
            if IsClipboardFormatAvailable(CF_UNICODETEXT).is_err() {
                return None;
            }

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

    fn read_clipboard_unicode_text() -> Option<String> {
        let _guard = open_clipboard_with_retry()?;
        read_clipboard_unicode_text_locked()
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
        inject_ctrl_v(target_hwnd_raw)
    }

    fn inject_ctrl_v(target_hwnd_raw: isize) -> Result<(), String> {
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
