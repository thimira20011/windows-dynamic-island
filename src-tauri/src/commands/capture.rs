//! Screen Capture Suite IPC commands: screenshot, raw PNG stream, OCR, QR, color picker, recording.

use std::sync::Arc;

use island_core::{
    CaptureMode, CaptureRect, CaptureSession, ColorSwatch, QrScanResult, RecordingFormat,
    RecordingStatus, ShelfItem,
};
use tauri::{AppHandle, State};

use crate::commands::add_paths_to_shelf;
use crate::state::AppState;

#[tauri::command]
pub async fn start_capture_tool(
    mode: CaptureMode,
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<(), String> {
    let capture = Arc::clone(&state.capture);
    let overlay = Arc::clone(&state.overlay);
    tokio::task::spawn_blocking(move || capture.begin_overlay_capture(&app, &overlay, mode))
        .await
        .map_err(|e| format!("capture task failed: {e}"))?
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
pub fn get_capture_session(state: State<'_, AppState>) -> Result<CaptureSession, String> {
    state.capture.get_session(&state.store)
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
pub fn get_capture_image(state: State<'_, AppState>) -> Result<tauri::ipc::Response, String> {
    let bytes = state.capture.take_png_bytes()?;
    Ok(tauri::ipc::Response::new(bytes))
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
pub fn cancel_capture_overlay(state: State<'_, AppState>, app: AppHandle) {
    state.capture.cancel_and_restore(&app, &state.overlay);
}

#[tauri::command]
pub async fn run_ocr_on_region(
    rect: CaptureRect,
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<String, String> {
    let capture = Arc::clone(&state.capture);
    let overlay = Arc::clone(&state.overlay);
    tokio::task::spawn_blocking(move || capture.ocr_region(rect, &app, &overlay))
        .await
        .map_err(|e| format!("OCR task failed: {e}"))?
}

#[tauri::command]
pub async fn scan_qr_on_region(
    rect: Option<CaptureRect>,
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<QrScanResult, String> {
    let capture = Arc::clone(&state.capture);
    let overlay = Arc::clone(&state.overlay);
    tokio::task::spawn_blocking(move || capture.scan_qr_region(rect, &app, &overlay))
        .await
        .map_err(|e| format!("QR task failed: {e}"))?
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
pub fn pick_screen_color(
    x: u32,
    y: u32,
    format: String,
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<(String, Vec<ColorSwatch>), String> {
    state
        .capture
        .pick_color(x, y, &format, &state.store, &app, &state.overlay)
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
pub fn list_color_swatches(state: State<'_, AppState>) -> Result<Vec<ColorSwatch>, String> {
    state
        .store
        .lock()
        .map_err(|_| "store lock poisoned".to_owned())?
        .list_color_swatches()
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn copy_annotated_png(
    png_data_url: String,
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<(), String> {
    let capture = Arc::clone(&state.capture);
    let overlay = Arc::clone(&state.overlay);
    tokio::task::spawn_blocking(move || capture.copy_annotated_png(&png_data_url, &app, &overlay))
        .await
        .map_err(|e| format!("copy PNG task failed: {e}"))?
}

#[tauri::command]
pub async fn save_annotated_png(
    png_data_url: String,
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<String, String> {
    let capture = Arc::clone(&state.capture);
    let overlay = Arc::clone(&state.overlay);
    tokio::task::spawn_blocking(move || capture.save_annotated_png(&png_data_url, &app, &overlay))
        .await
        .map_err(|e| format!("save PNG task failed: {e}"))?
}

#[tauri::command]
pub async fn send_annotated_png_to_shelf(
    png_data_url: String,
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<Vec<ShelfItem>, String> {
    let capture = Arc::clone(&state.capture);
    let overlay = Arc::clone(&state.overlay);
    let app_for_save = app.clone();
    let saved_path = tokio::task::spawn_blocking(move || {
        capture.save_annotated_png(&png_data_url, &app_for_save, &overlay)
    })
    .await
    .map_err(|e| format!("save PNG task failed: {e}"))??;

    add_paths_to_shelf(&[saved_path], &state.store, &state.activity, &app)
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
pub fn start_screen_recording(
    rect: Option<CaptureRect>,
    format: RecordingFormat,
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<RecordingStatus, String> {
    state.capture.start_recording(
        rect,
        format,
        &app,
        &state.overlay,
        &state.activity,
        &state.store,
        &state.cancel,
    )
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
pub fn stop_screen_recording(state: State<'_, AppState>) -> RecordingStatus {
    state.capture.stop_recording()
}
