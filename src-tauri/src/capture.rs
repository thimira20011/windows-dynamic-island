//! Phase 6 native Windows Screen Capture Suite:
//! - DPI-aware zero-leak `BitBlt` monitor capture (clean screen without the island)
//! - Dedicated fullscreen interactive capture overlay (`capture-overlay` WebView)
//! - Offline Windows OCR (`Windows::Media::Ocr::OcrEngine`)
//! - Pure-Rust QR code decoding (`island_core::decode_qr_from_bgra`)
//! - Exact lossless screen Color Picker + SQLite swatch persistence
//! - Native Screen Recorder to hardware H.264 `.mp4` (Windows Media Foundation `IMFSinkWriter`)
//!   or `.gif` (`island_core::encode_gif_from_rgba_frames`) with live pill HUD.

use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::{ColorType, ImageEncoder as _, ImageFormat};
use island_core::{
    Activity, ActivityKey, CaptureMode, CaptureRect, CaptureSession, ColorSwatch, IslandStore,
    QrScanResult, RecordingFormat, RecordingStatus, RgbColor, decode_qr_from_bgra,
    encode_gif_from_rgba_frames,
};
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, Position, Size, WebviewUrl,
    WebviewWindowBuilder, WindowEvent,
};
use tokio_util::sync::CancellationToken;

use crate::clipboard_win;
use crate::monitors::ActivityHub;
use crate::window::{SharedOverlayState, active_monitor_rect};

pub const CAPTURE_OVERLAY_LABEL: &str = "capture-overlay";
const MAX_UPLOAD_PNG_BYTES: usize = 32 * 1024 * 1024;

#[derive(Debug)]
struct FrozenMonitor {
    mode: CaptureMode,
    monitor_left: i32,
    monitor_top: i32,
    width: u32,
    height: u32,
    dpi_scale: f32,
    /// Lossless top-down 32-bit BGRA pixels of the frozen monitor.
    bgra: Vec<u8>,
    /// Fast-encoded binary PNG served once over raw IPC (`get_capture_image`) and freed immediately.
    png_bytes: Option<Vec<u8>>,
}

#[derive(Debug)]
struct ActiveRecording {
    stop_flag: Arc<AtomicBool>,
    status: Arc<Mutex<RecordingStatus>>,
}

/// Manages frozen capture sessions and background MP4/GIF screen recording.
#[derive(Debug, Default)]
pub struct CaptureManager {
    frozen: Arc<Mutex<Option<FrozenMonitor>>>,
    session_seq: Arc<AtomicU64>,
    opening: AtomicBool,
    recording: Arc<Mutex<Option<ActiveRecording>>>,
}

struct OpeningGuard<'a>(&'a AtomicBool);

impl Drop for OpeningGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

/// Resolves `additionalBrowserArgs` from the primary `"island"` window configuration so any
/// secondary WebView2 window sharing the same `userDataFolder` uses identical environment options
/// (otherwise WebView2 rejects window creation with `ERROR_INVALID_STATE / 0x8007139F`).
fn resolve_primary_browser_args(windows: &[tauri::utils::config::WindowConfig]) -> Option<&str> {
    windows
        .iter()
        .find(|w| w.label == "island")
        .or_else(|| windows.first())
        .and_then(|w| w.additional_browser_args.as_deref())
        .filter(|s| !s.trim().is_empty())
}

impl CaptureManager {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn recording_status(&self) -> RecordingStatus {
        let Ok(guard) = self.recording.lock() else {
            return RecordingStatus::default();
        };
        guard
            .as_ref()
            .and_then(|rec| rec.status.lock().ok().map(|s| s.clone()))
            .unwrap_or_default()
    }

    /// Freezes the active monitor (briefly hiding the island so it never photobombs screenshots)
    /// and opens the fullscreen interactive capture overlay window.
    pub fn begin_overlay_capture(
        &self,
        app: &AppHandle,
        overlay_state: &SharedOverlayState,
        mode: CaptureMode,
    ) -> Result<(), String> {
        if self
            .opening
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return Err("capture overlay is already opening".into());
        }
        let _opening_guard = OpeningGuard(&self.opening);

        let session_id = self.session_seq.fetch_add(1, Ordering::AcqRel) + 1;
        let (preferred_monitor, followed_bounds) = overlay_state
            .lock()
            .ok()
            .map(|g| {
                (
                    g.preferred_monitor.clone(),
                    g.follow_active_monitor
                        .then_some(g.active_monitor_bounds)
                        .flatten(),
                )
            })
            .unwrap_or((None, None));

        // 1. Suspend island overlay watchdog & hide island briefly so DWM paints a clean frame.
        if let Ok(mut g) = overlay_state.lock() {
            g.capture_suspended = true;
        }
        set_island_window_visible(app, false);
        std::thread::sleep(Duration::from_millis(85));

        // 2. Grab exact physical monitor rect via Win32 GDI BitBlt.
        let (left, top, width, height) =
            followed_bounds.unwrap_or_else(|| active_monitor_rect(preferred_monitor.as_deref()));
        let mut bgra = match capture_rect_bgra(left, top, width, height) {
            Ok(buf) => buf,
            Err(err) => {
                restore_island_after_capture(app, overlay_state);
                return Err(err);
            }
        };

        let dpi_scale = app
            .get_webview_window("island")
            .and_then(|w| w.scale_factor().ok())
            .map_or(1.0, |f| f as f32);

        let png_bytes = match encode_bgra_to_fast_png_bytes(width, height, &mut bgra) {
            Ok(bytes) => bytes,
            Err(err) => {
                restore_island_after_capture(app, overlay_state);
                return Err(err);
            }
        };

        if let Ok(mut slot) = self.frozen.lock() {
            *slot = Some(FrozenMonitor {
                mode,
                monitor_left: left,
                monitor_top: top,
                width,
                height,
                dpi_scale,
                bgra,
                png_bytes: Some(png_bytes),
            });
        }

        // 3. Open (or rebuild) dedicated borderless fullscreen capture overlay window.
        // Always restore the island and free the frozen frame buffer if window creation fails.
        if let Err(err) = open_capture_overlay_window(
            app,
            overlay_state,
            &self.frozen,
            &self.session_seq,
            session_id,
            left,
            top,
            width,
            height,
        ) {
            tracing::error!(error = %err, "capture overlay window creation failed; restoring island");
            if let Ok(mut slot) = self.frozen.lock() {
                *slot = None;
            }
            restore_island_after_capture(app, overlay_state);
            crate::window::trim_process_working_set();
            return Err(err);
        }
        Ok(())
    }

    /// Returns the active frozen monitor session payload for the capture overlay UI.
    pub fn get_session(&self, store: &Arc<Mutex<IslandStore>>) -> Result<CaptureSession, String> {
        let recent_swatches = store
            .lock()
            .ok()
            .and_then(|s| s.list_color_swatches().ok())
            .unwrap_or_default();

        let guard = self
            .frozen
            .lock()
            .map_err(|_| "capture state lock poisoned".to_owned())?;
        let Some(frozen) = guard.as_ref() else {
            return Err("no active capture session".into());
        };
        Ok(CaptureSession {
            mode: frozen.mode,
            width: frozen.width,
            height: frozen.height,
            monitor_left: frozen.monitor_left,
            monitor_top: frozen.monitor_top,
            dpi_scale: frozen.dpi_scale,
            // Image bytes are streamed separately as raw binary via `get_capture_image` to avoid
            // duplicating a 10+ MB base64 string across JSON IPC.
            image_data_url: String::new(),
            recent_swatches,
        })
    }

    /// Takes ownership of the pre-encoded frozen monitor PNG bytes for raw binary IPC transfer.
    pub fn take_png_bytes(&self) -> Result<Vec<u8>, String> {
        let mut guard = self
            .frozen
            .lock()
            .map_err(|_| "capture state lock poisoned".to_owned())?;
        let Some(frozen) = guard.as_mut() else {
            return Err("no active capture session".into());
        };
        if let Some(bytes) = frozen.png_bytes.take() {
            return Ok(bytes);
        }
        // Fallback if overlay reloaded mid-session: re-encode in-place from retained BGRA pixels.
        encode_bgra_to_fast_png_bytes(frozen.width, frozen.height, &mut frozen.bgra)
    }

    /// Closes the capture overlay, frees the frozen BGRA frame, and restores the Dynamic Island.
    pub fn cancel_and_restore(&self, app: &AppHandle, overlay_state: &SharedOverlayState) {
        self.session_seq.fetch_add(1, Ordering::AcqRel);
        if let Ok(mut slot) = self.frozen.lock() {
            *slot = None;
        }
        close_capture_overlay_window(app);
        restore_island_after_capture(app, overlay_state);
        crate::window::trim_process_working_set();
    }

    /// Runs built-in offline Windows OCR on a selected region of the frozen monitor snapshot.
    pub fn ocr_region(
        &self,
        rect: CaptureRect,
        app: &AppHandle,
        overlay_state: &SharedOverlayState,
    ) -> Result<String, String> {
        let (w, h, cropped) = self.crop_frozen_bgra(Some(rect))?;
        self.cancel_and_restore(app, overlay_state);

        let text = run_windows_ocr_bgra(w, h, &cropped)?;
        if text.trim().is_empty() {
            return Err("No readable text detected in the selected area".into());
        }
        clipboard_win::copy_text_to_clipboard(&text, true)?;
        let _ = app.emit(
            "island://capture-notice",
            format!("OCR copied {} chars to clipboard", text.chars().count()),
        );
        Ok(text)
    }

    /// Decodes a QR code inside `rect` (or the whole frozen screen when `rect` is `None`).
    pub fn scan_qr_region(
        &self,
        rect: Option<CaptureRect>,
        app: &AppHandle,
        overlay_state: &SharedOverlayState,
    ) -> Result<QrScanResult, String> {
        let (w, h, cropped) = self.crop_frozen_bgra(rect)?;
        self.cancel_and_restore(app, overlay_state);

        let result = decode_qr_from_bgra(w, h, &cropped)
            .ok_or_else(|| "No QR code found in the selected area".to_owned())?;
        clipboard_win::copy_text_to_clipboard(&result.payload, true)?;
        let _ = app.emit("island://qr-result", &result);
        Ok(result)
    }

    /// Reads the exact lossless pixel color at `(x, y)` on the frozen monitor, copies the chosen
    /// format (`hex`, `rgb`, or `hsl`), and persists the swatch in SQLite.
    pub fn pick_color(
        &self,
        x: u32,
        y: u32,
        format: &str,
        store: &Arc<Mutex<IslandStore>>,
        app: &AppHandle,
        overlay_state: &SharedOverlayState,
    ) -> Result<(String, Vec<ColorSwatch>), String> {
        let color = {
            let guard = self
                .frozen
                .lock()
                .map_err(|_| "capture lock poisoned".to_owned())?;
            let frozen = guard
                .as_ref()
                .ok_or_else(|| "no active capture session".to_owned())?;
            let px = x.min(frozen.width.saturating_sub(1)) as usize;
            let py = y.min(frozen.height.saturating_sub(1)) as usize;
            let idx = (py * frozen.width as usize + px) * 4;
            if idx + 3 >= frozen.bgra.len() {
                return Err("color coordinate out of bounds".into());
            }
            RgbColor {
                r: frozen.bgra[idx + 2],
                g: frozen.bgra[idx + 1],
                b: frozen.bgra[idx],
            }
        };

        self.cancel_and_restore(app, overlay_state);

        let hex = color.to_hex();
        let rgb = color.to_rgb_string();
        let hsl = color.to_hsl_string();
        let copied = match format {
            "rgb" => rgb.clone(),
            "hsl" => hsl.clone(),
            _ => hex.clone(),
        };

        clipboard_win::copy_text_to_clipboard(&copied, true)?;
        let swatches = store
            .lock()
            .map_err(|_| "store lock poisoned".to_owned())?
            .add_color_swatch(&hex, &rgb, &hsl)
            .map_err(|e| e.to_string())?;

        let _ = app.emit("island://capture-notice", format!("Copied color {copied}"));
        Ok((copied, swatches))
    }

    /// Decodes a base64 PNG from the Canvas Markup Editor and copies it to Windows Clipboard.
    pub fn copy_annotated_png(
        &self,
        png_data_url: &str,
        app: &AppHandle,
        overlay_state: &SharedOverlayState,
    ) -> Result<(), String> {
        let (png_bytes, width, height, rgba) = decode_png_data_url(png_data_url)?;
        clipboard_win::copy_png_to_clipboard(&png_bytes, width, height, &rgba)?;
        self.cancel_and_restore(app, overlay_state);
        let _ = app.emit("island://capture-notice", "Screenshot copied to clipboard");
        Ok(())
    }

    /// Saves a base64 PNG from the Canvas Markup Editor to `Pictures\Dynamic Island\`.
    pub fn save_annotated_png(
        &self,
        png_data_url: &str,
        app: &AppHandle,
        overlay_state: &SharedOverlayState,
    ) -> Result<String, String> {
        let (png_bytes, _, _, _) = decode_png_data_url(png_data_url)?;
        let dir = screenshots_output_dir()?;
        std::fs::create_dir_all(&dir).map_err(|e| format!("failed to create Pictures dir: {e}"))?;
        let filename = format!(
            "screenshot-{}.png",
            chrono::Local::now().format("%Y%m%d-%H%M%S")
        );
        let full_path = dir.join(filename);
        std::fs::write(&full_path, &png_bytes)
            .map_err(|e| format!("failed to write screenshot PNG: {e}"))?;
        let path_str = full_path.to_string_lossy().into_owned();
        self.cancel_and_restore(app, overlay_state);
        let _ = app.emit(
            "island://capture-notice",
            format!("Saved screenshot to {}", full_path.display()),
        );
        Ok(path_str)
    }

    /// Starts native background MP4 (Windows Media Foundation H.264) or GIF recording.
    #[allow(clippy::too_many_arguments)]
    pub fn start_recording(
        &self,
        rect: Option<CaptureRect>,
        format: RecordingFormat,
        app: &AppHandle,
        overlay_state: &SharedOverlayState,
        hub: &Arc<ActivityHub>,
        store: &Arc<Mutex<IslandStore>>,
        cancel: &CancellationToken,
    ) -> Result<RecordingStatus, String> {
        // Resolve absolute desktop coordinates from the active frozen monitor before closing overlay.
        let (abs_x, abs_y, rec_w, rec_h) = {
            let guard = self
                .frozen
                .lock()
                .map_err(|_| "capture lock poisoned".to_owned())?;
            let frozen = guard
                .as_ref()
                .ok_or_else(|| "no active capture session".to_owned())?;
            let raw = rect.unwrap_or(CaptureRect {
                x: 0,
                y: 0,
                width: frozen.width,
                height: frozen.height,
            });
            let aligned = raw
                .aligned_for_video(frozen.width, frozen.height)
                .ok_or_else(|| "selected recording region is too small (min 16x16)".to_owned())?;
            (
                frozen.monitor_left + aligned.x,
                frozen.monitor_top + aligned.y,
                aligned.width,
                aligned.height,
            )
        };

        // Close capture overlay & bring island back as the live recording HUD.
        self.cancel_and_restore(app, overlay_state);

        // Ensure no other recording is already running.
        {
            let guard = self
                .recording
                .lock()
                .map_err(|_| "recording lock poisoned".to_owned())?;
            if guard.is_some() {
                return Err("a screen recording is already in progress".into());
            }
        }

        let dir = recordings_output_dir()?;
        std::fs::create_dir_all(&dir).map_err(|e| format!("failed to create Videos dir: {e}"))?;
        let file_name = format!(
            "recording-{}.{}",
            chrono::Local::now().format("%Y%m%d-%H%M%S"),
            format.extension()
        );
        let output_path = dir.join(file_name);
        let output_str = output_path.to_string_lossy().into_owned();

        let stop_flag = Arc::new(AtomicBool::new(false));
        let status = Arc::new(Mutex::new(RecordingStatus {
            active: true,
            elapsed_secs: 0,
            format: format.badge().to_owned(),
            output_path: Some(output_str.clone()),
        }));

        if let Ok(mut guard) = self.recording.lock() {
            *guard = Some(ActiveRecording {
                stop_flag: Arc::clone(&stop_flag),
                status: Arc::clone(&status),
            });
        }

        let initial_status = status.lock().ok().map(|s| s.clone()).unwrap_or_default();
        hub.upsert(
            ActivityKey::ScreenRecording,
            Activity::ScreenRecording {
                elapsed_secs: 0,
                format: format.badge().to_owned(),
            },
        );
        let _ = app.emit("island://recording-update", &initial_status);

        let app_clone = app.clone();
        let hub_clone = Arc::clone(hub);
        let store_clone = Arc::clone(store);
        let cancel_clone = cancel.clone();
        let status_clone = Arc::clone(&status);
        let stop_clone = Arc::clone(&stop_flag);
        let recording_slot = Arc::clone(&self.recording);

        let spawn_res = std::thread::Builder::new()
            .name("island-screen-recorder".into())
            .spawn(move || {
                let res = match format {
                    RecordingFormat::Mp4 => record_mp4_loop(
                        abs_x,
                        abs_y,
                        rec_w,
                        rec_h,
                        &output_path,
                        &stop_clone,
                        &cancel_clone,
                        &status_clone,
                        &hub_clone,
                        &app_clone,
                    ),
                    RecordingFormat::Gif => record_gif_loop(
                        abs_x,
                        abs_y,
                        rec_w,
                        rec_h,
                        &output_path,
                        &stop_clone,
                        &cancel_clone,
                        &status_clone,
                        &hub_clone,
                        &app_clone,
                    ),
                };

                if let Ok(mut slot) = recording_slot.lock() {
                    *slot = None;
                }
                hub_clone.remove(ActivityKey::ScreenRecording);
                let final_status = RecordingStatus {
                    active: false,
                    elapsed_secs: 0,
                    format: format.badge().to_owned(),
                    output_path: if res.is_ok() {
                        Some(output_str.clone())
                    } else {
                        None
                    },
                };
                if let Ok(mut s) = status_clone.lock() {
                    *s = final_status.clone();
                }
                let _ = app_clone.emit("island://recording-update", &final_status);

                match res {
                    Ok(()) => {
                        // Stage finished recording right onto the File Shelf for instant drag-out!
                        if let Ok(meta) = std::fs::metadata(&output_path)
                            && let Ok(guard) = store_clone.lock()
                        {
                            let name = output_path
                                .file_name()
                                .and_then(|n| n.to_str())
                                .unwrap_or("recording");
                            if guard.add_shelf_item(&output_str, name, meta.len()).is_ok()
                                && let Ok(items) = guard.list_shelf_items()
                            {
                                hub_clone.upsert(
                                    ActivityKey::Shelf,
                                    Activity::Shelf { count: items.len() },
                                );
                                let _ = app_clone.emit("island://shelf-update", &items);
                            }
                        }
                        let _ = app_clone.emit(
                            "island://capture-notice",
                            format!("Saved {} recording & added to File Shelf", format.badge()),
                        );
                    }
                    Err(err) => {
                        let _ = app_clone.emit(
                            "island://capture-notice",
                            format!("Recording failed: {err}"),
                        );
                    }
                }
            });

        if let Err(err) = spawn_res {
            if let Ok(mut g) = self.recording.lock() {
                *g = None;
            }
            hub.remove(ActivityKey::ScreenRecording);
            return Err(format!("failed to spawn recorder thread: {err}"));
        }

        Ok(initial_status)
    }

    /// Signals the active background screen recording thread to stop and finalize the file.
    pub fn stop_recording(&self) -> RecordingStatus {
        let mut guard = match self.recording.lock() {
            Ok(g) => g,
            Err(_) => return RecordingStatus::default(),
        };
        if let Some(active) = guard.take() {
            active.stop_flag.store(true, Ordering::Release);
            let mut snapshot = active
                .status
                .lock()
                .ok()
                .map(|s| s.clone())
                .unwrap_or_default();
            snapshot.active = false;
            return snapshot;
        }
        RecordingStatus::default()
    }

    fn crop_frozen_bgra(&self, rect: Option<CaptureRect>) -> Result<(u32, u32, Vec<u8>), String> {
        let guard = self
            .frozen
            .lock()
            .map_err(|_| "capture lock poisoned".to_owned())?;
        let frozen = guard
            .as_ref()
            .ok_or_else(|| "no active capture session".to_owned())?;

        let target = match rect {
            Some(r) => r
                .clamp_to_bounds(frozen.width, frozen.height)
                .ok_or_else(|| "selected region is empty".to_owned())?,
            None => CaptureRect {
                x: 0,
                y: 0,
                width: frozen.width,
                height: frozen.height,
            },
        };

        let src_stride = (frozen.width as usize) * 4;
        let dst_stride = (target.width as usize) * 4;
        let mut out = vec![0u8; dst_stride * (target.height as usize)];

        for row in 0..(target.height as usize) {
            let src_y = (target.y as usize) + row;
            let src_start = src_y * src_stride + (target.x as usize) * 4;
            let dst_start = row * dst_stride;
            out[dst_start..dst_start + dst_stride]
                .copy_from_slice(&frozen.bgra[src_start..src_start + dst_stride]);
        }
        Ok((target.width, target.height, out))
    }
}

#[allow(clippy::too_many_arguments)]
fn open_capture_overlay_window(
    app: &AppHandle,
    overlay_state: &SharedOverlayState,
    frozen: &Arc<Mutex<Option<FrozenMonitor>>>,
    session_seq: &Arc<AtomicU64>,
    session_id: u64,
    left: i32,
    top: i32,
    width: u32,
    height: u32,
) -> Result<(), String> {
    if let Some(existing) = app.get_webview_window(CAPTURE_OVERLAY_LABEL) {
        let _ = existing.destroy();
        for _ in 0..15 {
            if app.get_webview_window(CAPTURE_OVERLAY_LABEL).is_none() {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    let mut builder = WebviewWindowBuilder::new(
        app,
        CAPTURE_OVERLAY_LABEL,
        WebviewUrl::App("index.html?mode=capture".into()),
    )
    .title("Capture")
    .decorations(false)
    .always_on_top(true)
    .skip_taskbar(true)
    .resizable(false)
    .shadow(false)
    .focused(true)
    .visible(false);

    // Match the primary window's WebView2 environment options byte-for-byte so WebView2 shares
    // the running browser process cleanly instead of failing with ERROR_INVALID_STATE (0x8007139F).
    if let Some(browser_args) = resolve_primary_browser_args(&app.config().app.windows) {
        builder = builder.additional_browser_args(browser_args);
    }

    let win = builder
        .build()
        .map_err(|e| format!("failed to open capture overlay: {e}"))?;

    // Guarantee the island is restored and frozen RAM is freed even if closed via Alt+F4 / OS close.
    let app_on_destroy = app.clone();
    let overlay_on_destroy = Arc::clone(overlay_state);
    let frozen_on_destroy = Arc::clone(frozen);
    let seq_on_destroy = Arc::clone(session_seq);
    win.on_window_event(move |event| {
        if matches!(event, WindowEvent::Destroyed)
            && seq_on_destroy.load(Ordering::Acquire) == session_id
        {
            if let Ok(mut slot) = frozen_on_destroy.lock() {
                *slot = None;
            }
            restore_island_after_capture(&app_on_destroy, &overlay_on_destroy);
            crate::window::trim_process_working_set();
        }
    });

    let _ = win.set_position(Position::Physical(PhysicalPosition::new(left, top)));
    let _ = win.set_size(Size::Physical(PhysicalSize::new(width, height)));
    let _ = win.show();
    let _ = win.set_focus();
    Ok(())
}

fn close_capture_overlay_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window(CAPTURE_OVERLAY_LABEL) {
        let _ = win.close();
    }
}

fn set_island_window_visible(app: &AppHandle, visible: bool) {
    let app_clone = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(win) = app_clone.get_webview_window("island") {
            if visible {
                let _ = win.show();
            } else {
                let _ = win.hide();
            }
        }
    });
}

fn restore_island_after_capture(app: &AppHandle, overlay_state: &SharedOverlayState) {
    set_island_window_visible(app, true);
    if let Ok(mut g) = overlay_state.lock() {
        g.capture_suspended = false;
        g.position_dirty = true;
    }
}

/// Encodes top-down 32-bit BGRA pixels into a fast PNG byte buffer with zero intermediate
/// RGBA copy by swizzling R/B channels in-place for the duration of encoding.
fn encode_bgra_to_fast_png_bytes(
    width: u32,
    height: u32,
    bgra: &mut [u8],
) -> Result<Vec<u8>, String> {
    for px in bgra.chunks_exact_mut(4) {
        px.swap(0, 2);
        px[3] = 255;
    }

    let mut png_buf = Cursor::new(Vec::with_capacity(bgra.len() / 6));
    let encode_res = {
        let encoder =
            PngEncoder::new_with_quality(&mut png_buf, CompressionType::Fast, FilterType::Sub);
        encoder.write_image(bgra, width, height, ColorType::Rgba8.into())
    };

    // Restore original BGRA channel order for downstream OCR, QR, and color picker reads.
    for px in bgra.chunks_exact_mut(4) {
        px.swap(0, 2);
    }

    encode_res.map_err(|e| format!("PNG encoding failed: {e}"))?;
    Ok(png_buf.into_inner())
}

fn decode_png_data_url(data_url: &str) -> Result<(Vec<u8>, u32, u32, Vec<u8>), String> {
    let b64 = data_url
        .strip_prefix("data:image/png;base64,")
        .unwrap_or(data_url);
    if b64.len() > MAX_UPLOAD_PNG_BYTES * 4 / 3 {
        return Err("annotated PNG exceeds size limit".into());
    }
    let bytes = BASE64
        .decode(b64)
        .map_err(|e| format!("invalid PNG base64: {e}"))?;
    let img = image::load_from_memory_with_format(&bytes, ImageFormat::Png)
        .map_err(|e| format!("invalid PNG payload: {e}"))?;
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    Ok((bytes, w, h, rgba.into_raw()))
}

fn screenshots_output_dir() -> Result<PathBuf, String> {
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .ok_or_else(|| "unable to resolve USERPROFILE".to_owned())?;
    Ok(PathBuf::from(home).join("Pictures").join("Dynamic Island"))
}

fn recordings_output_dir() -> Result<PathBuf, String> {
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .ok_or_else(|| "unable to resolve USERPROFILE".to_owned())?;
    Ok(PathBuf::from(home).join("Videos").join("Dynamic Island"))
}

#[allow(clippy::too_many_arguments)]
fn record_gif_loop(
    abs_x: i32,
    abs_y: i32,
    width: u32,
    height: u32,
    output_path: &Path,
    stop: &AtomicBool,
    cancel: &CancellationToken,
    status: &Arc<Mutex<RecordingStatus>>,
    hub: &Arc<ActivityHub>,
    app: &AppHandle,
) -> Result<(), String> {
    const FPS: u64 = 10;
    const MAX_FRAMES: usize = 250; // 25s cap keeps GIF RAM & file size compact
    const MAX_GIF_WIDTH: u32 = 880;

    let (gif_w, gif_h) = if width > MAX_GIF_WIDTH {
        let scaled_h =
            ((u64::from(height) * u64::from(MAX_GIF_WIDTH)) / u64::from(width)).max(16) as u32;
        (MAX_GIF_WIDTH, scaled_h)
    } else {
        (width, height)
    };
    let gif_w_u16 = u16::try_from(gif_w).map_err(|_| "GIF width too large".to_owned())?;
    let gif_h_u16 = u16::try_from(gif_h).map_err(|_| "GIF height too large".to_owned())?;

    let mut frames: Vec<Vec<u8>> = Vec::with_capacity(64);
    let start = std::time::Instant::now();
    let frame_period = Duration::from_millis(1000 / FPS);
    let mut last_sec = 0u64;

    while !stop.load(Ordering::Acquire) && !cancel.is_cancelled() && frames.len() < MAX_FRAMES {
        let tick_start = std::time::Instant::now();
        let bgra = capture_rect_bgra(abs_x, abs_y, width, height)?;
        let rgba = bgra_to_scaled_rgba(&bgra, width, height, gif_w, gif_h);
        frames.push(rgba);

        let elapsed = start.elapsed().as_secs();
        if elapsed != last_sec {
            last_sec = elapsed;
            publish_recording_tick(elapsed, "GIF", status, hub, app);
        }

        let spent = tick_start.elapsed();
        if spent < frame_period {
            std::thread::sleep(frame_period - spent);
        }
    }

    if frames.is_empty() {
        return Err("no frames captured".into());
    }

    let file = std::fs::File::create(output_path)
        .map_err(|e| format!("failed to create GIF file: {e}"))?;
    encode_gif_from_rgba_frames(file, gif_w_u16, gif_h_u16, 10, &frames)
        .map_err(|e| e.to_string())?;
    Ok(())
}

fn bgra_to_scaled_rgba(bgra: &[u8], src_w: u32, src_h: u32, dst_w: u32, dst_h: u32) -> Vec<u8> {
    let mut out = vec![0u8; (dst_w as usize) * (dst_h as usize) * 4];
    for dy in 0..(dst_h as usize) {
        let sy = ((dy * src_h as usize) / dst_h as usize).min(src_h as usize - 1);
        for dx in 0..(dst_w as usize) {
            let sx = ((dx * src_w as usize) / dst_w as usize).min(src_w as usize - 1);
            let s_idx = (sy * src_w as usize + sx) * 4;
            let d_idx = (dy * dst_w as usize + dx) * 4;
            out[d_idx] = bgra[s_idx + 2];
            out[d_idx + 1] = bgra[s_idx + 1];
            out[d_idx + 2] = bgra[s_idx];
            out[d_idx + 3] = 255;
        }
    }
    out
}

fn publish_recording_tick(
    elapsed: u64,
    fmt: &str,
    status: &Arc<Mutex<RecordingStatus>>,
    hub: &Arc<ActivityHub>,
    app: &AppHandle,
) {
    hub.upsert(
        ActivityKey::ScreenRecording,
        Activity::ScreenRecording {
            elapsed_secs: elapsed,
            format: fmt.to_owned(),
        },
    );
    if let Ok(mut s) = status.lock() {
        s.elapsed_secs = elapsed;
        let _ = app.emit("island://recording-update", s.clone());
    }
}

fn capture_rect_bgra(x: i32, y: i32, width: u32, height: u32) -> Result<Vec<u8>, String> {
    #[cfg(windows)]
    {
        win32::capture_bgra(x, y, width, height)
    }
    #[cfg(not(windows))]
    {
        let _ = (x, y);
        Ok(vec![0u8; (width as usize) * (height as usize) * 4])
    }
}

fn run_windows_ocr_bgra(width: u32, height: u32, bgra: &[u8]) -> Result<String, String> {
    #[cfg(windows)]
    {
        win32::ocr_bgra(width, height, bgra)
    }
    #[cfg(not(windows))]
    {
        let _ = (width, height, bgra);
        Err("Windows OCR is only supported on Windows".into())
    }
}

#[allow(clippy::too_many_arguments)]
fn record_mp4_loop(
    abs_x: i32,
    abs_y: i32,
    width: u32,
    height: u32,
    output_path: &Path,
    stop: &AtomicBool,
    cancel: &CancellationToken,
    status: &Arc<Mutex<RecordingStatus>>,
    hub: &Arc<ActivityHub>,
    app: &AppHandle,
) -> Result<(), String> {
    #[cfg(windows)]
    {
        win32::record_mp4_mf(
            abs_x,
            abs_y,
            width,
            height,
            output_path,
            stop,
            cancel,
            status,
            hub,
            app,
        )
    }
    #[cfg(not(windows))]
    {
        let _ = (
            abs_x,
            abs_y,
            width,
            height,
            output_path,
            stop,
            cancel,
            status,
            hub,
            app,
        );
        Err("Media Foundation MP4 recording is only supported on Windows".into())
    }
}

#[cfg(windows)]
mod win32 {
    use std::ffi::c_void;
    use std::mem::size_of;
    use std::path::Path;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    use island_core::RecordingStatus;
    use tauri::AppHandle;
    use tokio_util::sync::CancellationToken;
    use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
    use windows::Media::Ocr::OcrEngine;
    use windows::Security::Cryptography::CryptographicBuffer;
    use windows::Win32::Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CreateCompatibleDC, CreateDIBSection,
        DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, HBITMAP, HDC, HGDIOBJ, ReleaseDC, SRCCOPY,
        SelectObject,
    };
    use windows::Win32::Media::MediaFoundation::{
        IMFAttributes, MF_MT_AVG_BITRATE, MF_MT_FRAME_RATE, MF_MT_FRAME_SIZE, MF_MT_INTERLACE_MODE,
        MF_MT_MAJOR_TYPE, MF_MT_PIXEL_ASPECT_RATIO, MF_MT_SUBTYPE,
        MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, MF_VERSION, MFCreateAttributes, MFCreateMediaType,
        MFCreateMemoryBuffer, MFCreateSample, MFCreateSinkWriterFromURL, MFMediaType_Video,
        MFSTARTUP_NOSOCKET, MFShutdown, MFStartup, MFVideoFormat_H264, MFVideoFormat_RGB32,
        MFVideoInterlace_Progressive,
    };
    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
    use windows::core::PCWSTR;

    use super::publish_recording_tick;
    use crate::monitors::ActivityHub;

    struct ScreenDcGuard(HDC);
    impl Drop for ScreenDcGuard {
        fn drop(&mut self) {
            if !self.0.0.is_null() {
                // SAFETY: `self.0` was obtained from `GetDC(None)`.
                unsafe {
                    let _ = ReleaseDC(None, self.0);
                }
            }
        }
    }

    struct MemDcGuard(HDC);
    impl Drop for MemDcGuard {
        fn drop(&mut self) {
            if !self.0.0.is_null() {
                // SAFETY: `self.0` was created by `CreateCompatibleDC`.
                unsafe {
                    let _ = DeleteDC(self.0);
                }
            }
        }
    }

    struct BitmapGuard(HBITMAP);
    impl Drop for BitmapGuard {
        fn drop(&mut self) {
            if !self.0.0.is_null() {
                // SAFETY: `self.0` was created by `CreateDIBSection` and unselected before drop.
                unsafe {
                    let _ = DeleteObject(HGDIOBJ(self.0.0));
                }
            }
        }
    }

    struct ComGuard(bool);
    impl Drop for ComGuard {
        fn drop(&mut self) {
            if self.0 {
                // SAFETY: Paired with `CoInitializeEx` on this thread.
                unsafe { CoUninitialize() };
            }
        }
    }

    struct MfGuard;
    impl Drop for MfGuard {
        fn drop(&mut self) {
            // SAFETY: Paired with `MFStartup` on this thread.
            unsafe {
                let _ = MFShutdown();
            }
        }
    }

    /// Captures a physical screen rectangle `(x, y, width, height)` as top-down 32-bit BGRA.
    pub fn capture_bgra(x: i32, y: i32, width: u32, height: u32) -> Result<Vec<u8>, String> {
        if width == 0 || height == 0 {
            return Err("capture dimensions must be non-zero".into());
        }
        let byte_len = (width as usize)
            .checked_mul(height as usize)
            .and_then(|n| n.checked_mul(4))
            .ok_or_else(|| "capture dimensions overflow".to_owned())?;

        // SAFETY: All GDI handles (`screen_dc`, `mem_dc`, `dib`) are wrapped in RAII guards and
        // `SelectObject` is restored prior to destroying the bitmap.
        unsafe {
            let screen_dc = GetDC(None);
            if screen_dc.0.is_null() {
                return Err("GetDC(None) returned null".into());
            }
            let _screen_guard = ScreenDcGuard(screen_dc);

            let mem_dc = CreateCompatibleDC(Some(screen_dc));
            if mem_dc.0.is_null() {
                return Err("CreateCompatibleDC failed".into());
            }
            let _mem_guard = MemDcGuard(mem_dc);

            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: width as i32,
                    // Negative height produces a top-down DIB matching row-0-at-top layout.
                    biHeight: -(height as i32),
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };

            let mut bits: *mut c_void = std::ptr::null_mut();
            let dib = CreateDIBSection(Some(mem_dc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0)
                .map_err(|e| format!("CreateDIBSection failed: {e}"))?;
            if bits.is_null() {
                let _ = DeleteObject(HGDIOBJ(dib.0));
                return Err("CreateDIBSection returned null pixel pointer".into());
            }
            let _bmp_guard = BitmapGuard(dib);

            let prev = SelectObject(mem_dc, HGDIOBJ(dib.0));
            let blit_res = BitBlt(
                mem_dc,
                0,
                0,
                width as i32,
                height as i32,
                Some(screen_dc),
                x,
                y,
                SRCCOPY,
            );
            let _ = SelectObject(mem_dc, prev);
            blit_res.map_err(|e| format!("BitBlt failed: {e}"))?;

            let slice = std::slice::from_raw_parts(bits.cast::<u8>(), byte_len);
            Ok(slice.to_vec())
        }
    }

    /// Runs built-in offline Windows OCR (`Windows::Media::Ocr::OcrEngine`) over 32-bit BGRA pixels.
    pub fn ocr_bgra(width: u32, height: u32, bgra: &[u8]) -> Result<String, String> {
        // SAFETY: Initialize MTA COM apartment for WinRT async OCR calls on this blocking worker.
        let com_ok = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
        let _com_guard = ComGuard(com_ok);

        let ibuf = CryptographicBuffer::CreateFromByteArray(bgra)
            .map_err(|e| format!("CryptographicBuffer failed: {e}"))?;
        let bitmap = SoftwareBitmap::CreateCopyFromBuffer(
            &ibuf,
            BitmapPixelFormat::Bgra8,
            width as i32,
            height as i32,
        )
        .map_err(|e| format!("SoftwareBitmap creation failed: {e}"))?;

        let engine = OcrEngine::TryCreateFromUserProfileLanguages().map_err(|e| {
            format!("Windows OCR engine unavailable (install a Windows language pack): {e}")
        })?;
        let ocr_result = engine
            .RecognizeAsync(&bitmap)
            .and_then(|op| op.join())
            .map_err(|e| format!("Windows OCR failed: {e}"))?;

        let mut lines = Vec::new();
        if let Ok(vec_lines) = ocr_result.Lines() {
            for line in vec_lines {
                if let Ok(text) = line.Text() {
                    let s = text.to_string_lossy();
                    if !s.trim().is_empty() {
                        lines.push(s);
                    }
                }
            }
        }
        if !lines.is_empty() {
            return Ok(lines.join("\n"));
        }
        ocr_result
            .Text()
            .map(|h| h.to_string_lossy())
            .map_err(|e| format!("OCR text read failed: {e}"))
    }

    #[inline]
    const fn pack_u32_pair(hi: u32, lo: u32) -> u64 {
        ((hi as u64) << 32) | (lo as u64)
    }

    /// Records the desktop rectangle `(abs_x, abs_y, width, height)` directly to H.264 `.mp4`
    /// using native Windows Media Foundation `IMFSinkWriter` (zero external binaries).
    #[allow(clippy::too_many_arguments)]
    pub fn record_mp4_mf(
        abs_x: i32,
        abs_y: i32,
        width: u32,
        height: u32,
        output_path: &Path,
        stop: &AtomicBool,
        cancel: &CancellationToken,
        status: &Arc<Mutex<RecordingStatus>>,
        hub: &Arc<ActivityHub>,
        app: &AppHandle,
    ) -> Result<(), String> {
        const FPS: u32 = 15;
        const FRAME_DURATION_100NS: i64 = 10_000_000 / (FPS as i64);

        let wide_path: Vec<u16> = output_path
            .to_string_lossy()
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();

        // SAFETY: COM & Media Foundation lifecycle protected by RAII `ComGuard` and `MfGuard`.
        unsafe {
            let com_ok = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
            let _com_guard = ComGuard(com_ok);
            MFStartup(MF_VERSION, MFSTARTUP_NOSOCKET)
                .map_err(|e| format!("MFStartup failed: {e}"))?;
            let _mf_guard = MfGuard;

            let mut attrs: Option<IMFAttributes> = None;
            let _ = MFCreateAttributes(&mut attrs, 1);
            if let Some(a) = attrs.as_ref() {
                let _ = a.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1);
            }

            let writer =
                MFCreateSinkWriterFromURL(PCWSTR(wide_path.as_ptr()), None, attrs.as_ref())
                    .map_err(|e| format!("MFCreateSinkWriterFromURL failed: {e}"))?;

            // Output stream: H.264 video
            let out_type =
                MFCreateMediaType().map_err(|e| format!("MFCreateMediaType(out) failed: {e}"))?;
            out_type
                .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
                .map_err(|e| format!("SetGUID major failed: {e}"))?;
            out_type
                .SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264)
                .map_err(|e| format!("SetGUID H264 failed: {e}"))?;
            out_type
                .SetUINT32(&MF_MT_AVG_BITRATE, 4_000_000)
                .map_err(|e| format!("SetUINT32 bitrate failed: {e}"))?;
            out_type
                .SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)
                .map_err(|e| format!("SetUINT32 interlace failed: {e}"))?;
            out_type
                .SetUINT64(&MF_MT_FRAME_SIZE, pack_u32_pair(width, height))
                .map_err(|e| format!("SetUINT64 size failed: {e}"))?;
            out_type
                .SetUINT64(&MF_MT_FRAME_RATE, pack_u32_pair(FPS, 1))
                .map_err(|e| format!("SetUINT64 fps failed: {e}"))?;
            out_type
                .SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pack_u32_pair(1, 1))
                .map_err(|e| format!("SetUINT64 par failed: {e}"))?;

            let stream_idx = writer
                .AddStream(&out_type)
                .map_err(|e| format!("AddStream(H264) failed: {e}"))?;

            // Input stream: RGB32 (bottom-up 32bpp BGRA)
            let in_type =
                MFCreateMediaType().map_err(|e| format!("MFCreateMediaType(in) failed: {e}"))?;
            in_type
                .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
                .map_err(|e| format!("SetGUID in major failed: {e}"))?;
            in_type
                .SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)
                .map_err(|e| format!("SetGUID RGB32 failed: {e}"))?;
            in_type
                .SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)
                .map_err(|e| format!("SetUINT32 in interlace failed: {e}"))?;
            in_type
                .SetUINT64(&MF_MT_FRAME_SIZE, pack_u32_pair(width, height))
                .map_err(|e| format!("SetUINT64 in size failed: {e}"))?;
            in_type
                .SetUINT64(&MF_MT_FRAME_RATE, pack_u32_pair(FPS, 1))
                .map_err(|e| format!("SetUINT64 in fps failed: {e}"))?;
            in_type
                .SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pack_u32_pair(1, 1))
                .map_err(|e| format!("SetUINT64 in par failed: {e}"))?;

            writer
                .SetInputMediaType(stream_idx, &in_type, None)
                .map_err(|e| format!("SetInputMediaType(RGB32) failed: {e}"))?;

            writer
                .BeginWriting()
                .map_err(|e| format!("BeginWriting failed: {e}"))?;

            let row_stride = (width as usize) * 4;
            let frame_bytes = row_stride * (height as usize);
            let frame_period = Duration::from_millis(1000 / u64::from(FPS));
            let start = Instant::now();
            let mut frame_index: i64 = 0;
            let mut last_sec = 0u64;

            while !stop.load(Ordering::Acquire) && !cancel.is_cancelled() {
                let tick_start = Instant::now();
                let top_down_bgra = capture_bgra(abs_x, abs_y, width, height)?;

                let buffer = MFCreateMemoryBuffer(frame_bytes as u32)
                    .map_err(|e| format!("MFCreateMemoryBuffer failed: {e}"))?;
                let mut dst_ptr: *mut u8 = std::ptr::null_mut();
                buffer
                    .Lock(&mut dst_ptr, None, None)
                    .map_err(|e| format!("IMFMediaBuffer::Lock failed: {e}"))?;

                // Flip top-down BGRA into bottom-up RGB32 expected by Media Foundation.
                if !dst_ptr.is_null() {
                    for y in 0..(height as usize) {
                        let src_row = &top_down_bgra[y * row_stride..(y + 1) * row_stride];
                        let dst_y = (height as usize - 1) - y;
                        std::ptr::copy_nonoverlapping(
                            src_row.as_ptr(),
                            dst_ptr.add(dst_y * row_stride),
                            row_stride,
                        );
                    }
                }
                let _ = buffer.Unlock();
                buffer
                    .SetCurrentLength(frame_bytes as u32)
                    .map_err(|e| format!("SetCurrentLength failed: {e}"))?;

                let sample = MFCreateSample().map_err(|e| format!("MFCreateSample failed: {e}"))?;
                sample
                    .AddBuffer(&buffer)
                    .map_err(|e| format!("AddBuffer failed: {e}"))?;
                sample
                    .SetSampleTime(frame_index * FRAME_DURATION_100NS)
                    .map_err(|e| format!("SetSampleTime failed: {e}"))?;
                sample
                    .SetSampleDuration(FRAME_DURATION_100NS)
                    .map_err(|e| format!("SetSampleDuration failed: {e}"))?;

                writer
                    .WriteSample(stream_idx, &sample)
                    .map_err(|e| format!("WriteSample failed: {e}"))?;

                frame_index += 1;

                let elapsed = start.elapsed().as_secs();
                if elapsed != last_sec {
                    last_sec = elapsed;
                    publish_recording_tick(elapsed, "MP4", status, hub, app);
                }

                let spent = tick_start.elapsed();
                if spent < frame_period {
                    std::thread::sleep(frame_period - spent);
                }
            }

            writer
                .Finalize()
                .map_err(|e| format!("IMFSinkWriter::Finalize failed: {e}"))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::resolve_primary_browser_args;

    #[test]
    fn capture_overlay_inherits_island_additional_browser_args_from_config() -> Result<(), String> {
        let raw = include_str!("../tauri.conf.json");
        let cfg: tauri::utils::config::Config =
            serde_json::from_str(raw).map_err(|e| format!("invalid tauri.conf.json: {e}"))?;
        let resolved = resolve_primary_browser_args(&cfg.app.windows);
        let island_args = cfg
            .app
            .windows
            .iter()
            .find(|w| w.label == "island")
            .and_then(|w| w.additional_browser_args.as_deref());
        assert_eq!(resolved, island_args);
        assert!(
            resolved.is_some_and(|s| s.contains("--disable-features=")),
            "expected capture overlay to inherit primary island WebView2 additionalBrowserArgs"
        );
        Ok(())
    }
}
