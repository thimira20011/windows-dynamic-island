//! Quick App Launcher Dock: native Win32 icon extraction (`SHGetFileInfoW`),
//! default Windows utility seeding, file picker, and non-blocking app launch.

use std::path::Path;

use island_core::IslandStore;

/// Seeds useful Windows defaults into `pinned_apps` if the dock is empty on first launch.
pub fn seed_defaults_if_empty(store: &IslandStore) {
    let Ok(existing) = store.list_pinned_apps() else {
        return;
    };
    if !existing.is_empty() {
        return;
    }

    #[cfg(windows)]
    {
        let candidates = [
            ("Explorer", r"C:\Windows\explorer.exe"),
            ("Notepad", r"C:\Windows\System32\notepad.exe"),
            (
                "PowerShell",
                r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe",
            ),
            ("Task Manager", r"C:\Windows\System32\Taskmgr.exe"),
            ("Calculator", r"C:\Windows\System32\calc.exe"),
        ];

        for (name, path) in candidates {
            if Path::new(path).exists() {
                let icon = extract_icon_data_url(path);
                let _ = store.add_pinned_app(name, path, icon.as_deref());
            }
        }
    }
}

/// Extracts a 32x32 PNG data URI from a Windows executable or shortcut icon (cached in SQLite).
#[must_use]
pub fn extract_icon_data_url(path: &str) -> Option<String> {
    #[cfg(windows)]
    {
        win32::extract_icon_png_data_url(path)
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        None
    }
}

/// Opens a native Windows file picker (`*.exe;*.lnk`) returning `(display_name, full_path)`.
#[must_use]
pub fn pick_app_file() -> Option<(String, String)> {
    #[cfg(windows)]
    {
        win32::open_exe_picker()
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// Opens a native Windows Save dialog for exporting a JSON profile backup.
#[must_use]
pub fn pick_save_json_file() -> Option<String> {
    #[cfg(windows)]
    {
        win32::save_json_picker()
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// Opens a native Windows Open dialog for importing a JSON profile backup.
#[must_use]
pub fn pick_open_json_file() -> Option<String> {
    #[cfg(windows)]
    {
        win32::open_json_picker()
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// Launches a pinned application path cleanly without blocking the UI thread.
pub fn launch_app(path: &str) -> Result<(), String> {
    let trimmed = validate_local_launch_path(path)?;
    #[cfg(windows)]
    {
        win32::shell_launch(trimmed)
    }
    #[cfg(not(windows))]
    {
        let _ = trimmed;
        Ok(())
    }
}

fn validate_local_launch_path(path: &str) -> Result<&str, String> {
    let trimmed = path.trim();
    if trimmed.is_empty()
        || trimmed.starts_with(r"\\")
        || trimmed.starts_with("//")
        || trimmed.contains("://")
    {
        return Err("refused to launch non-local or URI target".into());
    }
    let target_path = Path::new(trimmed);
    if !target_path.is_absolute() || !target_path.is_file() {
        return Err("pinned application file does not exist locally".into());
    }
    Ok(trimmed)
}

#[cfg(windows)]
mod win32 {
    use std::ffi::c_void;
    use std::io::Cursor;
    use std::mem::size_of;
    use std::path::Path;

    use base64::Engine as _;
    use image::{ImageFormat, RgbaImage};
    use windows::Win32::Graphics::Gdi::{
        BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC,
        DeleteObject, GetDIBits, GetObjectW, HGDIOBJ,
    };
    use windows::Win32::UI::Controls::Dialogs::{
        GetOpenFileNameW, GetSaveFileNameW, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR,
        OFN_OVERWRITEPROMPT, OFN_PATHMUSTEXIST, OPENFILENAMEW,
    };
    use windows::Win32::UI::Shell::{
        SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON, SHGetFileInfoW, ShellExecuteW,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        DestroyIcon, GetIconInfo, HICON, ICONINFO, SW_SHOWNORMAL,
    };
    use windows::core::{PCWSTR, PWSTR};

    struct HiconGuard(HICON);

    impl Drop for HiconGuard {
        fn drop(&mut self) {
            if !self.0.0.is_null() {
                // SAFETY: `self.0` was acquired from `SHGetFileInfoW`.
                unsafe {
                    let _ = DestroyIcon(self.0);
                }
            }
        }
    }

    pub fn extract_icon_png_data_url(path: &str) -> Option<String> {
        let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
        let mut sfi = SHFILEINFOW::default();

        // SAFETY: `SHGetFileInfoW` writes icon handle into stack-allocated `SHFILEINFOW`.
        let res = unsafe {
            SHGetFileInfoW(
                PCWSTR(wide.as_ptr()),
                windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES(0),
                Some(&mut sfi),
                size_of::<SHFILEINFOW>() as u32,
                SHGFI_ICON | SHGFI_LARGEICON,
            )
        };
        if res == 0 || sfi.hIcon.0.is_null() {
            return None;
        }
        let _icon_guard = HiconGuard(sfi.hIcon);

        let mut icon_info = ICONINFO::default();
        // SAFETY: `sfi.hIcon` is valid; `GetIconInfo` populates color/mask HBITMAP handles.
        if unsafe { GetIconInfo(sfi.hIcon, &mut icon_info) }.is_err() {
            return None;
        }

        let rgba = read_hbitmap_rgba(&icon_info);

        // SAFETY: Free bitmaps allocated by `GetIconInfo`.
        unsafe {
            if !icon_info.hbmColor.0.is_null() {
                let _ = DeleteObject(HGDIOBJ(icon_info.hbmColor.0));
            }
            if !icon_info.hbmMask.0.is_null() {
                let _ = DeleteObject(HGDIOBJ(icon_info.hbmMask.0));
            }
        }

        let (width, height, pixels) = rgba?;
        let img = RgbaImage::from_raw(width, height, pixels)?;
        let mut png_bytes = Vec::with_capacity(2048);
        img.write_to(&mut Cursor::new(&mut png_bytes), ImageFormat::Png)
            .ok()?;

        let b64 = base64::engine::general_purpose::STANDARD.encode(&png_bytes);
        Some(format!("data:image/png;base64,{b64}"))
    }

    fn read_hbitmap_rgba(icon_info: &ICONINFO) -> Option<(u32, u32, Vec<u8>)> {
        if icon_info.hbmColor.0.is_null() {
            return None;
        }
        let mut bm = BITMAP::default();
        // SAFETY: Querying dimensions of valid `hbmColor`.
        let got = unsafe {
            GetObjectW(
                HGDIOBJ(icon_info.hbmColor.0),
                size_of::<BITMAP>() as i32,
                Some((&raw mut bm).cast::<c_void>()),
            )
        };
        if got == 0 || bm.bmWidth <= 0 || bm.bmHeight <= 0 {
            return None;
        }

        let w = bm.bmWidth as u32;
        let h = bm.bmHeight as u32;
        let mut bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: bm.bmWidth,
                biHeight: -bm.bmHeight, // top-down DIB
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };

        let mut buf = vec![0u8; (w * h * 4) as usize];
        // SAFETY: Creating memory DC and reading 32-bit BGRA pixels into `buf` of exact size `w*h*4`.
        let lines = unsafe {
            let hdc = CreateCompatibleDC(None);
            if hdc.0.is_null() {
                return None;
            }
            let copied = GetDIBits(
                hdc,
                icon_info.hbmColor,
                0,
                h,
                Some(buf.as_mut_ptr().cast::<c_void>()),
                &mut bmi,
                DIB_RGB_COLORS,
            );
            let _ = DeleteDC(hdc);
            copied
        };
        if lines == 0 {
            return None;
        }

        // Convert BGRA -> RGBA and handle icons lacking an explicit alpha channel.
        let mut any_alpha = false;
        for chunk in buf.chunks_exact_mut(4) {
            chunk.swap(0, 2);
            if chunk[3] != 0 {
                any_alpha = true;
            }
        }
        if !any_alpha {
            for chunk in buf.chunks_exact_mut(4) {
                if chunk[0] != 0 || chunk[1] != 0 || chunk[2] != 0 {
                    chunk[3] = 255;
                }
            }
        }

        Some((w, h, buf))
    }

    pub fn open_exe_picker() -> Option<(String, String)> {
        let mut file_buf = vec![0u16; 1024];
        let filter: Vec<u16> = "Applications (*.exe;*.lnk)\0*.exe;*.lnk\0All Files (*.*)\0*.*\0\0"
            .encode_utf16()
            .collect();
        let title: Vec<u16> = "Pin Application to Dynamic Island\0"
            .encode_utf16()
            .collect();

        let mut ofn = OPENFILENAMEW {
            lStructSize: size_of::<OPENFILENAMEW>() as u32,
            lpstrFilter: PCWSTR(filter.as_ptr()),
            lpstrFile: PWSTR(file_buf.as_mut_ptr()),
            nMaxFile: file_buf.len() as u32,
            lpstrTitle: PCWSTR(title.as_ptr()),
            Flags: OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR,
            ..Default::default()
        };

        // SAFETY: `ofn` points to live stack/heap UTF-16 buffers with valid lengths.
        let ok = unsafe { GetOpenFileNameW(&mut ofn) }.as_bool();
        if !ok {
            return None;
        }
        let end = file_buf
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(file_buf.len());
        let full_path = String::from_utf16_lossy(&file_buf[..end]);
        let name = Path::new(&full_path)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("App")
            .to_owned();
        Some((name, full_path))
    }

    pub fn save_json_picker() -> Option<String> {
        let mut file_buf = vec![0u16; 1024];
        let default_name: Vec<u16> = "windows-dynamic-island-backup.json\0"
            .encode_utf16()
            .collect();
        file_buf[..default_name.len()].copy_from_slice(&default_name);
        let filter: Vec<u16> = "JSON Backup (*.json)\0*.json\0All Files (*.*)\0*.*\0\0"
            .encode_utf16()
            .collect();
        let def_ext: Vec<u16> = "json\0".encode_utf16().collect();
        let title: Vec<u16> = "Export Windows Dynamic Island Backup\0"
            .encode_utf16()
            .collect();

        let mut ofn = OPENFILENAMEW {
            lStructSize: size_of::<OPENFILENAMEW>() as u32,
            lpstrFilter: PCWSTR(filter.as_ptr()),
            lpstrFile: PWSTR(file_buf.as_mut_ptr()),
            nMaxFile: file_buf.len() as u32,
            lpstrTitle: PCWSTR(title.as_ptr()),
            lpstrDefExt: PCWSTR(def_ext.as_ptr()),
            Flags: OFN_OVERWRITEPROMPT | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR,
            ..Default::default()
        };

        // SAFETY: `ofn` points to live UTF-16 buffers with valid sizes.
        let ok = unsafe { GetSaveFileNameW(&mut ofn) }.as_bool();
        if !ok {
            return None;
        }
        let end = file_buf
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(file_buf.len());
        Some(String::from_utf16_lossy(&file_buf[..end]))
    }

    pub fn open_json_picker() -> Option<String> {
        let mut file_buf = vec![0u16; 1024];
        let filter: Vec<u16> = "JSON Backup (*.json)\0*.json\0All Files (*.*)\0*.*\0\0"
            .encode_utf16()
            .collect();
        let title: Vec<u16> = "Import Windows Dynamic Island Backup\0"
            .encode_utf16()
            .collect();

        let mut ofn = OPENFILENAMEW {
            lStructSize: size_of::<OPENFILENAMEW>() as u32,
            lpstrFilter: PCWSTR(filter.as_ptr()),
            lpstrFile: PWSTR(file_buf.as_mut_ptr()),
            nMaxFile: file_buf.len() as u32,
            lpstrTitle: PCWSTR(title.as_ptr()),
            Flags: OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR,
            ..Default::default()
        };

        // SAFETY: `ofn` points to live UTF-16 buffers with valid sizes.
        let ok = unsafe { GetOpenFileNameW(&mut ofn) }.as_bool();
        if !ok {
            return None;
        }
        let end = file_buf
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(file_buf.len());
        Some(String::from_utf16_lossy(&file_buf[..end]))
    }

    pub fn shell_launch(path: &str) -> Result<(), String> {
        let op: Vec<u16> = "open\0".encode_utf16().collect();
        let target: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
        // SAFETY: `op` and `target` are null-terminated UTF-16 strings.
        let res = unsafe {
            ShellExecuteW(
                None,
                PCWSTR(op.as_ptr()),
                PCWSTR(target.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            )
        };
        if (res.0 as isize) <= 32 {
            return Err(format!("ShellExecuteW failed with code {:?}", res.0));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::validate_local_launch_path;

    #[test]
    fn launch_path_validator_blocks_uris_unc_and_relative_paths() {
        assert!(validate_local_launch_path("").is_err());
        assert!(validate_local_launch_path("https://example.com").is_err());
        assert!(validate_local_launch_path("ms-msdt://payload").is_err());
        assert!(validate_local_launch_path(r"\\attacker\share\evil.exe").is_err());
        assert!(validate_local_launch_path("notepad.exe").is_err());
        assert!(
            validate_local_launch_path(r"C:\nonexistent\definitely_missing_12345.exe").is_err()
        );
    }
}
