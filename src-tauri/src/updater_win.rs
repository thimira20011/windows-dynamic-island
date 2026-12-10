//! Safe 1-click self-updater downloading official GitHub Release assets, verifying their SHA-256
//! digest against official `SHA256SUMS.txt`, staging inside the user-private LocalAppData folder,
//! and applying either an NSIS/MSI installer or a pure-Rust atomic portable `.exe` swap on Windows
//! (zero PowerShell scripts, zero `%TEMP%` staging).

use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

use island_core::{
    InstallKind, detect_install_kind_from_path, is_official_release_download_url,
    parse_sha256_sums, shared_http_client,
};
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter};
use tokio_util::sync::CancellationToken;

const MAX_UPDATE_BYTES: u64 = 64 * 1024 * 1024;
const MAX_SUMS_BYTES: usize = 64 * 1024;
const STALE_STAGE_MAX_AGE: Duration = Duration::from_secs(600);

/// Infers whether this executable was installed per-machine via `.msi` (`Program Files`),
/// per-user via NSIS (`AppData\Local\Programs`), or as a standalone portable `.exe`.
#[must_use]
pub fn detect_install_kind() -> InstallKind {
    std::env::current_exe()
        .ok()
        .map(|exe| detect_install_kind_from_path(&exe.to_string_lossy()))
        .unwrap_or(InstallKind::Portable)
}

/// Removes any leftover `.exe.old` binary from a previous portable self-update and prunes
/// abandoned staged update files older than 10 minutes inside the private `updates/` directory.
pub fn cleanup_stale_update_backup() {
    if let Ok(exe) = std::env::current_exe() {
        let backup = backup_exe_path(&exe);
        if backup.exists() {
            let _ = std::fs::remove_file(&backup);
        }
    }
    if let Ok(dir) = private_updates_dir()
        && let Ok(entries) = std::fs::read_dir(dir)
    {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let is_staged = path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("wdi-"));
            if !is_staged {
                continue;
            }
            let is_old = entry
                .metadata()
                .ok()
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.elapsed().ok())
                .is_some_and(|age| age >= STALE_STAGE_MAX_AGE);
            if is_old {
                let _ = std::fs::remove_file(&path);
            }
        }
    }
}

fn backup_exe_path(current_exe: &Path) -> PathBuf {
    let mut os = current_exe.as_os_str().to_os_string();
    os.push(".old");
    PathBuf::from(os)
}

fn private_updates_dir() -> Result<PathBuf, String> {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .ok_or_else(|| "Unable to resolve user-private LOCALAPPDATA directory".to_owned())?;
    let dir = base
        .join("dev.thimira.windows-dynamic-island")
        .join("updates");
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("Failed to prepare private updates directory: {e}"))?;
    Ok(dir)
}

/// Downloads an official release binary to a user-private staging directory, verifies its SHA-256
/// digest against official `SHA256SUMS.txt`, and triggers either the installer or a pure-Rust
/// atomic portable `.exe` self-swap before exiting cleanly.
pub async fn download_and_install_update(
    download_url: &str,
    asset_name: &str,
    sha256_url: Option<&str>,
    is_installer: bool,
    app: &AppHandle,
    cancel: &CancellationToken,
) -> Result<(), String> {
    if !is_official_release_download_url(download_url) {
        return Err("Refused update from non-official URL".into());
    }

    if !is_installer && detect_install_kind() == InstallKind::MachineMsi {
        return Err(
            "This copy is installed in Program Files and requires the .msi installer. Open the Release page or retry once the .msi finishes uploading."
                .into(),
        );
    }

    let sums_url = sha256_url
        .filter(|u| is_official_release_download_url(u))
        .ok_or_else(|| {
            "Refused update: official SHA256SUMS.txt checksum manifest is missing".to_owned()
        })?;

    let safe_name: String = asset_name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        .collect();
    if safe_name.is_empty() || !(safe_name.ends_with(".exe") || safe_name.ends_with(".msi")) {
        return Err("Invalid update binary filename".into());
    }

    let client = shared_http_client().map_err(|e| format!("HTTP client error: {e}"))?;

    // 1. Fetch & parse official SHA256SUMS.txt BEFORE downloading the binary.
    let sums_resp = client
        .get(sums_url)
        .timeout(Duration::from_secs(15))
        .send()
        .await
        .map_err(|e| format!("Failed to fetch SHA256SUMS.txt: {e}"))?;
    if !sums_resp.status().is_success() {
        return Err(format!(
            "SHA256SUMS.txt returned HTTP {}",
            sums_resp.status()
        ));
    }
    let sums_bytes = sums_resp
        .bytes()
        .await
        .map_err(|e| format!("Failed reading SHA256SUMS.txt: {e}"))?;
    if sums_bytes.len() > MAX_SUMS_BYTES {
        return Err("SHA256SUMS.txt exceeds size limit".into());
    }
    let sums_text = String::from_utf8_lossy(&sums_bytes);
    let expected_sha256 = parse_sha256_sums(&sums_text, asset_name).ok_or_else(|| {
        format!("Asset {asset_name} not found in official SHA256SUMS.txt manifest")
    })?;

    // 2. Create uniquely named file inside user-private `%LOCALAPPDATA%\...\updates\` (`create_new`).
    let updates_dir = private_updates_dir()?;
    let stamp = chrono::Utc::now().timestamp_millis();
    let pid = std::process::id();
    let dest_path = updates_dir.join(format!("wdi-{pid}-{stamp}-{safe_name}"));

    let mut resp = client
        .get(download_url)
        .timeout(Duration::from_secs(300))
        .send()
        .await
        .map_err(|e| format!("Failed to download update: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!("Download returned HTTP {}", resp.status()));
    }

    let total = resp.content_length().unwrap_or(0);
    if total > MAX_UPDATE_BYTES {
        return Err("Update binary exceeds 64 MB safety limit".into());
    }

    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&dest_path)
        .map_err(|e| format!("Failed to create private staged update file: {e}"))?;

    let mut hasher = Sha256::new();
    let mut downloaded: u64 = 0;
    let mut last_pct: u8 = 0;
    let _ = app.emit("island://update-progress", 1_u8);

    while let Some(chunk) = resp.chunk().await.map_err(|e| {
        let _ = std::fs::remove_file(&dest_path);
        format!("Update download interrupted: {e}")
    })? {
        downloaded = downloaded.saturating_add(chunk.len() as u64);
        if downloaded > MAX_UPDATE_BYTES {
            drop(file);
            let _ = std::fs::remove_file(&dest_path);
            return Err("Update download exceeded 64 MB safety limit".into());
        }
        hasher.update(&chunk);
        if let Err(err) = file.write_all(&chunk) {
            drop(file);
            let _ = std::fs::remove_file(&dest_path);
            return Err(format!("Failed writing update file: {err}"));
        }

        if let Some(ratio) = downloaded.saturating_mul(100).checked_div(total) {
            let pct = ratio.min(98) as u8;
            if pct >= last_pct + 2 {
                last_pct = pct;
                let _ = app.emit("island://update-progress", pct);
            }
        }
    }
    if let Err(err) = file.flush() {
        drop(file);
        let _ = std::fs::remove_file(&dest_path);
        return Err(format!("Failed flushing update file: {err}"));
    }
    drop(file);

    // 3. Enforce exact SHA-256 verification before launching anything.
    let actual_digest = hasher.finalize();
    let mut actual_hex = String::with_capacity(64);
    for byte in actual_digest {
        use std::fmt::Write as _;
        let _ = write!(&mut actual_hex, "{byte:02x}");
    }
    if actual_hex != expected_sha256 {
        let _ = std::fs::remove_file(&dest_path);
        return Err(
            "Update integrity check failed: SHA-256 mismatch against official SHA256SUMS.txt"
                .into(),
        );
    }

    let _ = app.emit("island://update-progress", 100_u8);
    // Release the single-instance lock before handing over so the replacement binary/installer
    // can launch cleanly; re-acquire it if handover fails or UAC is declined.
    crate::release_single_instance_lock();
    if let Err(err) = launch_update_handover(&dest_path, is_installer) {
        crate::reacquire_single_instance_lock();
        let _ = std::fs::remove_file(&dest_path);
        return Err(err);
    }

    cancel.cancel();
    crate::window::cleanup_appbar();
    app.exit(0);
    Ok(())
}

#[cfg(windows)]
fn shell_execute_open(file: &str, params: Option<&str>) -> Result<(), String> {
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    use windows::core::PCWSTR;

    let verb_w: Vec<u16> = "open\0".encode_utf16().collect();
    let file_w: Vec<u16> = file.encode_utf16().chain(std::iter::once(0)).collect();
    let params_w: Option<Vec<u16>> =
        params.map(|p| p.encode_utf16().chain(std::iter::once(0)).collect());
    let params_ptr = params_w
        .as_ref()
        .map_or(PCWSTR::null(), |buf| PCWSTR(buf.as_ptr()));

    // SAFETY: `verb_w`, `file_w`, and optional `params_w` are null-terminated UTF-16 buffers valid
    // for the synchronous `ShellExecuteW` call. `ShellExecuteW` triggers Windows UAC cleanly for
    // elevated installers (unlike `CreateProcessW` / `Command::new`, which fails with error 740).
    let hinst = unsafe {
        ShellExecuteW(
            None,
            PCWSTR(verb_w.as_ptr()),
            PCWSTR(file_w.as_ptr()),
            params_ptr,
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    let code = hinst.0 as usize;
    if code > 32 {
        Ok(())
    } else if code == 5 || code == 1223 {
        Err("Update cancelled or administrator elevation was declined.".into())
    } else {
        Err(format!(
            "Windows could not launch the update installer (code {code})."
        ))
    }
}

#[cfg(windows)]
fn launch_update_handover(downloaded_path: &Path, is_installer: bool) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    const DETACHED_PROCESS: u32 = 0x0000_0008;

    if is_installer {
        if downloaded_path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("msi"))
        {
            let params = format!("/i \"{}\"", downloaded_path.display());
            shell_execute_open("msiexec.exe", Some(&params))?;
        } else {
            shell_execute_open(&downloaded_path.to_string_lossy(), None)?;
        }
        return Ok(());
    }

    // Pure-Rust atomic Windows self-swap (zero PowerShell, zero script files):
    // Windows permits renaming a currently running executable on NTFS; rename it to `.exe.old`,
    // move/copy the verified replacement into place, and launch the updated executable directly.
    let current_exe =
        std::env::current_exe().map_err(|e| format!("Unable to locate current executable: {e}"))?;
    let backup = backup_exe_path(&current_exe);
    if backup.exists() {
        let _ = std::fs::remove_file(&backup);
    }

    std::fs::rename(&current_exe, &backup).map_err(|e| {
        if e.kind() == std::io::ErrorKind::PermissionDenied {
            "Current folder is write-protected (Access Denied). Open the Release page to install the update manually."
                .to_owned()
        } else {
            format!("Unable to stage current executable backup for swap: {e}")
        }
    })?;

    let install_res = std::fs::rename(downloaded_path, &current_exe).or_else(|_| {
        std::fs::copy(downloaded_path, &current_exe)?;
        let _ = std::fs::remove_file(downloaded_path);
        Ok::<(), std::io::Error>(())
    });

    if let Err(err) = install_res {
        let _ = std::fs::rename(&backup, &current_exe);
        return Err(format!(
            "Failed installing updated binary (rolled back): {err}"
        ));
    }

    if let Err(err) = Command::new(&current_exe)
        .arg("--relaunch")
        .creation_flags(DETACHED_PROCESS)
        .spawn()
    {
        // Roll back if the new binary failed to launch.
        let _ = std::fs::remove_file(&current_exe);
        let _ = std::fs::rename(&backup, &current_exe);
        return Err(format!("Failed to launch updated executable: {err}"));
    }

    Ok(())
}

#[cfg(not(windows))]
fn launch_update_handover(_downloaded_path: &Path, _is_installer: bool) -> Result<(), String> {
    Err("Self-updater is only supported on Windows".into())
}
