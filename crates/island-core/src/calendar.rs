//! Minimal, zero-dependency RFC-5545 `.ics` calendar feed parser and meeting countdown selector.
//!
//! Fetches read-only `https://` ICS feeds strictly on demand with a 2 MiB response cap so users
//! can see upcoming meetings (`"Standup in 5m · Join"`) with zero OAuth servers or idle RAM cost.

use chrono::{DateTime, Local, NaiveDate, NaiveDateTime, TimeZone, Utc};
use serde::{Deserialize, Serialize};

use crate::error::{IslandError, Result};
use crate::http::shared_http_client;

const MAX_ICS_BYTES: usize = 2 * 1024 * 1024;
const MAX_EVENTS_STORED: usize = 128;

/// Single parsed calendar event stored in the local KV cache.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CalendarEvent {
    pub title: String,
    pub start_ts: i64,
    pub end_ts: i64,
    pub join_url: Option<String>,
}

/// Actionable upcoming or in-progress meeting surfaced in the compact pill.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpcomingMeeting {
    pub title: String,
    pub starts_in_mins: i64,
    pub in_progress: bool,
    pub join_url: Option<String>,
}

/// Validates an optional `.ics` calendar feed URL (strictly `https://`, no whitespace/controls).
#[must_use]
pub fn validate_ics_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 1024 {
        return None;
    }
    if trimmed.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    if !lower.starts_with("https://") {
        return None;
    }
    Some(trimmed.to_owned())
}

/// Fetches and parses upcoming `.ics` calendar events from a validated `https://` feed URL.
///
/// # Errors
///
/// Returns [`IslandError::InvalidInput`] for invalid URLs or [`IslandError::Network`] on HTTP failure.
pub async fn fetch_ics_events(url: &str) -> Result<Vec<CalendarEvent>> {
    let clean = validate_ics_url(url).ok_or_else(|| {
        IslandError::InvalidInput("Calendar ICS URL must start with https://".into())
    })?;

    let resp = shared_http_client()?
        .get(&clean)
        .send()
        .await
        .map_err(|e| IslandError::Network(e.to_string()))?;

    if !resp.status().is_success() {
        return Err(IslandError::Network(format!(
            "Calendar feed returned HTTP {}",
            resp.status().as_u16()
        )));
    }

    if let Some(len) = resp.content_length()
        && len > MAX_ICS_BYTES as u64
    {
        return Err(IslandError::Network(
            "Calendar ICS feed exceeds 2 MiB size limit".into(),
        ));
    }

    let bytes = resp
        .bytes()
        .await
        .map_err(|e| IslandError::Network(e.to_string()))?;
    if bytes.len() > MAX_ICS_BYTES {
        return Err(IslandError::Network(
            "Calendar ICS feed exceeds 2 MiB size limit".into(),
        ));
    }

    let text = String::from_utf8_lossy(&bytes);
    let now_ts = Utc::now().timestamp();
    let cutoff_past = now_ts - 4 * 3600;
    let cutoff_future = now_ts + 48 * 3600;

    let mut events: Vec<CalendarEvent> = parse_ics_events(&text)
        .into_iter()
        .filter(|e| e.end_ts >= cutoff_past && e.start_ts <= cutoff_future)
        .collect();
    events.sort_by_key(|e| e.start_ts);
    events.truncate(MAX_EVENTS_STORED);
    Ok(events)
}

/// Parses `VEVENT` blocks from an RFC-5545 `.ics` string (pure, offline, zero unsafe).
#[must_use]
pub fn parse_ics_events(raw: &str) -> Vec<CalendarEvent> {
    let unfolded = unfold_ics_lines(raw);
    let mut events = Vec::new();
    let mut in_event = false;
    let mut summary: Option<String> = None;
    let mut start_ts: Option<i64> = None;
    let mut end_ts: Option<i64> = None;
    let mut join_url: Option<String> = None;
    let mut cancelled = false;

    for line in unfolded {
        let trimmed = line.trim();
        if trimmed.eq_ignore_ascii_case("BEGIN:VEVENT") {
            in_event = true;
            summary = None;
            start_ts = None;
            end_ts = None;
            join_url = None;
            cancelled = false;
            continue;
        }
        if trimmed.eq_ignore_ascii_case("END:VEVENT") {
            if in_event
                && !cancelled
                && let Some(start) = start_ts
            {
                let end = end_ts.filter(|&e| e > start).unwrap_or(start + 1800);
                let title = summary
                    .take()
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| "Calendar Event".to_owned());
                events.push(CalendarEvent {
                    title,
                    start_ts: start,
                    end_ts: end,
                    join_url: join_url.take(),
                });
            }
            in_event = false;
            continue;
        }
        if !in_event {
            continue;
        }

        let Some((prop_part, value_raw)) = trimmed.split_once(':') else {
            continue;
        };
        let prop_name = prop_part
            .split(';')
            .next()
            .unwrap_or("")
            .trim()
            .to_ascii_uppercase();
        let value = unescape_ics_text(value_raw.trim());

        match prop_name.as_str() {
            "SUMMARY" => summary = Some(value),
            "STATUS" if value.eq_ignore_ascii_case("CANCELLED") => cancelled = true,
            "DTSTART" => start_ts = parse_ics_timestamp(value_raw.trim()),
            "DTEND" => end_ts = parse_ics_timestamp(value_raw.trim()),
            "URL" | "LOCATION" | "DESCRIPTION" | "X-GOOGLE-CONFERENCE" if join_url.is_none() => {
                join_url = extract_meeting_url(&value);
            }
            _ => {}
        }
    }

    events.sort_by_key(|e| e.start_ts);
    events
}

/// Selects the soonest meeting starting within 60 minutes or currently in progress.
#[must_use]
pub fn next_upcoming_meeting(events: &[CalendarEvent], now_ts: i64) -> Option<UpcomingMeeting> {
    let mut best: Option<UpcomingMeeting> = None;

    for ev in events {
        if ev.end_ts <= now_ts {
            continue;
        }
        if ev.start_ts <= now_ts {
            // In-progress meeting (only surface during the first 45 minutes or until end).
            let elapsed_mins = (now_ts - ev.start_ts) / 60;
            if elapsed_mins <= 45 {
                let candidate = UpcomingMeeting {
                    title: ev.title.clone(),
                    starts_in_mins: 0,
                    in_progress: true,
                    join_url: ev.join_url.clone(),
                };
                if best.as_ref().is_none_or(|b| !b.in_progress) {
                    best = Some(candidate);
                }
            }
            continue;
        }

        let diff_secs = ev.start_ts - now_ts;
        if diff_secs <= 60 * 60 {
            let mins = (diff_secs as u64).div_ceil(60) as i64;
            let candidate = UpcomingMeeting {
                title: ev.title.clone(),
                starts_in_mins: mins.max(1),
                in_progress: false,
                join_url: ev.join_url.clone(),
            };
            let replace = match &best {
                None => true,
                Some(prev) if prev.in_progress => false,
                Some(prev) => candidate.starts_in_mins < prev.starts_in_mins,
            };
            if replace {
                best = Some(candidate);
            }
        }
    }

    best
}

fn unfold_ics_lines(raw: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in raw.lines() {
        let clean = line.strip_suffix('\r').unwrap_or(line);
        if let Some(rest) = clean.strip_prefix(' ').or_else(|| clean.strip_prefix('\t'))
            && let Some(prev) = out.last_mut()
        {
            prev.push_str(rest);
        } else {
            out.push(clean.to_owned());
        }
    }
    out
}

fn unescape_ics_text(s: &str) -> String {
    let mut clean = String::with_capacity(s.len());
    let mut iter = s.chars();
    while let Some(ch) = iter.next() {
        if ch == '\\' {
            match iter.next() {
                Some('n' | 'N') => clean.push(' '),
                Some(',') => clean.push(','),
                Some(';') => clean.push(';'),
                Some('\\') => clean.push('\\'),
                Some(other) => clean.push(other),
                None => {}
            }
        } else {
            clean.push(ch);
        }
    }
    clean
}

fn parse_ics_timestamp(raw: &str) -> Option<i64> {
    // UTC form: 20270101T143000Z
    if let Some(stripped) = raw.strip_suffix('Z')
        && let Ok(ndt) = NaiveDateTime::parse_from_str(stripped, "%Y%m%dT%H%M%S")
    {
        return Some(DateTime::<Utc>::from_naive_utc_and_offset(ndt, Utc).timestamp());
    }
    // Local / TZID form: 20270101T143000
    if let Ok(ndt) = NaiveDateTime::parse_from_str(raw, "%Y%m%dT%H%M%S") {
        return Local
            .from_local_datetime(&ndt)
            .earliest()
            .map(|dt| dt.timestamp());
    }
    // All-day date: 20270101 (skip as timed meeting countdown by returning None)
    if NaiveDate::parse_from_str(raw, "%Y%m%d").is_ok() {
        return None;
    }
    None
}

fn extract_meeting_url(text: &str) -> Option<String> {
    for token in text.split(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"' | '\'')) {
        let candidate = token.trim_end_matches(['.', ',', ';', ')', ']']);
        let lower = candidate.to_ascii_lowercase();
        let Some(rest) = lower.strip_prefix("https://") else {
            continue;
        };
        if candidate.len() > 512 {
            continue;
        }
        let Some((host, path)) = rest.split_once('/') else {
            continue;
        };
        if host.is_empty()
            || !host
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.')
        {
            continue;
        }
        let is_meeting_host = host == "meet.google.com"
            || ((host == "zoom.us" || host.ends_with(".zoom.us")) && path.starts_with("j/"))
            || (host == "teams.microsoft.com" && path.starts_with("l/meetup-join/"))
            || (host == "teams.live.com" && path.starts_with("meet/"))
            || host == "webex.com"
            || host.ends_with(".webex.com");
        if is_meeting_host {
            return Some(candidate.to_owned());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_https_ics_urls_only() {
        assert_eq!(
            validate_ics_url(" https://calendar.google.com/calendar/ical/basic.ics "),
            Some("https://calendar.google.com/calendar/ical/basic.ics".into())
        );
        assert_eq!(validate_ics_url("http://example.com/cal.ics"), None);
        assert_eq!(validate_ics_url("https://example.com/bad url.ics"), None);
        assert_eq!(validate_ics_url(""), None);
    }

    #[test]
    fn parses_folded_ics_vevent_and_selects_upcoming_meeting() {
        let sample = concat!(
            "BEGIN:VCALENDAR\r\n",
            "BEGIN:VEVENT\r\n",
            "SUMMARY:Weekly Design\\, Sync\r\n",
            "DTSTART:20270101T100000Z\r\n",
            "DTEND:20270101T103000Z\r\n",
            "DESCRIPTION:Join at https://meet.google.com/abc-\r\n",
            " defg-hij for review.\r\n",
            "END:VEVENT\r\n",
            "BEGIN:VEVENT\r\n",
            "SUMMARY:Cancelled Event\r\n",
            "STATUS:CANCELLED\r\n",
            "DTSTART:20270101T095500Z\r\n",
            "DTEND:20270101T101000Z\r\n",
            "END:VEVENT\r\n",
            "END:VCALENDAR\r\n",
        );

        let events = parse_ics_events(sample);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].title, "Weekly Design, Sync");
        assert_eq!(
            events[0].join_url.as_deref(),
            Some("https://meet.google.com/abc-defg-hij")
        );

        let five_mins_before = events[0].start_ts - 5 * 60;
        let upcoming = next_upcoming_meeting(&events, five_mins_before);
        assert_eq!(
            upcoming,
            Some(UpcomingMeeting {
                title: "Weekly Design, Sync".into(),
                starts_in_mins: 5,
                in_progress: false,
                join_url: Some("https://meet.google.com/abc-defg-hij".into()),
            })
        );

        let in_progress = next_upcoming_meeting(&events, events[0].start_ts + 120);
        assert!(in_progress.as_ref().is_some_and(|m| m.in_progress));

        let after_end = next_upcoming_meeting(&events, events[0].end_ts + 1);
        assert_eq!(after_end, None);

        assert_eq!(extract_meeting_url("https://evil.com/.zoom.us/j/123"), None);
        assert_eq!(
            extract_meeting_url("Join https://us05web.zoom.us/j/123456789."),
            Some("https://us05web.zoom.us/j/123456789".into())
        );
    }
}
