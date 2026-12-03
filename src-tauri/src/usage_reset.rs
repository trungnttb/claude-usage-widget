//! Date/time formats emitted by the CLI are prose, not a stable wire format.

use std::sync::LazyLock;

use chrono::{
    DateTime, Datelike, Duration, FixedOffset, Local, NaiveDate, NaiveDateTime, NaiveTime, TimeZone,
};
use chrono_tz::Tz;
use regex::Regex;

static CLOCK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^(\d{1,2})(?::(\d{2}))?\s*(am|pm)?$").unwrap());
static RELATIVE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(\d+)\s*(days?|d|hours?|hrs?|h|minutes?|mins?|m|seconds?|secs?|s)").unwrap()
});
static CLOCK_SUFFIX: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^(.*?)\s+(\d{1,2}(?::\d{2})?\s*(?:am|pm)?)$").unwrap());

#[derive(Clone, Copy)]
enum Zone {
    Local,
    Named(Tz),
    Offset(FixedOffset),
}

impl Zone {
    fn date_at(self, now: i64) -> Option<NaiveDate> {
        let utc = DateTime::from_timestamp(now, 0)?;
        Some(match self {
            Self::Local => utc.with_timezone(&Local).date_naive(),
            Self::Named(zone) => utc.with_timezone(&zone).date_naive(),
            Self::Offset(zone) => utc.with_timezone(&zone).date_naive(),
        })
    }

    fn timestamp(self, date: NaiveDate, time: NaiveTime) -> Option<i64> {
        let dt = date.and_time(time);
        // A repeated or nonexistent DST wall-clock time has no unique instant.
        match self {
            Self::Local => Local
                .from_local_datetime(&dt)
                .single()
                .map(|d| d.timestamp()),
            Self::Named(zone) => zone
                .from_local_datetime(&dt)
                .single()
                .map(|d| d.timestamp()),
            Self::Offset(zone) => zone
                .from_local_datetime(&dt)
                .single()
                .map(|d| d.timestamp()),
        }
    }
}

/// Accepts IANA zones (including aliases), UTC/GMT, and numeric UTC offsets.
fn zone(text: &str) -> Option<Zone> {
    if let Ok(zone) = text.parse::<Tz>() {
        return Some(Zone::Named(zone));
    }
    if text.eq_ignore_ascii_case("utc") || text.eq_ignore_ascii_case("gmt") || text == "Z" {
        return FixedOffset::east_opt(0).map(Zone::Offset);
    }
    let offset = text
        .strip_prefix("UTC")
        .or_else(|| text.strip_prefix("GMT"))
        .unwrap_or(text);
    let stamp = format!("2000-01-01T00:00:00{offset}");
    DateTime::parse_from_rfc3339(&stamp)
        .ok()
        .map(|d| Zone::Offset(*d.offset()))
}

/// Normalizes whitespace, but keeps the date's meaning and timezone explicit.
pub(crate) fn parse_reset(text: &str, now: i64) -> Option<i64> {
    let normalized = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut text = normalized.trim().trim_end_matches('.');
    if let Ok(dt) = DateTime::parse_from_rfc3339(text) {
        return Some(dt.timestamp());
    }
    if let Ok(dt) = DateTime::parse_from_rfc2822(text) {
        return Some(dt.timestamp());
    }
    let mut tz = Zone::Local;
    if text.ends_with(')') {
        let (body, name) = text.rsplit_once('(')?;
        tz = zone(name.trim_end_matches(')').trim())?;
        text = body.trim();
    } else if let Some((body, name)) = text.rsplit_once(' ') {
        if let Some(parsed) = zone(name) {
            tz = parsed;
            text = body.trim();
        }
    }
    let lower = text.to_ascii_lowercase();
    let text = lower.trim();
    if let Some(duration) = text.strip_prefix("in ") {
        let mut seconds = 0i64;
        let mut end = 0;
        let mut found = false;
        for caps in RELATIVE.captures_iter(duration) {
            let matched = caps.get(0)?;
            let gap = duration[end..matched.start()].trim();
            if !gap.is_empty() && gap != "," && gap != "and" {
                return None;
            }
            let value: i64 = caps[1].parse().ok()?;
            let unit = match &caps[2][..1] {
                "d" => 86400,
                "h" => 3600,
                "m" => 60,
                _ => 1,
            };
            seconds = seconds.checked_add(value.checked_mul(unit)?)?;
            end = matched.end();
            found = true;
        }
        if !found || !duration[end..].trim().is_empty() {
            return None;
        }
        let result = now.checked_add(seconds)?;
        DateTime::from_timestamp(result, 0)?;
        return Some(result);
    }
    let today = tz.date_at(now)?;
    let text = text.strip_prefix("at ").unwrap_or(text);
    if let Some((hour, minute)) = parse_clock(text) {
        let time = NaiveTime::from_hms_opt(hour, minute, 0)?;
        let candidate = tz.timestamp(today, time)?;
        return if candidate >= now {
            Some(candidate)
        } else {
            tz.timestamp(today.succ_opt()?, time)
        };
    }
    for format in [
        "%Y-%m-%d %H:%M:%S",
        "%Y-%m-%d %H:%M",
        "%Y-%m-%dt%H:%M:%S",
        "%Y-%m-%dt%H:%M",
    ] {
        if let Ok(dt) = NaiveDateTime::parse_from_str(text, format) {
            return tz.timestamp(dt.date(), dt.time());
        }
    }
    let text = text.replace(',', " ").replace(" at ", " ");
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let caps = CLOCK_SUFFIX.captures(&text)?;
    let (hour, minute) = parse_clock(&caps[2])?;
    let time = NaiveTime::from_hms_opt(hour, minute, 0)?;
    let date = caps[1].trim();
    match date {
        "today" => return tz.timestamp(today, time),
        "tomorrow" => return tz.timestamp(today.succ_opt()?, time),
        _ => {}
    }
    // A weekday is decorative when a full date follows it.
    let words: Vec<_> = date.split_whitespace().collect();
    let date = if words.len() > 1 && weekday(words[0]).is_some() {
        words[1..].join(" ")
    } else {
        date.to_owned()
    };
    if let Some(day) = weekday(&date) {
        let delta =
            (i64::from(day) - i64::from(today.weekday().num_days_from_monday())).rem_euclid(7);
        let candidate_date = today.checked_add_signed(Duration::days(delta))?;
        let candidate = tz.timestamp(candidate_date, time)?;
        return if candidate >= now {
            Some(candidate)
        } else {
            tz.timestamp(candidate_date.checked_add_signed(Duration::days(7))?, time)
        };
    }
    for format in ["%Y-%m-%d", "%b %d %Y", "%B %d %Y", "%d %b %Y", "%d %B %Y"] {
        if let Ok(date) = NaiveDate::parse_from_str(&date, format) {
            return tz.timestamp(date, time);
        }
    }
    // CLI dates without a year refer to the occurrence nearest the reading.
    [today.year() - 1, today.year(), today.year() + 1]
        .into_iter()
        .filter_map(|year| {
            let date = format!("{date} {year}");
            ["%b %d %Y", "%B %d %Y", "%d %b %Y", "%d %B %Y"]
                .into_iter()
                .find_map(|format| NaiveDate::parse_from_str(&date, format).ok())
                .and_then(|date| tz.timestamp(date, time))
        })
        .min_by_key(|candidate| candidate.abs_diff(now))
}

fn weekday(text: &str) -> Option<u32> {
    match text {
        "mon" | "monday" => Some(0),
        "tue" | "tuesday" => Some(1),
        "wed" | "wednesday" => Some(2),
        "thu" | "thursday" => Some(3),
        "fri" | "friday" => Some(4),
        "sat" | "saturday" => Some(5),
        "sun" | "sunday" => Some(6),
        _ => None,
    }
}

pub(crate) fn parse_clock(text: &str) -> Option<(u32, u32)> {
    let caps = CLOCK.captures(text.trim())?;
    let mut hour: u32 = caps[1].parse().ok()?;
    let minute: u32 = caps.get(2).map_or(Some(0), |m| m.as_str().parse().ok())?;
    if minute > 59 {
        return None;
    }
    if let Some(meridiem) = caps.get(3) {
        if !(1..=12).contains(&hour) {
            return None;
        }
        hour %= 12;
        if meridiem.as_str().eq_ignore_ascii_case("pm") {
            hour += 12;
        }
    } else if hour > 23 || caps.get(2).is_none() {
        return None;
    }
    Some((hour, minute))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stamp(text: &str) -> i64 {
        DateTime::parse_from_rfc3339(text).unwrap().timestamp()
    }

    #[test]
    fn equivalent_absolute_formats_and_timezones() {
        let now = stamp("2026-12-03T12:00:00+07:00");
        let expected = stamp("2026-12-03T14:40:00+07:00");
        for text in [
            "Dec 3 at 2:40pm (Asia/Saigon)",
            "Dec 3, 2:40pm (Asia/Ho_Chi_Minh)",
            "December 3, 2026 at 2:40 PM (Asia/Saigon)",
            "3 December 2026 at 14:40 (Asia/Saigon)",
            "Thu, Dec 3 at 14:40 (Asia/Saigon)",
            "Thursday at 14:40 (Asia/Saigon)",
            "today at 14:40 (Asia/Saigon)",
            "at 14:40 (Asia/Saigon)",
            "2026-12-03 14:40 (Asia/Saigon)",
            "2026-12-03T14:40:00+07:00",
            "Thu, 03 Dec 2026 14:40:00 +0700",
            "Dec\u{a0}3 at 2:40\u{202f}PM (Asia/Saigon)",
            "Dec 3 at 07:40 UTC",
            "Dec 3 at 07:40 (Etc/UTC)",
            "Dec 3 at 14:40 (UTC+07:00)",
            "Dec 3 at 14:40 +07:00",
            "Dec 3 at 2:40am (America/New_York)",
        ] {
            assert_eq!(parse_reset(text, now), Some(expected), "{text}");
        }
    }

    #[test]
    fn time_only_rolls_over_in_the_reports_zone() {
        let now = stamp("2026-12-03T23:00:00+07:00");
        let expected = stamp("2026-12-04T02:00:00+07:00");
        for text in ["2am (Asia/Saigon)", "tomorrow at 02:00 (Asia/Saigon)"] {
            assert_eq!(parse_reset(text, now), Some(expected));
        }
        assert_eq!(
            parse_reset(
                "Jan 1 at 2am (Asia/Saigon)",
                stamp("2026-12-31T23:00:00+07:00")
            ),
            Some(stamp("2027-01-01T02:00:00+07:00"))
        );
    }

    #[test]
    fn relative_durations_are_fully_consumed() {
        let now = stamp("2026-12-03T12:00:00Z");
        for text in [
            "in 2h 30m",
            "in 2h30m",
            "in 2 hours 30 minutes",
            "in 2 hours and 30 minutes",
            "in 150 minutes",
        ] {
            assert_eq!(parse_reset(text, now), Some(now + 9000), "{text}");
        }
        assert_eq!(
            parse_reset("in 1 day, 2 hrs 3 mins 4 secs", now),
            Some(now + 93784)
        );
        for text in [
            "in",
            "in a while",
            "in -2h",
            "in 2h garbage",
            "in 2h 3",
            "in 999999999999999999999h",
        ] {
            assert_eq!(parse_reset(text, now), None, "{text}");
        }
    }

    #[test]
    fn ambiguous_dates_unknown_zones_and_dst_are_not_guessed() {
        let now = stamp("2026-12-03T12:00:00Z");
        for text in [
            "03/04/2026 14:40",
            "Feb 30 at 2pm",
            "Dec 3 at 25:00",
            "Dec 3 at 2:99pm",
            "Dec 3 at 2pm (Unknown/Zone)",
            "Dec 3 at 2pm (CST)",
            "someday at 2pm",
            "Dec 3 at 2",
            "Mar 8 2026 at 2:30am (America/New_York)",
            "Nov 1 2026 at 1:30am (America/New_York)",
        ] {
            assert_eq!(parse_reset(text, now), None, "{text}");
        }
        assert_eq!(
            parse_reset("Jul 3 2026 at 2pm (America/New_York)", now),
            Some(stamp("2026-07-03T18:00:00Z"))
        );
    }

    #[test]
    fn clocks_accept_12_and_24_hours_without_confusing_midnight() {
        for (text, expected) in [
            ("12am", (0, 0)),
            ("12 PM", (12, 0)),
            ("00:00", (0, 0)),
            ("23:59", (23, 59)),
            ("4am", (4, 0)),
        ] {
            assert_eq!(parse_clock(text), Some(expected));
        }
        for text in ["0am", "13pm", "24:00", "12:60", "4", ""] {
            assert_eq!(parse_clock(text), None);
        }
    }
}
