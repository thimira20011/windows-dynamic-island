//! Zero-unsafe GitHub Releases update checker with strict repository URL allowlisting and semver comparison.

use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::error::{IslandError, Result};
use crate::http::shared_http_client;

const REPO_OWNER: &str = "thimira20011";
const REPO_NAME: &str = "windows-dynamic-island";
const ALLOWED_RELEASE_TAG_PREFIX: &str =
    "https://github.com/thimira20011/windows-dynamic-island/releases/tag/";
const ALLOWED_DOWNLOAD_PREFIX: &str =
    "https://github.com/thimira20011/windows-dynamic-island/releases/download/";
const MAX_MANIFEST_BYTES: usize = 64 * 1024;

/// How this copy of Windows Dynamic Island is installed on the host machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum InstallKind {
    /// Per-machine Windows Installer (`.msi`) under `Program Files` (UAC-protected).
    MachineMsi,
    /// Per-user NSIS installer (`*-setup.exe`) under `AppData\Local\Programs`.
    UserNsis,
    /// Standalone portable executable in any writable folder.
    Portable,
}

/// Infers the installation layout from the running executable's path so updates pick the exact
/// matching artifact (`.msi`, `*-setup.exe`, or portable `.exe`) and never cross-install duplicates
/// or attempt unprivileged file swaps inside UAC-protected `Program Files`.
#[must_use]
pub fn detect_install_kind_from_path(exe_path: &str) -> InstallKind {
    let normalized = exe_path.replace('/', "\\").to_ascii_lowercase();
    if normalized.contains(r"\program files\") || normalized.contains(r"\program files (x86)\") {
        InstallKind::MachineMsi
    } else if normalized.contains(r"\appdata\local\programs\") {
        InstallKind::UserNsis
    } else {
        InstallKind::Portable
    }
}

/// Update availability metadata surfaced in Settings and the header badge.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub update_available: bool,
    pub install_kind: InstallKind,
    pub release_url: String,
    pub asset_name: Option<String>,
    pub download_url: Option<String>,
    pub sha256_url: Option<String>,
    pub is_installer: bool,
    pub notes_summary: String,
    pub published_at: String,
}

/// Parses a `vX.Y.Z` / `X.Y.Z` version string into `(major, minor, patch)`.
#[must_use]
pub fn parse_semver(raw: &str) -> Option<(u32, u32, u32)> {
    let clean = raw
        .trim()
        .trim_start_matches(['v', 'V'])
        .split(['-', '+'])
        .next()?;
    let mut parts = clean.split('.');
    let major = parts.next()?.parse::<u32>().ok()?;
    let minor = parts.next()?.parse::<u32>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u32>().ok()?;
    Some((major, minor, patch))
}

/// Returns `true` strictly when `latest` is a higher semantic version than `current`.
#[must_use]
pub fn is_newer_semver(current: &str, latest: &str) -> bool {
    match (parse_semver(current), parse_semver(latest)) {
        (Some(cur), Some(lat)) => lat > cur,
        _ => false,
    }
}

/// Enforces that auto-updater binary downloads come strictly from this repository's official
/// HTTPS GitHub Releases path.
#[must_use]
pub fn is_official_release_download_url(url: &str) -> bool {
    let trimmed = url.trim();
    trimmed.starts_with(ALLOWED_DOWNLOAD_PREFIX)
        && !trimmed.contains("..")
        && !trimmed.chars().any(char::is_control)
}

/// Extracts a validated semver release tag from an official GitHub `/releases/tag/<tag>` redirect URL.
#[must_use]
pub fn extract_tag_from_release_url(url: &str) -> Option<String> {
    let trimmed = url.trim();
    let tail = trimmed.strip_prefix(ALLOWED_RELEASE_TAG_PREFIX)?;
    let tag = tail.split(['/', '?', '#']).next()?.trim();
    if tag.is_empty()
        || tag.contains("..")
        || tag.chars().any(char::is_control)
        || parse_semver(tag).is_none()
    {
        return None;
    }
    Some(tag.to_owned())
}

fn parse_sha256_line(raw_line: &str) -> Option<(String, String)> {
    let line = raw_line.trim();
    if line.is_empty() || line.starts_with('#') {
        return None;
    }
    let mut parts = line.split_whitespace();
    let hash = parts.next()?;
    if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let rest = line[hash.len()..].trim_start();
    let file = rest.strip_prefix('*').unwrap_or(rest).trim();
    if file.is_empty()
        || file.contains("..")
        || file.contains('/')
        || file.contains('\\')
        || file.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return None;
    }
    Some((hash.to_ascii_lowercase(), file.to_owned()))
}

/// Parses a standard `SHA256SUMS.txt` file and returns the expected lowercase 64-char hex digest
/// for `asset_name`, if present and well-formed.
#[must_use]
pub fn parse_sha256_sums(text: &str, asset_name: &str) -> Option<String> {
    let target = asset_name.trim();
    if target.is_empty() {
        return None;
    }
    let clean_text = text.strip_prefix('\u{feff}').unwrap_or(text);
    for raw_line in clean_text.lines() {
        if let Some((hash, file)) = parse_sha256_line(raw_line)
            && file == target
        {
            return Some(hash);
        }
    }
    None
}

/// Extracts all validated asset filenames listed inside an official `SHA256SUMS.txt` manifest.
#[must_use]
pub fn parse_sha256_manifest_files(text: &str) -> Vec<String> {
    let clean_text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut files = Vec::new();
    for raw_line in clean_text.lines() {
        if let Some((_hash, file)) = parse_sha256_line(raw_line)
            && !files.contains(&file)
        {
            files.push(file);
        }
    }
    files
}

/// Builds an [`UpdateInfo`] directly from a redirected release tag and optional `SHA256SUMS.txt`
/// manifest body (bypassing GitHub's 60 req/hr unauthenticated REST API quota completely).
#[must_use]
pub fn build_update_info_from_manifest(
    tag: &str,
    sums_text: Option<&str>,
    current_version: &str,
    install_kind: InstallKind,
) -> UpdateInfo {
    let clean_tag = tag.trim();
    let latest_clean = clean_tag.trim_start_matches(['v', 'V']).to_owned();
    let update_available = is_newer_semver(current_version, &latest_clean);
    let release_url = format!("{ALLOWED_RELEASE_TAG_PREFIX}{clean_tag}");

    let (asset_name, download_url, sha256_url, is_installer) = if let Some(manifest) = sums_text {
        let assets: Vec<GhAsset> = parse_sha256_manifest_files(manifest)
            .into_iter()
            .map(|name| GhAsset {
                browser_download_url: format!("{ALLOWED_DOWNLOAD_PREFIX}{clean_tag}/{name}"),
                name,
            })
            .collect();
        let chosen = select_release_asset(&assets, install_kind);
        let sums_candidate = format!("{ALLOWED_DOWNLOAD_PREFIX}{clean_tag}/SHA256SUMS.txt");
        let valid_sums = if is_official_release_download_url(&sums_candidate) {
            Some(sums_candidate)
        } else {
            None
        };
        match chosen {
            Some((name, url, installer)) => (Some(name), Some(url), valid_sums, installer),
            None => (None, None, valid_sums, false),
        }
    } else {
        (None, None, None, false)
    };

    let notes_summary = if update_available && download_url.is_some() {
        "SHA-256 verified Windows update ready".to_owned()
    } else {
        String::new()
    };

    UpdateInfo {
        current_version: current_version.trim_start_matches(['v', 'V']).to_owned(),
        latest_version: latest_clean,
        update_available,
        install_kind,
        release_url,
        asset_name,
        download_url,
        sha256_url,
        is_installer,
        notes_summary,
        published_at: String::new(),
    }
}

#[derive(Deserialize)]
struct GhRelease {
    tag_name: String,
    html_url: String,
    body: Option<String>,
    published_at: Option<String>,
    assets: Option<Vec<GhAsset>>,
}

#[derive(Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
}

/// Checks GitHub Releases for the newest published version of Windows Dynamic Island,
/// matching the exact release artifact for `install_kind` (`.msi`, `*-setup.exe`, or portable `.exe`).
///
/// Primary path uses `HEAD /releases/latest` (redirected tag) + `SHA256SUMS.txt` on GitHub's
/// download CDN so update checks NEVER consume GitHub's 60 req/hr unauthenticated `api.github.com`
/// IP rate limit (HTTP 403). Falls back to the GitHub REST API only if the web redirect fails.
///
/// # Errors
///
/// Returns [`IslandError::Network`] if both GitHub Releases web redirect and API fallback fail.
pub async fn check_latest_release(
    current_version: &str,
    install_kind: InstallKind,
) -> Result<UpdateInfo> {
    let client = shared_http_client()?;

    match check_latest_via_web_redirect(client, current_version, install_kind).await {
        Ok(info) => Ok(info),
        Err(_) => check_latest_via_api(client, current_version, install_kind).await,
    }
}

async fn check_latest_via_web_redirect(
    client: &reqwest::Client,
    current_version: &str,
    install_kind: InstallKind,
) -> Result<UpdateInfo> {
    let latest_url = format!("https://github.com/{REPO_OWNER}/{REPO_NAME}/releases/latest");
    let resp = client
        .head(&latest_url)
        .timeout(Duration::from_secs(12))
        .send()
        .await
        .map_err(|e| IslandError::Network(format!("Update check failed: {e}")))?;

    if !resp.status().is_success() {
        return Err(IslandError::Network(format!(
            "GitHub Releases redirect returned HTTP {}",
            resp.status()
        )));
    }

    let tag = extract_tag_from_release_url(resp.url().as_str()).ok_or_else(|| {
        IslandError::Network("Unable to determine latest release tag from GitHub redirect".into())
    })?;

    // Fast path: already up to date — finish after a single zero-body HEAD request.
    if !is_newer_semver(current_version, &tag) {
        return Ok(build_update_info_from_manifest(
            &tag,
            None,
            current_version,
            install_kind,
        ));
    }

    // Newer release available: fetch official SHA256SUMS.txt manifest from GitHub's download CDN.
    let sums_url = format!("{ALLOWED_DOWNLOAD_PREFIX}{tag}/SHA256SUMS.txt");
    if is_official_release_download_url(&sums_url)
        && let Ok(sums_resp) = client
            .get(&sums_url)
            .timeout(Duration::from_secs(12))
            .send()
            .await
        && sums_resp.status().is_success()
        && let Ok(bytes) = sums_resp.bytes().await
        && bytes.len() <= MAX_MANIFEST_BYTES
    {
        let text = String::from_utf8_lossy(&bytes);
        let info =
            build_update_info_from_manifest(&tag, Some(&text), current_version, install_kind);
        if info.download_url.is_some() {
            return Ok(info);
        }
    }

    // Release tag exists, but SHA256SUMS.txt or matching artifact isn't published yet;
    // try API once for richer metadata, otherwise gracefully report update pending without 403 error.
    if let Ok(api_info) = check_latest_via_api(client, current_version, install_kind).await {
        return Ok(api_info);
    }

    Ok(build_update_info_from_manifest(
        &tag,
        None,
        current_version,
        install_kind,
    ))
}

async fn check_latest_via_api(
    client: &reqwest::Client,
    current_version: &str,
    install_kind: InstallKind,
) -> Result<UpdateInfo> {
    let api_url = format!("https://api.github.com/repos/{REPO_OWNER}/{REPO_NAME}/releases/latest");
    let resp = client
        .get(&api_url)
        .timeout(Duration::from_secs(12))
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| IslandError::Network(format!("Update check failed: {e}")))?;

    if resp.status().as_u16() == 403 || resp.status().as_u16() == 429 {
        return Err(IslandError::Network(
            "GitHub rate limit reached — click Release to download directly or retry shortly"
                .into(),
        ));
    }

    if !resp.status().is_success() {
        return Err(IslandError::Network(format!(
            "GitHub Releases returned HTTP {}",
            resp.status()
        )));
    }

    let raw = resp
        .text()
        .await
        .map_err(|e| IslandError::Network(format!("Failed to read release metadata: {e}")))?;

    parse_github_release(&raw, current_version, install_kind)
}

/// Pure parser for GitHub `/releases/latest` JSON payloads.
///
/// # Errors
///
/// Returns [`IslandError::Serialization`] if JSON is malformed.
pub fn parse_github_release(
    json: &str,
    current_version: &str,
    install_kind: InstallKind,
) -> Result<UpdateInfo> {
    let rel: GhRelease = serde_json::from_str(json)?;
    let latest_clean = rel
        .tag_name
        .trim()
        .trim_start_matches(['v', 'V'])
        .to_owned();
    let update_available = is_newer_semver(current_version, &latest_clean);

    let assets = rel.assets.unwrap_or_default();
    let chosen = select_release_asset(&assets, install_kind);
    let (asset_name, download_url, is_installer) = match chosen {
        Some((name, url, installer)) => (Some(name), Some(url), installer),
        None => (None, None, false),
    };
    let sha256_url = assets
        .iter()
        .find(|a| {
            a.name.eq_ignore_ascii_case("SHA256SUMS.txt")
                && is_official_release_download_url(&a.browser_download_url)
        })
        .map(|a| a.browser_download_url.clone());

    let notes_summary: String = rel
        .body
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with("##"))
        .take(4)
        .collect::<Vec<_>>()
        .join(" · ")
        .chars()
        .take(240)
        .collect();

    Ok(UpdateInfo {
        current_version: current_version.trim_start_matches(['v', 'V']).to_owned(),
        latest_version: latest_clean,
        update_available,
        install_kind,
        release_url: rel.html_url,
        asset_name,
        download_url,
        sha256_url,
        is_installer,
        notes_summary,
        published_at: rel.published_at.unwrap_or_default(),
    })
}

fn select_release_asset(
    assets: &[GhAsset],
    install_kind: InstallKind,
) -> Option<(String, String, bool)> {
    let valid: Vec<&GhAsset> = assets
        .iter()
        .filter(|a| is_official_release_download_url(&a.browser_download_url))
        .collect();

    let find_msi = || {
        valid
            .iter()
            .find(|a| a.name.to_ascii_lowercase().ends_with(".msi"))
    };
    let find_nsis = || {
        valid
            .iter()
            .find(|a| a.name.to_ascii_lowercase().ends_with("-setup.exe"))
    };
    let find_portable = || {
        valid.iter().find(|a| {
            let lower = a.name.to_ascii_lowercase();
            lower.ends_with(".exe") && !lower.ends_with("-setup.exe")
        })
    };

    // Strictly match MSI for `Program Files` and NSIS for `AppData\Local\Programs` so an update
    // never attempts an unprivileged swap into UAC-protected folders or creates duplicate installs.
    let picked = match install_kind {
        InstallKind::MachineMsi => find_msi(),
        InstallKind::UserNsis => find_nsis(),
        InstallKind::Portable => find_portable().or_else(find_nsis).or_else(find_msi),
    }?;

    let lower = picked.name.to_ascii_lowercase();
    let is_installer = lower.ends_with("-setup.exe") || lower.ends_with(".msi");
    Some((
        picked.name.clone(),
        picked.browser_download_url.clone(),
        is_installer,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_semver_tags_accurately() {
        assert!(is_newer_semver("0.5.0", "v1.0.0"));
        assert!(is_newer_semver("0.4.2", "0.5.0"));
        assert!(!is_newer_semver("1.0.0", "1.0.0"));
        assert!(!is_newer_semver("1.0.0", "0.9.9"));
    }

    #[test]
    fn allowlists_only_official_github_release_urls() {
        assert!(is_official_release_download_url(
            "https://github.com/thimira20011/windows-dynamic-island/releases/download/v1.0.0/windows-dynamic-island-v1.0.0-windows-x64.exe"
        ));
        assert!(!is_official_release_download_url(
            "https://evil.example/windows-dynamic-island.exe"
        ));
        assert!(!is_official_release_download_url(
            "https://github.com/thimira20011/windows-dynamic-island/releases/download/../evil.exe"
        ));
    }

    #[test]
    fn detects_install_kind_from_windows_paths() {
        assert_eq!(
            detect_install_kind_from_path(
                r"C:\Program Files\Windows Dynamic Island\windows-dynamic-island.exe"
            ),
            InstallKind::MachineMsi
        );
        assert_eq!(
            detect_install_kind_from_path(
                r"C:\Program Files (x86)\Windows Dynamic Island\windows-dynamic-island.exe"
            ),
            InstallKind::MachineMsi
        );
        assert_eq!(
            detect_install_kind_from_path(
                r"C:\Users\Alice\AppData\Local\Programs\Windows Dynamic Island\windows-dynamic-island.exe"
            ),
            InstallKind::UserNsis
        );
        assert_eq!(
            detect_install_kind_from_path(r"D:\Tools\windows-dynamic-island.exe"),
            InstallKind::Portable
        );
    }

    #[test]
    fn parses_release_json_and_picks_matching_asset() -> Result<()> {
        let json = r###"{
            "tag_name": "v1.2.0",
            "html_url": "https://github.com/thimira20011/windows-dynamic-island/releases/tag/v1.2.0",
            "body": "## Release\n- Added Browser Tab Protection\n- Fixed updater",
            "published_at": "2026-12-09T12:00:00Z",
            "assets": [
                {
                    "name": "windows-dynamic-island-v1.2.0-windows-x64.exe",
                    "browser_download_url": "https://github.com/thimira20011/windows-dynamic-island/releases/download/v1.2.0/windows-dynamic-island-v1.2.0-windows-x64.exe"
                },
                {
                    "name": "windows-dynamic-island-v1.2.0-x64-setup.exe",
                    "browser_download_url": "https://github.com/thimira20011/windows-dynamic-island/releases/download/v1.2.0/windows-dynamic-island-v1.2.0-x64-setup.exe"
                },
                {
                    "name": "windows-dynamic-island-v1.2.0-x64.msi",
                    "browser_download_url": "https://github.com/thimira20011/windows-dynamic-island/releases/download/v1.2.0/windows-dynamic-island-v1.2.0-x64.msi"
                },
                {
                    "name": "SHA256SUMS.txt",
                    "browser_download_url": "https://github.com/thimira20011/windows-dynamic-island/releases/download/v1.2.0/SHA256SUMS.txt"
                }
            ]
        }"###;

        let portable = parse_github_release(json, "1.1.0", InstallKind::Portable)?;
        assert!(portable.update_available);
        assert!(!portable.is_installer);
        assert_eq!(
            portable.asset_name.as_deref(),
            Some("windows-dynamic-island-v1.2.0-windows-x64.exe")
        );
        assert_eq!(
            portable.sha256_url.as_deref(),
            Some(
                "https://github.com/thimira20011/windows-dynamic-island/releases/download/v1.2.0/SHA256SUMS.txt"
            )
        );

        let nsis = parse_github_release(json, "1.1.0", InstallKind::UserNsis)?;
        assert!(nsis.is_installer);
        assert_eq!(
            nsis.asset_name.as_deref(),
            Some("windows-dynamic-island-v1.2.0-x64-setup.exe")
        );

        let msi = parse_github_release(json, "1.1.0", InstallKind::MachineMsi)?;
        assert!(msi.is_installer);
        assert_eq!(
            msi.asset_name.as_deref(),
            Some("windows-dynamic-island-v1.2.0-x64.msi")
        );

        // When only portable .exe is uploaded so far, MSI & NSIS installs must NOT fall back to portable!
        let portable_only_json = r###"{
            "tag_name": "v1.2.0",
            "html_url": "https://github.com/thimira20011/windows-dynamic-island/releases/tag/v1.2.0",
            "body": "Notes",
            "assets": [
                {
                    "name": "windows-dynamic-island-v1.2.0-windows-x64.exe",
                    "browser_download_url": "https://github.com/thimira20011/windows-dynamic-island/releases/download/v1.2.0/windows-dynamic-island-v1.2.0-windows-x64.exe"
                }
            ]
        }"###;
        let msi_pending =
            parse_github_release(portable_only_json, "1.1.0", InstallKind::MachineMsi)?;
        assert!(msi_pending.update_available);
        assert!(msi_pending.download_url.is_none());
        let nsis_pending =
            parse_github_release(portable_only_json, "1.1.0", InstallKind::UserNsis)?;
        assert!(nsis_pending.download_url.is_none());
        Ok(())
    }

    #[test]
    fn parses_sha256sums_with_bom_crlf_and_rejects_invalid_hashes() {
        let valid_hash = "A".repeat(64);
        let sums = format!(
            "\u{feff}# comment\r\n{valid_hash}  windows-dynamic-island-v1.1.0-windows-x64.exe\r\nshort  bad.exe\r\n"
        );
        assert_eq!(
            parse_sha256_sums(&sums, "windows-dynamic-island-v1.1.0-windows-x64.exe"),
            Some("a".repeat(64))
        );
        assert_eq!(parse_sha256_sums(&sums, "bad.exe"), None);
        assert_eq!(parse_sha256_sums(&sums, "missing.exe"), None);
    }

    #[test]
    fn extracts_semver_tag_from_official_release_redirect_url_only() {
        assert_eq!(
            extract_tag_from_release_url(
                "https://github.com/thimira20011/windows-dynamic-island/releases/tag/v1.3.2"
            ),
            Some("v1.3.2".to_owned())
        );
        assert_eq!(
            extract_tag_from_release_url(
                "https://github.com/thimira20011/windows-dynamic-island/releases/tag/v1.3.2?utm=test"
            ),
            Some("v1.3.2".to_owned())
        );
        assert_eq!(
            extract_tag_from_release_url(
                "https://github.com/thimira20011/windows-dynamic-island/releases/latest"
            ),
            None
        );
        assert_eq!(
            extract_tag_from_release_url(
                "https://evil.example/thimira20011/windows-dynamic-island/releases/tag/v1.3.2"
            ),
            None
        );
        assert_eq!(
            extract_tag_from_release_url(
                "https://github.com/thimira20011/windows-dynamic-island/releases/tag/not-a-version"
            ),
            None
        );
    }

    #[test]
    fn builds_update_info_from_sha256_manifest_for_all_install_kinds() {
        let h1 = "1".repeat(64);
        let h2 = "2".repeat(64);
        let h3 = "3".repeat(64);
        let manifest = format!(
            "\u{feff}{h1}  windows-dynamic-island-v1.3.2-windows-x64.exe\r\n\
             {h2}  windows-dynamic-island-v1.3.2-x64-setup.exe\r\n\
             {h3}  windows-dynamic-island-v1.3.2-x64.msi\r\n\
             {h1}  ../traversal.exe\r\n"
        );

        let msi = build_update_info_from_manifest(
            "v1.3.2",
            Some(&manifest),
            "1.3.0",
            InstallKind::MachineMsi,
        );
        assert!(msi.update_available);
        assert!(msi.is_installer);
        assert_eq!(
            msi.asset_name.as_deref(),
            Some("windows-dynamic-island-v1.3.2-x64.msi")
        );
        assert_eq!(
            msi.download_url.as_deref(),
            Some(
                "https://github.com/thimira20011/windows-dynamic-island/releases/download/v1.3.2/windows-dynamic-island-v1.3.2-x64.msi"
            )
        );
        assert_eq!(
            msi.sha256_url.as_deref(),
            Some(
                "https://github.com/thimira20011/windows-dynamic-island/releases/download/v1.3.2/SHA256SUMS.txt"
            )
        );

        let nsis = build_update_info_from_manifest(
            "v1.3.2",
            Some(&manifest),
            "1.3.0",
            InstallKind::UserNsis,
        );
        assert!(nsis.is_installer);
        assert_eq!(
            nsis.asset_name.as_deref(),
            Some("windows-dynamic-island-v1.3.2-x64-setup.exe")
        );

        let portable = build_update_info_from_manifest(
            "v1.3.2",
            Some(&manifest),
            "1.3.0",
            InstallKind::Portable,
        );
        assert!(!portable.is_installer);
        assert_eq!(
            portable.asset_name.as_deref(),
            Some("windows-dynamic-island-v1.3.2-windows-x64.exe")
        );

        let up_to_date =
            build_update_info_from_manifest("v1.3.2", None, "1.3.2", InstallKind::Portable);
        assert!(!up_to_date.update_available);
        assert!(up_to_date.download_url.is_none());
    }
}
