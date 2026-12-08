//! Deterministic offline natural-language date/time parser for reminders.
//!
//! Handles phrases such as:
//! - `"Call mum tomorrow at 9"`
//! - `"Call the supplier about the invoice in 25 min"`
//! - `"Standup next Mon 8:30am"`
//! - `"Take a break in 1h 15m"`
//! - `"Submit report today at 18:00"`
//! - `"Drink water at 4pm"`

use chrono::{DateTime, Datelike, Duration, Local, NaiveDate, NaiveTime, TimeZone, Weekday};

/// Parsed reminder title and target Unix epoch timestamp (seconds).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedReminder {
    pub title: String,
    pub due_at: i64,
}

/// Parses a natural-language reminder phrase relative to `now`.
///
/// Returns `None` if `input` is blank or contains no recognizable time expression.
#[must_use]
pub fn parse_natural_reminder(input: &str, now: DateTime<Local>) -> Option<ParsedReminder> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return None;
    }

    let tokens: Vec<&str> = trimmed.split_whitespace().collect();
    let lower: Vec<String> = tokens
        .iter()
        .map(|t| {
            t.trim_matches(|c: char| matches!(c, ',' | '.' | ';' | '!' | '?'))
                .to_ascii_lowercase()
        })
        .collect();

    // 1. Relative durations: "in 25 min", "in 1h 30m", "in 2 days", "in 45 sec"
    if let Some((due, start, end)) = parse_relative_duration(&lower, now) {
        let title = build_title(&tokens, start, end);
        return Some(ParsedReminder {
            title,
            due_at: due.timestamp(),
        });
    }

    // 2. Named day ("tomorrow", "today", "tonight", or weekday with optional "next") + optional time
    if let Some((due, start, end)) = parse_named_day_and_time(&lower, now) {
        let title = build_title(&tokens, start, end);
        return Some(ParsedReminder {
            title,
            due_at: due.timestamp(),
        });
    }

    // 3. Explicit clock time: "at 9", "at 14:30", "at 6pm", or bare "14:30" / "6pm"
    if let Some((due, start, end)) = parse_standalone_time(&lower, now) {
        let title = build_title(&tokens, start, end);
        return Some(ParsedReminder {
            title,
            due_at: due.timestamp(),
        });
    }

    None
}

fn parse_relative_duration(
    lower: &[String],
    now: DateTime<Local>,
) -> Option<(DateTime<Local>, usize, usize)> {
    for i in 0..lower.len() {
        if lower[i] != "in" {
            continue;
        }
        let mut cursor = i + 1;
        let mut total_secs: i64 = 0;
        let mut matched_any = false;

        while cursor < lower.len() {
            // Skip optional "and" between compound units ("in 1 hour and 30 min")
            if matched_any && lower[cursor] == "and" {
                cursor += 1;
                continue;
            }
            // Compact token like "25m", "2h", "30s", "2d"
            if let Some(secs) = parse_compact_unit(&lower[cursor]) {
                total_secs = total_secs.saturating_add(secs);
                matched_any = true;
                cursor += 1;
                continue;
            }
            // Separate number + unit: "25 min", "2 hours", "1 day"
            if cursor + 1 < lower.len()
                && let Ok(val) = lower[cursor].parse::<i64>()
                && val > 0
                && let Some(mult) = unit_multiplier(&lower[cursor + 1])
            {
                total_secs = total_secs.saturating_add(val.saturating_mul(mult));
                matched_any = true;
                cursor += 2;
                continue;
            }
            break;
        }

        if matched_any && total_secs > 0 {
            let clamped = total_secs.min(365 * 86_400);
            return Some((now + Duration::seconds(clamped), i, cursor));
        }
    }
    None
}

fn parse_compact_unit(tok: &str) -> Option<i64> {
    let split_idx = tok.find(|c: char| !c.is_ascii_digit())?;
    if split_idx == 0 {
        return None;
    }
    let val: i64 = tok[..split_idx].parse().ok()?;
    if val <= 0 {
        return None;
    }
    let mult = unit_multiplier(&tok[split_idx..])?;
    Some(val.saturating_mul(mult))
}

fn unit_multiplier(unit: &str) -> Option<i64> {
    match unit {
        "s" | "sec" | "secs" | "second" | "seconds" => Some(1),
        "m" | "min" | "mins" | "minute" | "minutes" => Some(60),
        "h" | "hr" | "hrs" | "hour" | "hours" => Some(3600),
        "d" | "day" | "days" => Some(86_400),
        "w" | "wk" | "wks" | "week" | "weeks" => Some(7 * 86_400),
        _ => None,
    }
}

fn parse_named_day_and_time(
    lower: &[String],
    now: DateTime<Local>,
) -> Option<(DateTime<Local>, usize, usize)> {
    let today = now.date_naive();

    for i in 0..lower.len() {
        let (date, default_hour, mut span_start, mut span_end) = match lower[i].as_str() {
            "tomorrow" | "tmr" | "tmrw" => (today + Duration::days(1), 9u32, i, i + 1),
            "today" => (today, 18u32, i, i + 1),
            "tonight" => (today, 20u32, i, i + 1),
            other => {
                let Some(wd) = parse_weekday(other) else {
                    continue;
                };
                let has_next = i > 0 && lower[i - 1] == "next";
                let start = if has_next { i - 1 } else { i };
                let has_on = start > 0 && lower[start - 1] == "on";
                let span_start = if has_on { start - 1 } else { start };
                let target_date = next_weekday_date(today, wd, has_next);
                (target_date, 9u32, span_start, i + 1)
            }
        };

        // Also consume preceding "on" if present for tomorrow/today.
        if span_start > 0 && lower[span_start - 1] == "on" {
            span_start -= 1;
        }

        // Check for time immediately following the day ("tomorrow at 9", "friday 14:30").
        let mut chosen_time = NaiveTime::from_hms_opt(default_hour, 0, 0)?;
        if let Some((t, next_end)) = parse_time_at_slice(lower, span_end, true) {
            chosen_time = t;
            span_end = next_end;
        } else if span_start > 0 {
            // Also support "at 9 tomorrow" (time immediately before day).
            for back in 1..=3 {
                if span_start >= back
                    && let Some((t, end)) = parse_time_at_slice(lower, span_start - back, true)
                    && end == span_start
                {
                    chosen_time = t;
                    span_start -= back;
                    break;
                }
            }
        }

        let due = combine_local_date_time(date, chosen_time, now)?;
        return Some((due, span_start, span_end));
    }

    None
}

fn parse_standalone_time(
    lower: &[String],
    now: DateTime<Local>,
) -> Option<(DateTime<Local>, usize, usize)> {
    let today = now.date_naive();

    for i in 0..lower.len() {
        let is_at = lower[i] == "at";
        // Require either "at <hour>" or an unambiguous clock format ("14:30", "6pm")
        if is_at {
            if let Some((t, end)) = parse_time_at_slice(lower, i, true) {
                let mut due = combine_local_date_time(today, t, now)?;
                if due <= now {
                    due = combine_local_date_time(today + Duration::days(1), t, now)?;
                }
                return Some((due, i, end));
            }
        } else if let Some((t, end)) = parse_time_at_slice(lower, i, false) {
            let mut due = combine_local_date_time(today, t, now)?;
            if due <= now {
                due = combine_local_date_time(today + Duration::days(1), t, now)?;
            }
            return Some((due, i, end));
        }
    }
    None
}

fn parse_time_at_slice(
    lower: &[String],
    idx: usize,
    allow_bare_hour: bool,
) -> Option<(NaiveTime, usize)> {
    if idx >= lower.len() {
        return None;
    }
    let (time_idx, had_at) = if lower[idx] == "at" {
        (idx + 1, true)
    } else {
        (idx, false)
    };
    if time_idx >= lower.len() {
        return None;
    }

    let tok = &lower[time_idx];
    let next_meridiem = lower.get(time_idx + 1).and_then(|s| match s.as_str() {
        "am" => Some(false),
        "pm" => Some(true),
        _ => None,
    });

    if let Some((h, m, has_explicit_marker)) = parse_clock_token(tok, next_meridiem) {
        if !has_explicit_marker && !had_at && !allow_bare_hour {
            return None;
        }
        let end = if next_meridiem.is_some() && !tok.ends_with("am") && !tok.ends_with("pm") {
            time_idx + 2
        } else {
            time_idx + 1
        };
        let t = NaiveTime::from_hms_opt(h, m, 0)?;
        return Some((t, end));
    }

    None
}

fn parse_clock_token(tok: &str, trailing_pm: Option<bool>) -> Option<(u32, u32, bool)> {
    let (core, inline_pm) = if let Some(s) = tok.strip_suffix("am") {
        (s, Some(false))
    } else if let Some(s) = tok.strip_suffix("pm") {
        (s, Some(true))
    } else {
        (tok, None)
    };
    let is_pm = inline_pm.or(trailing_pm);

    let (mut hour, minute, has_colon) = if let Some((h_s, m_s)) = core.split_once(':') {
        let h: u32 = h_s.parse().ok()?;
        let m: u32 = m_s.parse().ok()?;
        (h, m, true)
    } else {
        let h: u32 = core.parse().ok()?;
        (h, 0, false)
    };

    if minute >= 60 {
        return None;
    }

    match is_pm {
        Some(true) => {
            if hour == 0 || hour > 12 {
                return None;
            }
            if hour < 12 {
                hour += 12;
            }
        }
        Some(false) => {
            if hour == 0 || hour > 12 {
                return None;
            }
            if hour == 12 {
                hour = 0;
            }
        }
        None => {
            if hour >= 24 {
                return None;
            }
        }
    }

    let has_explicit_marker = has_colon || is_pm.is_some();
    Some((hour, minute, has_explicit_marker))
}

fn parse_weekday(tok: &str) -> Option<Weekday> {
    match tok {
        "mon" | "monday" => Some(Weekday::Mon),
        "tue" | "tues" | "tuesday" => Some(Weekday::Tue),
        "wed" | "wednesday" => Some(Weekday::Wed),
        "thu" | "thur" | "thurs" | "thursday" => Some(Weekday::Thu),
        "fri" | "friday" => Some(Weekday::Fri),
        "sat" | "saturday" => Some(Weekday::Sat),
        "sun" | "sunday" => Some(Weekday::Sun),
        _ => None,
    }
}

fn next_weekday_date(today: NaiveDate, target: Weekday, force_next_week: bool) -> NaiveDate {
    let cur = today.weekday().num_days_from_monday() as i64;
    let dst = target.num_days_from_monday() as i64;
    let mut delta = (dst - cur).rem_euclid(7);
    if delta == 0 || force_next_week {
        delta = if delta == 0 { 7 } else { delta };
        if force_next_week && delta < 7 {
            delta += 7;
        }
    }
    today + Duration::days(delta)
}

fn combine_local_date_time(
    date: NaiveDate,
    time: NaiveTime,
    fallback: DateTime<Local>,
) -> Option<DateTime<Local>> {
    let naive = date.and_time(time);
    Local
        .from_local_datetime(&naive)
        .earliest()
        .or_else(|| Some(fallback + Duration::hours(1)))
}

fn build_title(tokens: &[&str], skip_start: usize, skip_end: usize) -> String {
    let mut kept: Vec<&str> = Vec::with_capacity(tokens.len());
    for (idx, tok) in tokens.iter().enumerate() {
        if idx >= skip_start && idx < skip_end {
            continue;
        }
        kept.push(tok);
    }
    let joined = kept.join(" ");
    let cleaned = joined
        .trim()
        .trim_matches(|c: char| matches!(c, '-' | ':' | ',' | ';'))
        .trim();
    if cleaned.is_empty() {
        "Reminder".to_owned()
    } else {
        let mut chars = cleaned.chars();
        match chars.next() {
            Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
            None => "Reminder".to_owned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use chrono::Timelike;

    use super::*;

    fn fixed_now() -> DateTime<Local> {
        // Tuesday, 2026-12-08 10:00:00 local time
        let naive = NaiveDate::from_ymd_opt(2026, 12, 8)
            .and_then(|d| d.and_hms_opt(10, 0, 0))
            .unwrap_or_default();
        Local
            .from_local_datetime(&naive)
            .earliest()
            .unwrap_or_else(Local::now)
    }

    #[test]
    fn parses_relative_minutes_and_compound_hours() {
        let now = fixed_now();
        let parsed = parse_natural_reminder("Call the supplier about invoice in 25 min", now);
        assert!(parsed.is_some());
        if let Some(p) = parsed {
            assert_eq!(p.title, "Call the supplier about invoice");
            assert_eq!(p.due_at, (now + Duration::minutes(25)).timestamp());
        }

        let compound = parse_natural_reminder("Check build in 1h 30m", now);
        assert!(compound.is_some());
        if let Some(p) = compound {
            assert_eq!(p.title, "Check build");
            assert_eq!(p.due_at, (now + Duration::minutes(90)).timestamp());
        }
    }

    #[test]
    fn parses_tomorrow_and_weekday_and_bare_time() {
        let now = fixed_now();

        let tmr = parse_natural_reminder("Call mum tomorrow at 9", now);
        assert!(tmr.is_some());
        if let Some(p) = tmr {
            assert_eq!(p.title, "Call mum");
            let dt = Local.timestamp_opt(p.due_at, 0).single();
            assert!(dt.is_some());
            if let Some(d) = dt {
                assert_eq!(d.day(), 9);
                assert_eq!(d.hour(), 9);
                assert_eq!(d.minute(), 0);
            }
        }

        let fri = parse_natural_reminder("Pick up order #48213 Friday 14:30", now);
        assert!(fri.is_some());
        if let Some(p) = fri {
            assert_eq!(p.title, "Pick up order #48213");
            let dt = Local.timestamp_opt(p.due_at, 0).single();
            assert!(dt.is_some());
            if let Some(d) = dt {
                assert_eq!(d.weekday(), Weekday::Fri);
                assert_eq!(d.hour(), 14);
                assert_eq!(d.minute(), 30);
            }
        }

        let evening = parse_natural_reminder("Take medicine at 6pm", now);
        assert!(evening.is_some());
        if let Some(p) = evening {
            assert_eq!(p.title, "Take medicine");
            let dt = Local.timestamp_opt(p.due_at, 0).single();
            assert!(dt.is_some());
            if let Some(d) = dt {
                assert_eq!(d.day(), 8);
                assert_eq!(d.hour(), 18);
            }
        }
    }

    #[test]
    fn rejects_empty_or_timeless_phrases() {
        let now = fixed_now();
        assert!(parse_natural_reminder("", now).is_none());
        assert!(parse_natural_reminder("buy milk and bread", now).is_none());
    }
}
