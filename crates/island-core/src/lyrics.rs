//! Synced LRC lyrics parser and lightweight LRCLIB lookup client.

use std::time::Duration;

use serde::{Deserialize, Serialize};

/// A single timestamped lyric line.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricLine {
    pub time_secs: f64,
    pub text: String,
}

/// Parses standard `[mm:ss.xx]` or `[mm:ss.xxx]` LRC synced lyrics into sorted lines.
#[must_use]
pub fn parse_lrc(lrc: &str) -> Vec<LyricLine> {
    let mut lines = Vec::new();
    for raw_line in lrc.lines() {
        let trimmed = raw_line.trim();
        if !trimmed.starts_with('[') {
            continue;
        }
        let mut cursor = trimmed;
        let mut timestamps = Vec::new();
        while let Some(rest) = cursor.strip_prefix('[') {
            let Some((tag, after)) = rest.split_once(']') else {
                break;
            };
            if let Some(secs) = parse_timestamp_tag(tag) {
                timestamps.push(secs);
            }
            cursor = after;
        }
        let lyric_text = cursor.trim();
        if timestamps.is_empty() || lyric_text.is_empty() {
            continue;
        }
        for ts in timestamps {
            lines.push(LyricLine {
                time_secs: ts,
                text: lyric_text.to_owned(),
            });
        }
    }
    lines.sort_by(|a, b| a.time_secs.total_cmp(&b.time_secs));
    lines
}

fn parse_timestamp_tag(tag: &str) -> Option<f64> {
    let (min_s, sec_s) = tag.split_once(':')?;
    let mins: f64 = min_s.trim().parse().ok()?;
    let secs: f64 = sec_s.trim().parse().ok()?;
    if mins.is_finite() && secs.is_finite() && mins >= 0.0 && secs >= 0.0 {
        Some(mins * 60.0 + secs)
    } else {
        None
    }
}

/// Finds the index of the currently active lyric line at `position_secs` via binary search.
#[must_use]
pub fn active_lyric_index(lines: &[LyricLine], position_secs: f64) -> Option<usize> {
    if lines.is_empty() || !position_secs.is_finite() {
        return None;
    }
    let idx = lines.partition_point(|line| line.time_secs <= position_secs + 0.15);
    idx.checked_sub(1)
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LrcLibResponse {
    synced_lyrics: Option<String>,
}

/// Queries the public keyless LRCLIB API for synced `.lrc` lyrics.
/// Returns `Ok(None)` cleanly if no synced lyrics exist or the service times out.
pub async fn fetch_lrclib_lyrics(
    title: &str,
    artist: &str,
    album: &str,
    duration_secs: Option<u64>,
) -> Option<Vec<LyricLine>> {
    if title.trim().is_empty() {
        return None;
    }
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(4))
        .user_agent(concat!(
            "WindowsDynamicIsland/",
            env!("CARGO_PKG_VERSION"),
            " (https://github.com/thimira20011/windows-dynamic-island)"
        ))
        .build()
        .ok()?;

    let mut params: Vec<(&str, String)> = vec![("track_name", title.trim().to_owned())];
    if !artist.trim().is_empty() {
        params.push(("artist_name", artist.trim().to_owned()));
    }
    if !album.trim().is_empty() {
        params.push(("album_name", album.trim().to_owned()));
    }
    if let Some(dur) = duration_secs
        && dur > 0
    {
        params.push(("duration", dur.to_string()));
    }

    let resp = client
        .get("https://lrclib.net/api/get")
        .query(&params)
        .send()
        .await
        .ok()?;

    if !resp.status().is_success() {
        return None;
    }

    let body: LrcLibResponse = resp.json().await.ok()?;
    let synced = body.synced_lyrics?;
    let parsed = parse_lrc(&synced);
    (!parsed.is_empty()).then_some(parsed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_multi_timestamp_lrc_and_tracks_active_line() {
        let raw = "\
[ar:Neon Harbor]
[00:12.50] City lights blur past the glass
[00:18.00][01:02.25] Driving through the static
[00:25.10] Midnight on the highway
";
        let lines = parse_lrc(raw);
        assert_eq!(lines.len(), 4);
        assert_eq!(active_lyric_index(&lines, 5.0), None);
        assert_eq!(active_lyric_index(&lines, 13.0), Some(0));
        assert_eq!(active_lyric_index(&lines, 20.0), Some(1));
        assert_eq!(active_lyric_index(&lines, 65.0), Some(3));
    }
}
