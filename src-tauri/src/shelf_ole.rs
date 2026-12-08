//! Native Windows Drag-and-Drop File Shelf helpers:
//! - Multi-select local file picker (`GetOpenFileNameW`)
//! - Native Windows OLE drag-out (`SHCreateDataObject` + `IDropSource` + `DoDragDrop`)
//!   so staged shelf files drag directly into Explorer, browsers, Discord, Slack, or editors
//! - Secure local path validation & Reveal in Explorer (`explorer.exe /select`)

use std::path::Path;

/// Validates a local file/folder path for staging on the File Shelf and returns `(display_name, size_bytes)`.
#[must_use]
pub fn inspect_local_shelf_path(raw_path: &str) -> Option<(String, String, u64)> {
    let trimmed = raw_path.trim();
    if trimmed.is_empty()
        || trimmed.starts_with(r"\\")
        || trimmed.starts_with("//")
        || trimmed.contains("://")
    {
        return None;
    }
    let path = Path::new(trimmed);
    if !path.is_absolute() || !path.exists() {
        return None;
    }
    let display_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or(trimmed)
        .to_owned();
    // Avoid recursive folder walking on drop to keep staging instant (O(1) syscall).
    let size_bytes = if path.is_file() {
        std::fs::metadata(path).map(|m| m.len()).unwrap_or(0)
    } else {
        0
    };
    Some((trimmed.to_owned(), display_name, size_bytes))
}

/// Opens a native multi-select Windows file picker returning chosen local file paths.
#[must_use]
pub fn pick_shelf_files() -> Vec<String> {
    #[cfg(windows)]
    {
        win32::open_multi_file_picker()
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

/// Opens Windows Explorer with the staged file highlighted.
pub fn reveal_in_explorer(path: &str) -> Result<(), String> {
    let (clean, _, _) =
        inspect_local_shelf_path(path).ok_or_else(|| "file no longer exists locally".to_owned())?;

    #[cfg(windows)]
    {
        std::process::Command::new("explorer.exe")
            .arg(format!("/select,{clean}"))
            .spawn()
            .map_err(|e| format!("failed to open Explorer: {e}"))?;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = clean;
        Ok(())
    }
}

/// Initiates a native Windows OLE `DoDragDrop` drag-out operation for a staged local file.
///
/// Spawns a dedicated STA OLE thread so the Tauri async runtime is never blocked.
pub fn start_native_drag_out(path: &str) -> Result<(), String> {
    let (clean, _, _) =
        inspect_local_shelf_path(path).ok_or_else(|| "file no longer exists locally".to_owned())?;

    #[cfg(windows)]
    {
        std::thread::Builder::new()
            .name("island-ole-drag".into())
            .spawn(move || {
                if let Err(err) = win32::run_ole_file_drag(&clean) {
                    tracing::warn!(error = %err, "native OLE file drag-out finished with warning");
                }
            })
            .map_err(|e| format!("failed to spawn OLE drag thread: {e}"))?;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = clean;
        Ok(())
    }
}

#[cfg(windows)]
mod win32 {
    use std::mem::size_of;
    use std::path::PathBuf;

    use windows::Win32::Foundation::{
        DRAGDROP_S_CANCEL, DRAGDROP_S_DROP, DRAGDROP_S_USEDEFAULTCURSORS, S_OK,
    };
    use windows::Win32::System::Com::IDataObject;
    use windows::Win32::System::Ole::{
        DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_NONE, DoDragDrop, IDropSource,
        IDropSource_Impl, OleInitialize, OleUninitialize,
    };
    use windows::Win32::System::SystemServices::{MK_LBUTTON, MODIFIERKEYS_FLAGS};
    use windows::Win32::UI::Controls::Dialogs::{
        GetOpenFileNameW, OFN_ALLOWMULTISELECT, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR,
        OFN_PATHMUSTEXIST, OPENFILENAMEW,
    };
    use windows::Win32::UI::Shell::Common::ITEMIDLIST;
    use windows::Win32::UI::Shell::{
        ILClone, ILFindLastID, ILFree, ILRemoveLastID, SHCreateDataObject, SHParseDisplayName,
    };
    use windows::core::{BOOL, HRESULT, PCWSTR, PWSTR, implement};

    struct OleGuard(bool);

    impl Drop for OleGuard {
        fn drop(&mut self) {
            if self.0 {
                // SAFETY: Paired with a successful `OleInitialize` on this dedicated STA thread.
                unsafe {
                    OleUninitialize();
                }
            }
        }
    }

    struct PidlGuard(*mut ITEMIDLIST);

    impl Drop for PidlGuard {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: `self.0` is an `ITEMIDLIST` allocated by `SHParseDisplayName` or `ILClone`.
                unsafe {
                    ILFree(Some(self.0.cast_const()));
                }
            }
        }
    }

    #[implement(IDropSource)]
    struct ShelfDropSource;

    impl IDropSource_Impl for ShelfDropSource_Impl {
        fn QueryContinueDrag(
            &self,
            fescapepressed: BOOL,
            grfkeystate: MODIFIERKEYS_FLAGS,
        ) -> HRESULT {
            if fescapepressed.as_bool() {
                return DRAGDROP_S_CANCEL;
            }
            if (grfkeystate.0 & MK_LBUTTON.0) == 0 {
                return DRAGDROP_S_DROP;
            }
            S_OK
        }

        fn GiveFeedback(&self, _dweffect: DROPEFFECT) -> HRESULT {
            DRAGDROP_S_USEDEFAULTCURSORS
        }
    }

    pub fn run_ole_file_drag(path: &str) -> Result<(), String> {
        // SAFETY: Dedicated STA thread initializes OLE once before creating Shell data objects.
        let ole_ok = unsafe { OleInitialize(None) }.is_ok();
        if !ole_ok {
            return Err("OleInitialize failed".into());
        }
        let _ole_guard = OleGuard(true);

        let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
        let mut full_pidl: *mut ITEMIDLIST = std::ptr::null_mut();

        // SAFETY: `wide` is null-terminated UTF-16; `SHParseDisplayName` writes an owned PIDL.
        unsafe {
            SHParseDisplayName(PCWSTR(wide.as_ptr()), None, &mut full_pidl, 0, None)
                .map_err(|e| format!("SHParseDisplayName failed: {e}"))?;
        }
        if full_pidl.is_null() {
            return Err("SHParseDisplayName returned null PIDL".into());
        }
        let full_guard = PidlGuard(full_pidl);

        // SAFETY: Cloning `full_pidl` and removing its last segment yields the parent folder PIDL.
        let parent_pidl = unsafe { ILClone(full_guard.0.cast_const()) };
        if parent_pidl.is_null() {
            return Err("ILClone failed".into());
        }
        let parent_guard = PidlGuard(parent_pidl);
        // SAFETY: `parent_guard.0` is a valid cloned PIDL.
        let removed = unsafe { ILRemoveLastID(Some(parent_guard.0)) }.as_bool();
        if !removed {
            return Err("ILRemoveLastID failed".into());
        }

        // SAFETY: `ILFindLastID` returns a non-owning pointer to the relative child PIDL inside `full_guard.0`.
        let child_pidl: *const ITEMIDLIST =
            unsafe { ILFindLastID(full_guard.0.cast_const()) }.cast_const();
        if child_pidl.is_null() {
            return Err("ILFindLastID returned null".into());
        }

        let children = [child_pidl];
        // SAFETY: Both `parent_guard.0` and `child_pidl` remain alive for the `SHCreateDataObject` call.
        let data_obj: IDataObject = unsafe {
            SHCreateDataObject(Some(parent_guard.0.cast_const()), Some(&children), None)
                .map_err(|e| format!("SHCreateDataObject failed: {e}"))?
        };

        let drop_source: IDropSource = ShelfDropSource.into();
        let mut effect = DROPEFFECT_NONE;

        // SAFETY: Valid COM `IDataObject` and `IDropSource` on this OLE-initialized STA thread.
        let hr = unsafe {
            DoDragDrop(
                &data_obj,
                &drop_source,
                DROPEFFECT_COPY | DROPEFFECT_LINK,
                &mut effect,
            )
        };
        if hr.is_err() && hr != DRAGDROP_S_DROP && hr != DRAGDROP_S_CANCEL {
            return Err(format!("DoDragDrop returned {hr:?}"));
        }
        Ok(())
    }

    pub fn open_multi_file_picker() -> Vec<String> {
        let mut file_buf = vec![0u16; 32_768];
        let filter: Vec<u16> = "All Files (*.*)\0*.*\0\0".encode_utf16().collect();
        let title: Vec<u16> = "Add Files to Dynamic Island Shelf\0"
            .encode_utf16()
            .collect();

        let mut ofn = OPENFILENAMEW {
            lStructSize: size_of::<OPENFILENAMEW>() as u32,
            lpstrFilter: PCWSTR(filter.as_ptr()),
            lpstrFile: PWSTR(file_buf.as_mut_ptr()),
            nMaxFile: file_buf.len() as u32,
            lpstrTitle: PCWSTR(title.as_ptr()),
            Flags: OFN_EXPLORER
                | OFN_ALLOWMULTISELECT
                | OFN_FILEMUSTEXIST
                | OFN_PATHMUSTEXIST
                | OFN_NOCHANGEDIR,
            ..Default::default()
        };

        // SAFETY: `ofn` references live UTF-16 buffers with valid capacity.
        if !unsafe { GetOpenFileNameW(&mut ofn) }.as_bool() {
            return Vec::new();
        }

        parse_multi_select_buffer(&file_buf)
    }

    fn parse_multi_select_buffer(buf: &[u16]) -> Vec<String> {
        let mut segments: Vec<String> = Vec::new();
        let mut start = 0usize;
        for (idx, &ch) in buf.iter().enumerate() {
            if ch == 0 {
                if idx == start {
                    break; // Double NUL terminates multi-select buffer.
                }
                segments.push(String::from_utf16_lossy(&buf[start..idx]));
                start = idx + 1;
            }
        }
        match segments.len() {
            0 => Vec::new(),
            1 => segments,
            _ => {
                let dir = PathBuf::from(&segments[0]);
                segments[1..]
                    .iter()
                    .map(|name| dir.join(name).to_string_lossy().into_owned())
                    .collect()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::inspect_local_shelf_path;

    #[test]
    fn shelf_path_inspector_blocks_unc_uris_and_missing_paths() {
        assert!(inspect_local_shelf_path("").is_none());
        assert!(inspect_local_shelf_path("https://example.com/a.pdf").is_none());
        assert!(inspect_local_shelf_path(r"\\server\share\file.txt").is_none());
        assert!(inspect_local_shelf_path("relative/path.txt").is_none());
        assert!(inspect_local_shelf_path(r"C:\nonexistent\missing_shelf_12345.txt").is_none());
    }
}
