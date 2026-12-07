//! Windows Login Startup toggle via `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`.

/// Enables or disables automatic launch at Windows sign-in for the current executable.
pub fn set_launch_at_login(enabled: bool) -> Result<(), String> {
    #[cfg(windows)]
    {
        win32::set_run_key(enabled)
    }
    #[cfg(not(windows))]
    {
        let _ = enabled;
        Ok(())
    }
}

#[cfg(windows)]
mod win32 {
    use windows::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE, REG_SZ, RegCloseKey, RegDeleteValueW,
        RegOpenKeyExW, RegSetValueExW,
    };
    use windows::core::PCWSTR;

    const RUN_SUBKEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
    const APP_VALUE_NAME: &str = "WindowsDynamicIsland";

    struct RegKeyGuard(HKEY);

    impl Drop for RegKeyGuard {
        fn drop(&mut self) {
            // SAFETY: `self.0` is an open HKEY acquired from `RegOpenKeyExW`.
            unsafe {
                let _ = RegCloseKey(self.0);
            }
        }
    }

    pub fn set_run_key(enabled: bool) -> Result<(), String> {
        let subkey_w = to_wide(RUN_SUBKEY);
        let value_name_w = to_wide(APP_VALUE_NAME);
        let mut hkey = HKEY::default();

        // SAFETY: `subkey_w` is null-terminated UTF-16; `hkey` receives the opened handle.
        let open_err = unsafe {
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(subkey_w.as_ptr()),
                Some(0),
                KEY_SET_VALUE,
                &mut hkey,
            )
        };
        if open_err.is_err() {
            return Err(format!("failed to open startup registry key: {open_err:?}"));
        }
        let _guard = RegKeyGuard(hkey);

        if enabled {
            let exe_path = std::env::current_exe()
                .map_err(|e| format!("failed to resolve current executable path: {e}"))?;
            let quoted = format!("\"{}\"", exe_path.display());
            let data_w = to_wide(&quoted);
            let data_bytes: &[u8] = {
                // SAFETY: `data_w` is a contiguous `Vec<u16>`; reinterpreting as bytes of exact
                // length `data_w.len() * 2` for `RegSetValueExW` with `REG_SZ` is well-aligned and in-bounds.
                unsafe {
                    std::slice::from_raw_parts(
                        data_w.as_ptr().cast::<u8>(),
                        data_w.len() * size_of::<u16>(),
                    )
                }
            };

            // SAFETY: `hkey` is open with `KEY_SET_VALUE`; `value_name_w` and `data_bytes` are valid.
            let set_err = unsafe {
                RegSetValueExW(
                    hkey,
                    PCWSTR(value_name_w.as_ptr()),
                    Some(0),
                    REG_SZ,
                    Some(data_bytes),
                )
            };
            if set_err.is_err() {
                return Err(format!(
                    "failed to write startup registry value: {set_err:?}"
                ));
            }
        } else {
            // SAFETY: `hkey` is open with `KEY_SET_VALUE`; deleting a non-existent value is harmless.
            let _ = unsafe { RegDeleteValueW(hkey, PCWSTR(value_name_w.as_ptr())) };
        }

        Ok(())
    }

    fn to_wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }
}
