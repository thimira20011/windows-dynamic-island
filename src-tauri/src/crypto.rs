//! Windows DPAPI (`CryptProtectData` / `CryptUnprotectData`) local secret encryption vault.
//!
//! Encrypts user-supplied BYOK AI API keys tied to the current Windows user account AND an
//! application-specific entropy tag so secrets are never stored as plaintext in SQLite, cannot be
//! trivially unwrapped by unrelated processes without matching entropy, and are zeroized from
//! heap buffers immediately after use.

/// Encrypts `plaintext` with Windows DPAPI (current-user scope + app entropy) and returns base64.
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

/// Decrypts a base64 DPAPI ciphertext previously produced by [`encrypt_secret`], with seamless
/// migration fallback for v1.0.0 ciphertexts encrypted without optional entropy.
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

    /// Application-specific DPAPI optional entropy isolating Island secrets from generic calls.
    const APP_ENTROPY: &[u8] = b"dev.thimira.windows-dynamic-island:dpapi:v1";

    struct LocalFreeZeroGuard {
        ptr: *mut u8,
        len: usize,
        zero_on_drop: bool,
    }

    impl Drop for LocalFreeZeroGuard {
        fn drop(&mut self) {
            if !self.ptr.is_null() {
                // SAFETY: `self.ptr` was allocated by Windows DPAPI (`LocalAlloc`) with length
                // `self.len` and must be freed via `LocalFree`. Zeroizing plaintext before free.
                unsafe {
                    if self.zero_on_drop && self.len > 0 {
                        zeroize_raw(self.ptr, self.len);
                    }
                    let _ = LocalFree(Some(HLOCAL(self.ptr.cast::<c_void>())));
                }
            }
        }
    }

    /// Overwrites a byte buffer using volatile writes so the compiler cannot optimize away scrubbing.
    fn zeroize_slice(buf: &mut [u8]) {
        // SAFETY: `buf.as_mut_ptr()` is valid for writes of `buf.len()` contiguous bytes.
        unsafe {
            zeroize_raw(buf.as_mut_ptr(), buf.len());
        }
    }

    /// # Safety
    /// Caller must ensure `ptr` is valid for writes of `len` contiguous bytes.
    unsafe fn zeroize_raw(ptr: *mut u8, len: usize) {
        for i in 0..len {
            // SAFETY: `i < len` is strictly within the caller-validated allocation.
            unsafe {
                std::ptr::write_volatile(ptr.add(i), 0);
            }
        }
        std::sync::atomic::compiler_fence(std::sync::atomic::Ordering::SeqCst);
    }

    pub fn dpapi_encrypt(plaintext: &str) -> Result<String, String> {
        let mut input = plaintext.as_bytes().to_vec();
        let mut entropy_bytes = APP_ENTROPY.to_vec();
        let in_blob = CRYPT_INTEGER_BLOB {
            cbData: input.len() as u32,
            pbData: input.as_mut_ptr(),
        };
        let entropy_blob = CRYPT_INTEGER_BLOB {
            cbData: entropy_bytes.len() as u32,
            pbData: entropy_bytes.as_mut_ptr(),
        };
        let mut out_blob = CRYPT_INTEGER_BLOB::default();
        let descr: Vec<u16> = "WindowsDynamicIslandKey"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();

        // SAFETY: `in_blob` and `entropy_blob` reference live buffers; `out_blob.pbData` is freed via guard.
        let protect_res = unsafe {
            CryptProtectData(
                &in_blob,
                PCWSTR(descr.as_ptr()),
                Some(&entropy_blob),
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out_blob,
            )
        };
        zeroize_slice(&mut input);
        protect_res.map_err(|e| format!("DPAPI CryptProtectData failed: {e}"))?;

        let _guard = LocalFreeZeroGuard {
            ptr: out_blob.pbData,
            len: out_blob.cbData as usize,
            zero_on_drop: false,
        };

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
        let mut entropy_bytes = APP_ENTROPY.to_vec();
        let entropy_blob = CRYPT_INTEGER_BLOB {
            cbData: entropy_bytes.len() as u32,
            pbData: entropy_bytes.as_mut_ptr(),
        };
        let mut out_blob = CRYPT_INTEGER_BLOB::default();

        // Try entropy-protected decrypt first; transparently fall back to legacy v1.0.0 ciphertext
        // (encrypted without optional entropy) so upgraded users don't lose saved API keys.
        // SAFETY: `in_blob` and `entropy_blob` point to valid buffers; `out_blob` is guarded below.
        let first_attempt = unsafe {
            CryptUnprotectData(
                &in_blob,
                None,
                Some(&entropy_blob),
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out_blob,
            )
        };
        if first_attempt.is_err() {
            out_blob = CRYPT_INTEGER_BLOB::default();
            // SAFETY: Fallback decrypt of legacy v1.0.0 ciphertext without optional entropy.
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
            }
            .map_err(|e| format!("DPAPI CryptUnprotectData failed: {e}"))?;
        }

        let _guard = LocalFreeZeroGuard {
            ptr: out_blob.pbData,
            len: out_blob.cbData as usize,
            zero_on_drop: true,
        };

        if out_blob.pbData.is_null() {
            return Ok(String::new());
        }

        // SAFETY: `out_blob.pbData` contains `out_blob.cbData` decrypted UTF-8 bytes.
        let decrypted =
            unsafe { std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize) };
        let mut owned = decrypted.to_vec();
        match String::from_utf8(owned.clone()) {
            Ok(s) => {
                zeroize_slice(&mut owned);
                Ok(s)
            }
            Err(e) => {
                zeroize_slice(&mut owned);
                Err(format!("decrypted secret is not valid UTF-8: {e}"))
            }
        }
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
