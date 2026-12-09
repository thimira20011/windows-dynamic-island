//! Clipboard vault, text transform tools, Quick-Launch Dock, and File Shelf IPC commands.

use island_core::{
    ClipId, ClipboardItem, PinnedApp, ShelfItem, TextStats, TextTransformKind, analyze_text,
    transform_text,
};
use tauri::{AppHandle, Emitter, State};

use crate::commands::{add_paths_to_shelf, sync_shelf_activity};
use crate::state::AppState;
use crate::{clipboard_win, dock, shelf_ole};

const MAX_PASTE_TEXT_BYTES: usize = 128 * 1024;

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
pub fn list_clipboard(
    query: Option<String>,
    state: State<'_, AppState>,
) -> Result<Vec<ClipboardItem>, String> {
    state
        .store
        .lock()
        .map_err(|_| "store lock poisoned".to_owned())?
        .list_clipboard(query.as_deref(), 80)
        .map_err(|e| e.to_string())
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
pub fn paste_clipboard_item(text: String, state: State<'_, AppState>) -> Result<(), String> {
    if text.len() > MAX_PASTE_TEXT_BYTES {
        return Err("clipboard paste payload exceeds 128 KB limit".into());
    }
    if let Ok(mut overlay) = state.overlay.lock() {
        overlay.typing_focus = false;
    }
    clipboard_win::paste_text_without_stealing_focus(&text, &state.last_external_hwnd)
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
pub fn paste_clipboard_image(id: i64, state: State<'_, AppState>) -> Result<(), String> {
    let asset_path = {
        let store = state
            .store
            .lock()
            .map_err(|_| "store lock poisoned".to_owned())?;
        store
            .find_clipboard_asset_path(ClipId(id))
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "clipboard image asset not found".to_owned())?
    };
    if let Ok(mut overlay) = state.overlay.lock() {
        overlay.typing_focus = false;
    }
    clipboard_win::paste_image_file_without_stealing_focus(&asset_path, &state.last_external_hwnd)
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
pub fn toggle_clipboard_pin(
    id: i64,
    state: State<'_, AppState>,
) -> Result<Vec<ClipboardItem>, String> {
    let store = state
        .store
        .lock()
        .map_err(|_| "store lock poisoned".to_owned())?;
    store
        .toggle_clipboard_pin(ClipId(id))
        .map_err(|e| e.to_string())?;
    store.list_clipboard(None, 80).map_err(|e| e.to_string())
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
pub fn delete_clipboard_item(
    id: i64,
    state: State<'_, AppState>,
) -> Result<Vec<ClipboardItem>, String> {
    let store = state
        .store
        .lock()
        .map_err(|_| "store lock poisoned".to_owned())?;
    if let Ok(Some(asset_path)) = store.find_clipboard_asset_path(ClipId(id)) {
        let _ = std::fs::remove_file(asset_path);
    }
    store
        .delete_clipboard_item(ClipId(id))
        .map_err(|e| e.to_string())?;
    store.list_clipboard(None, 80).map_err(|e| e.to_string())
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
pub fn clear_unpinned_clipboard(state: State<'_, AppState>) -> Result<Vec<ClipboardItem>, String> {
    let (evicted_assets, items) = {
        let store = state
            .store
            .lock()
            .map_err(|_| "store lock poisoned".to_owned())?;
        let evicted = store
            .clear_unpinned_clipboard()
            .map_err(|e| e.to_string())?;
        let items = store.list_clipboard(None, 80).map_err(|e| e.to_string())?;
        (evicted, items)
    };
    for path in evicted_assets {
        let _ = std::fs::remove_file(path);
    }
    Ok(items)
}

#[tauri::command]
pub fn strip_clipboard_plain_text() -> Result<bool, String> {
    clipboard_win::strip_clipboard_to_plain_text()
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
pub fn transform_text_tool(input: String, kind: TextTransformKind) -> Result<String, String> {
    transform_text(&input, kind).map_err(|e| e.to_string())
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
pub fn analyze_text_tool(input: String) -> TextStats {
    analyze_text(&input)
}

#[tauri::command]
pub async fn pick_and_pin_app(state: State<'_, AppState>) -> Result<Vec<PinnedApp>, String> {
    let picked = tokio::task::spawn_blocking(|| {
        let (name, path) = dock::pick_app_file()?;
        let icon = dock::extract_icon_data_url(&path);
        Some((name, path, icon))
    })
    .await
    .map_err(|e| format!("file picker task failed: {e}"))?;

    let store = state
        .store
        .lock()
        .map_err(|_| "store lock poisoned".to_owned())?;

    if let Some((name, path, icon)) = picked {
        store
            .add_pinned_app(&name, &path, icon.as_deref())
            .map_err(|e| e.to_string())?;
    }

    store.list_pinned_apps().map_err(|e| e.to_string())
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
pub fn launch_pinned_app(id: i64, state: State<'_, AppState>) -> Result<(), String> {
    let target_path = {
        let store = state
            .store
            .lock()
            .map_err(|_| "store lock poisoned".to_owned())?;
        store
            .find_pinned_app_path(id)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "pinned app not found".to_owned())?
    };
    dock::launch_app(&target_path)
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
pub fn remove_pinned_app(id: i64, state: State<'_, AppState>) -> Result<Vec<PinnedApp>, String> {
    let store = state
        .store
        .lock()
        .map_err(|_| "store lock poisoned".to_owned())?;
    store.remove_pinned_app(id).map_err(|e| e.to_string())?;
    store.list_pinned_apps().map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn pick_and_add_shelf_files(
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<Vec<ShelfItem>, String> {
    let picked = tokio::task::spawn_blocking(shelf_ole::pick_shelf_files)
        .await
        .map_err(|e| format!("file picker failed: {e}"))?;
    if picked.is_empty() {
        let guard = state
            .store
            .lock()
            .map_err(|_| "store lock poisoned".to_owned())?;
        return guard.list_shelf_items().map_err(|e| e.to_string());
    }
    add_paths_to_shelf(&picked, &state.store, &state.activity, &app)
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
pub fn remove_shelf_item(
    id: i64,
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<Vec<ShelfItem>, String> {
    let items = {
        let store = state
            .store
            .lock()
            .map_err(|_| "store lock poisoned".to_owned())?;
        store.remove_shelf_item(id).map_err(|e| e.to_string())?;
        store.list_shelf_items().map_err(|e| e.to_string())?
    };
    sync_shelf_activity(&state.activity, items.len());
    let _ = app.emit("island://shelf-update", &items);
    Ok(items)
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
pub fn clear_shelf_items(
    state: State<'_, AppState>,
    app: AppHandle,
) -> Result<Vec<ShelfItem>, String> {
    {
        let store = state
            .store
            .lock()
            .map_err(|_| "store lock poisoned".to_owned())?;
        store.clear_shelf_items().map_err(|e| e.to_string())?;
    }
    sync_shelf_activity(&state.activity, 0);
    let empty: Vec<ShelfItem> = Vec::new();
    let _ = app.emit("island://shelf-update", &empty);
    Ok(empty)
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
pub fn reveal_shelf_item(id: i64, state: State<'_, AppState>) -> Result<(), String> {
    let path = {
        let store = state
            .store
            .lock()
            .map_err(|_| "store lock poisoned".to_owned())?;
        store
            .find_shelf_item_path(id)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "shelf item not found".to_owned())?
    };
    shelf_ole::reveal_in_explorer(&path)
}

#[expect(
    clippy::needless_pass_by_value,
    reason = "tauri::command macro requires owned command parameters"
)]
#[tauri::command]
pub fn start_shelf_drag(id: i64, state: State<'_, AppState>) -> Result<(), String> {
    let path = {
        let store = state
            .store
            .lock()
            .map_err(|_| "store lock poisoned".to_owned())?;
        store
            .find_shelf_item_path(id)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| "shelf item not found".to_owned())?
    };
    shelf_ole::start_native_drag_out(&path)
}
