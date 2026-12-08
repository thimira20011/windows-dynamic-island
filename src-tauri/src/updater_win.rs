//! Safe 1-click self-updater downloading official GitHub Release assets and applying either an
//! NSIS/MSI installer or an atomic portable `.exe` swap on Windows.

use std::io::Write;
use std::path::Path;
use std::time::Duration;

use island_core::is_official_release_download_url;
use tauri::{AppHandle, Emitter};
use tokio_util::sync::CancellationToken;

const MAX_UPDATE_BYTES: u64 = 64 * 1024 * 1024;

/// Detects whether the current executable lives inside an installed Programs directory
/// (`Program Files` or `AppData\Local\Programs`) to pick NSIS installer vs portable `.exe`.
#[must_use]
pub fn prefers_installer_asset() -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let lower = exe.to_string_lossy().to_ascii_lowercase();
    lower.contains(r"\program files\") || lower.contains(r"\appdata\local\programs\")
}

/// Downloads an official release binary to `%TEMP%` (emitting `island://update-progress` 0..=100)
/// and triggers either the installer or an atomic portable `.exe` self-swap before exiting cleanly.
pub async fn download_and_install_update(
    download_url: &str,
    asset_name: &str,
    is_installer: bool,
    app: &AppHandle,
    cancel: &CancellationToken,
) -> Result<(), String> {
    if !is_official_release_download_url(download_url) {
        return Err("Refused update from non-official URL".into());
    }

    let safe_name: String = asset_name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        .collect();
    if safe_name.is_empty() || !(safe_name.ends_with(".exe") || safe_name.ends_with(".msi")) {
        return Err("Invalid update binary filename".into());
    }

    let temp_dir = std::env::temp_dir();
    let dest_path = temp_dir.join(format!("wdi-update-{safe_name}"));

    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(12))
        .timeout(Duration::from_secs(300))
        .user_agent("WindowsDynamicIsland-Updater/1.0")
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))?;

    let mut resp = client
        .get(download_url)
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

    let mut file = std::fs::File::create(&dest_path)
        .map_err(|e| format!("Failed to create temp update file: {e}"))?;
    let mut downloaded: u64 = 0;
    let mut last_pct: u8 = 0;
    let _ = app.emit("island://update-progress", 1_u8);

    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| format!("Update download interrupted: {e}"))?
    {
        downloaded = downloaded.saturating_add(chunk.len() as u64);
        if downloaded > MAX_UPDATE_BYTES {
            drop(file);
            let _ = std::fs::remove_file(&dest_path);
            return Err("Update download exceeded 64 MB safety limit".into());
        }
        file.write_all(&chunk)
            .map_err(|e| format!("Failed writing update file: {e}"))?;

        if let Some(ratio) = downloaded.saturating_mul(100).checked_div(total) {
            let pct = ratio.min(99) as u8;
            if pct >= last_pct + 2 {
                last_pct = pct;
                let _ = app.emit("island://update-progress", pct);
            }
        }
    }
    file.flush()
        .map_err(|e| format!("Failed flushing update file: {e}"))?;
    drop(file);

    let _ = app.emit("island://update-progress", 100_u8);
    launch_update_handover(&dest_path, is_installer)?;

    cancel.cancel();
    app.exit(0);
    Ok(())
}

#[cfg(windows)]
fn launch_update_handover(downloaded_path: &Path, is_installer: bool) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const DETACHED_PROCESS: u32 = 0x0000_0008;

    if is_installer {
        if downloaded_path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("msi"))
        {
            Command::new("msiexec.exe")
                .arg("/i")
                .arg(downloaded_path)
                .creation_flags(DETACHED_PROCESS)
                .spawn()
                .map_err(|e| format!("Failed to start MSI installer: {e}"))?;
        } else {
            Command::new(downloaded_path)
                .creation_flags(DETACHED_PROCESS)
                .spawn()
                .map_err(|e| format!("Failed to start setup installer: {e}"))?;
        }
        return Ok(());
    }

    // Portable `.exe` atomic self-swap: wait for our PID to exit, replace current exe, relaunch.
    let current_exe =
        std::env::current_exe().map_err(|e| format!("Unable to locate current executable: {e}"))?;
    let pid = std::process::id();
    let script_path = std::env::temp_dir().join("wdi-apply-update.ps1");

    // Pass paths via environment variables instead of interpolating into PowerShell code.
    let script = r#"
$ErrorActionPreference = 'Stop'
$targetPid = [int]$env:WDI_OLD_PID
$src = $env:WDI_NEW_EXE
$dst = $env:WDI_CUR_EXE
for ($i = 0; $i -lt 40; $i++) {
    if (-not (Get-Process -Id $targetPid -ErrorAction SilentlyContinue)) { break }
    Start-Sleep -Milliseconds 250
}
Move-Item -LiteralPath $src -Destination $dst -Force
Start-Process -FilePath $dst
Remove-Item -LiteralPath $PSCommandPath -Force -ErrorAction SilentlyContinue
"#;
    std::fs::write(&script_path, script)
        .map_err(|e| format!("Failed to write update handover script: {e}"))?;

    Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
        ])
        .arg(&script_path)
        .env("WDI_OLD_PID", pid.to_string())
        .env("WDI_NEW_EXE", downloaded_path)
        .env("WDI_CUR_EXE", current_exe)
        .creation_flags(CREATE_NO_WINDOW | DETACHED_PROCESS)
        .spawn()
        .map_err(|e| format!("Failed to spawn portable updater: {e}"))?;

    Ok(())
}

#[cfg(not(windows))]
fn launch_update_handover(_downloaded_path: &Path, _is_installer: bool) -> Result<(), String> {
    Err("Self-updater is only supported on Windows".into())
}
