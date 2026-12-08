//! Windows DPAPI (`CryptProtectData` / `CryptUnprotectData`) local secret encryption vault.
//!
//! Encrypts user-supplied BYOK AI API keys tied to the current Windows user account so secrets
//! are never stored as plaintext in SQLite and never logged.

/// Encrypts `plaintext` with Windows DPAPI (current-user scope, no UI prompt) and returns base64.
pub fn encrypt_secret(plaintext: &str) -> Result<String, String> {
    #[cfg(windows)]
    {
        win32::dpapi_encrypt(plaintext)
    }
    #[cfg(not(windows))]
    {
        let _ = plaintext;
        Err("DPAPI secret encryption is only supported on Windows".into())
    }
}

/// Decrypts a base64 DPAPI ciphertext previously produced by [`encrypt_secret`].
pub fn decrypt_secret(ciphertext_b64: &str) -> Result<String, String> {
    #[cfg(windows)]
    {
        win32::dpapi_decrypt(ciphertext_b64)
    }
    #[cfg(not(windows))]
    {
        let _ = ciphertext_b64;
        Err("DPAPI secret decryption is only supported on Windows".into())
    }
}

#[cfg(windows)]
mod win32 {
    use std::ffi::c_void;

    use base64::Engine as _;
    use base64::engine::general_purpose::STANDARD as BASE64;
    use windows::Win32::Foundation::{HLOCAL, LocalFree};
    use windows::Win32::Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
    };
    use windows::core::PCWSTR;

    struct LocalFreeGuard(*mut u8);

    impl Drop for LocalFreeGuard {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: `self.0` was allocated by Windows DPAPI (`LocalAlloc`) and must be freed via `LocalFree`.
                unsafe {
                    let _ = LocalFree(Some(HLOCAL(self.0.cast::<c_void>())));
                }
            }
        }
    }

    pub fn dpapi_encrypt(plaintext: &str) -> Result<String, String> {
        let mut input = plaintext.as_bytes().to_vec();
        let in_blob = CRYPT_INTEGER_BLOB {
            cbData: input.len() as u32,
            pbData: input.as_mut_ptr(),
        };
        let mut out_blob = CRYPT_INTEGER_BLOB::default();
        let descr: Vec<u16> = "WindowsDynamicIslandKey"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();

        // SAFETY: `in_blob` points to valid `input` bytes; `out_blob.pbData` is freed via `LocalFreeGuard`.
        unsafe {
            CryptProtectData(
                &in_blob,
                PCWSTR(descr.as_ptr()),
                None,
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out_blob,
            )
            .map_err(|e| format!("DPAPI CryptProtectData failed: {e}"))?;
        }
        let _guard = LocalFreeGuard(out_blob.pbData);

        if out_blob.pbData.is_null() || out_blob.cbData == 0 {
            return Err("DPAPI returned empty ciphertext".into());
        }

        // SAFETY: `out_blob.pbData` holds `out_blob.cbData` valid ciphertext bytes until `_guard` drops.
        let encrypted =
            unsafe { std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize) };
        Ok(BASE64.encode(encrypted))
    }

    pub fn dpapi_decrypt(ciphertext_b64: &str) -> Result<String, String> {
        let mut raw = BASE64
            .decode(ciphertext_b64.trim())
            .map_err(|e| format!("invalid encrypted key encoding: {e}"))?;
        let in_blob = CRYPT_INTEGER_BLOB {
            cbData: raw.len() as u32,
            pbData: raw.as_mut_ptr(),
        };
        let mut out_blob = CRYPT_INTEGER_BLOB::default();

        // SAFETY: `in_blob` points to valid decoded bytes; `out_blob.pbData` is freed via `LocalFreeGuard`.
        unsafe {
            CryptUnprotectData(
                &in_blob,
                None,
                None,
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out_blob,
            )
            .map_err(|e| format!("DPAPI CryptUnprotectData failed: {e}"))?;
        }
        let _guard = LocalFreeGuard(out_blob.pbData);

        if out_blob.pbData.is_null() {
            return Ok(String::new());
        }

        // SAFETY: `out_blob.pbData` contains `out_blob.cbData` decrypted UTF-8 bytes.
        let decrypted =
            unsafe { std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize) };
        String::from_utf8(decrypted.to_vec())
            .map_err(|e| format!("decrypted secret is not valid UTF-8: {e}"))
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn dpapi_encrypt_decrypt_roundtrip_succeeds() -> Result<(), String> {
        let secret = "sk-test-dynamic-island-12345";
        let enc = encrypt_secret(secret)?;
        assert_ne!(enc, secret);
        assert!(!enc.contains("dynamic-island"));
        let dec = decrypt_secret(&enc)?;
        assert_eq!(dec, secret);
        Ok(())
    }
}
