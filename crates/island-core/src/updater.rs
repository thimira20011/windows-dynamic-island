//! Zero-unsafe GitHub Releases update checker with strict repository URL allowlisting and semver comparison.

use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::error::{IslandError, Result};
use crate::http::shared_http_client;

const REPO_OWNER: &str = "thimira20011";
const REPO_NAME: &str = "windows-dynamic-island";
const ALLOWED_DOWNLOAD_PREFIX: &str =
    "https://github.com/thimira20011/windows-dynamic-island/releases/download/";

/// Update availability metadata surfaced in Settings and the header badge.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub update_available: bool,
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
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.split_whitespace();
        let hash = parts.next()?;
        let rest = line[hash.len()..].trim_start();
        let file = rest.strip_prefix('*').unwrap_or(rest).trim();
        if file == target && hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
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

/// Checks GitHub Releases API for the newest published version of Windows Dynamic Island.
///
/// When `prefer_installer` is `true` (app installed under `Program Files` / `AppData\Local\Programs`),
/// prefers an NSIS `*-setup.exe` / `.msi` asset; otherwise prefers the portable `*-windows-x64.exe`.
///
/// # Errors
///
/// Returns [`IslandError::Network`] if GitHub API is unreachable or returns an error status.
pub async fn check_latest_release(
    current_version: &str,
    prefer_installer: bool,
) -> Result<UpdateInfo> {
    let api_url = format!("https://api.github.com/repos/{REPO_OWNER}/{REPO_NAME}/releases/latest");
    let client = shared_http_client()?;

    let resp = client
        .get(&api_url)
        .timeout(Duration::from_secs(12))
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| IslandError::Network(format!("Update check failed: {e}")))?;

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

    parse_github_release(&raw, current_version, prefer_installer)
}

/// Pure parser for GitHub `/releases/latest` JSON payloads.
///
/// # Errors
///
/// Returns [`IslandError::Serialization`] if JSON is malformed.
pub fn parse_github_release(
    json: &str,
    current_version: &str,
    prefer_installer: bool,
) -> Result<UpdateInfo> {
    let rel: GhRelease = serde_json::from_str(json)?;
    let latest_clean = rel
        .tag_name
        .trim()
        .trim_start_matches(['v', 'V'])
        .to_owned();
    let update_available = is_newer_semver(current_version, &latest_clean);

    let assets = rel.assets.unwrap_or_default();
    let chosen = select_release_asset(&assets, prefer_installer);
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
    prefer_installer: bool,
) -> Option<(String, String, bool)> {
    let valid: Vec<&GhAsset> = assets
        .iter()
        .filter(|a| is_official_release_download_url(&a.browser_download_url))
        .collect();

    let find_installer = || {
        valid.iter().find(|a| {
            let lower = a.name.to_ascii_lowercase();
            lower.ends_with("-setup.exe") || lower.ends_with(".msi")
        })
    };
    let find_portable = || {
        valid.iter().find(|a| {
            let lower = a.name.to_ascii_lowercase();
            lower.ends_with(".exe") && !lower.ends_with("-setup.exe")
        })
    };

    let picked = if prefer_installer {
        find_installer().or_else(find_portable)
    } else {
        find_portable().or_else(find_installer)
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
    fn parses_release_json_and_picks_matching_asset() -> Result<()> {
        let json = r###"{
            "tag_name": "v1.0.0",
            "html_url": "https://github.com/thimira20011/windows-dynamic-island/releases/tag/v1.0.0",
            "body": "## Release\n- Added live audio wave\n- Added updater",
            "published_at": "2026-12-08T12:00:00Z",
            "assets": [
                {
                    "name": "windows-dynamic-island-v1.0.0-windows-x64.exe",
                    "browser_download_url": "https://github.com/thimira20011/windows-dynamic-island/releases/download/v1.0.0/windows-dynamic-island-v1.0.0-windows-x64.exe"
                },
                {
                    "name": "Windows Dynamic Island_1.0.0_x64-setup.exe",
                    "browser_download_url": "https://github.com/thimira20011/windows-dynamic-island/releases/download/v1.0.0/Windows-setup.exe"
                },
                {
                    "name": "SHA256SUMS.txt",
                    "browser_download_url": "https://github.com/thimira20011/windows-dynamic-island/releases/download/v1.0.0/SHA256SUMS.txt"
                }
            ]
        }"###;

        let portable = parse_github_release(json, "0.5.0", false)?;
        assert!(portable.update_available);
        assert!(!portable.is_installer);
        assert_eq!(
            portable.asset_name.as_deref(),
            Some("windows-dynamic-island-v1.0.0-windows-x64.exe")
        );
        assert_eq!(
            portable.sha256_url.as_deref(),
            Some(
                "https://github.com/thimira20011/windows-dynamic-island/releases/download/v1.0.0/SHA256SUMS.txt"
            )
        );

        let installer = parse_github_release(json, "0.5.0", true)?;
        assert!(installer.is_installer);
        assert_eq!(
            installer.asset_name.as_deref(),
            Some("Windows Dynamic Island_1.0.0_x64-setup.exe")
        );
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
}
