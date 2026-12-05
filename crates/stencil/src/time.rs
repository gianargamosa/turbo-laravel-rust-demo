//! Dates for the `date` and `ago` pipes, without a date library: a moment is read from a Unix
//! timestamp or an ISO 8601 string and kept with the UTC offset it was written in, so it
//! displays in that time zone.

use std::fmt::Write;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::Value as Json;

use crate::value::Value;

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
const WEEKDAYS: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];

/// A moment: seconds since the Unix epoch in UTC, and the offset from UTC it was written in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Moment {
    utc: i64,
    offset: i32,
}

impl Moment {
    /// Reads a Unix timestamp in seconds, or an ISO 8601 date or date and time, such as
    /// `2026-03-07`, `2026-03-07 09:05`, or `2026-03-07T09:05:03.25+08:00`. A time without an
    /// offset is taken to be UTC.
    pub(crate) fn of(value: &Value<'_>) -> Option<Self> {
        if let Some(seconds) = value.as_i64() {
            return Some(Self {
                utc: seconds,
                offset: 0,
            });
        }
        if let Some(seconds) = value.as_f64() {
            #[expect(clippy::cast_possible_truncation, reason = "a timestamp's fraction isn't displayed")]
            return seconds.is_finite().then(|| Self {
                utc: seconds.floor() as i64,
                offset: 0,
            });
        }
        if let Some(Json::String(text)) = value.as_json() {
            return parse(text);
        }
        parse(value.as_str()?)
    }

    pub(crate) fn now() -> Self {
        let utc = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| i64::try_from(since.as_secs()).unwrap_or(i64::MAX));
        Self { utc, offset: 0 }
    }

    /// Formats the moment with `strftime`'s common specifiers: `%Y %y %m %d %e %j %H %I %M %S
    /// %p %b %B %a %A %z %%`.
    pub(crate) fn format(self, pattern: &str) -> String {
        let local = self.utc + i64::from(self.offset);
        let days = local.div_euclid(86_400);
        let seconds = local.rem_euclid(86_400);
        let (year, month, day) = civil_from_days(days);
        let (hour, minute, second) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
        let weekday = usize::try_from((days + 4).rem_euclid(7)).unwrap_or_default();
        let month_name = MONTHS[usize::try_from(month - 1).unwrap_or_default()];
        let day_of_year = days - days_from_civil(year, 1, 1) + 1;

        let mut out = String::with_capacity(pattern.len() + 8);
        let mut chars = pattern.chars();
        while let Some(c) = chars.next() {
            if c != '%' {
                out.push(c);
                continue;
            }
            let _ = match chars.next() {
                Some('Y') => write!(out, "{year}"),
                Some('y') => write!(out, "{:02}", year.rem_euclid(100)),
                Some('m') => write!(out, "{month:02}"),
                Some('d') => write!(out, "{day:02}"),
                Some('e') => write!(out, "{day:>2}"),
                Some('j') => write!(out, "{day_of_year:03}"),
                Some('H') => write!(out, "{hour:02}"),
                Some('I') => write!(out, "{:02}", if hour % 12 == 0 { 12 } else { hour % 12 }),
                Some('M') => write!(out, "{minute:02}"),
                Some('S') => write!(out, "{second:02}"),
                Some('p') => write!(out, "{}", if hour < 12 { "AM" } else { "PM" }),
                Some('b') => write!(out, "{}", &month_name[..3]),
                Some('B') => write!(out, "{month_name}"),
                Some('a') => write!(out, "{}", &WEEKDAYS[weekday][..3]),
                Some('A') => write!(out, "{}", WEEKDAYS[weekday]),
                Some('z') => {
                    let sign = if self.offset < 0 { '-' } else { '+' };
                    let offset = self.offset.unsigned_abs();
                    write!(out, "{sign}{:02}{:02}", offset / 3600, offset / 60 % 60)
                }
                Some(other) if other != '%' => write!(out, "%{other}"),
                _ => write!(out, "%"),
            };
        }
        out
    }

    /// How long ago the moment was, or how long until it, in English: `just now`,
    /// `5 minutes ago`, `in 2 days`.
    pub(crate) fn ago(self, now: Self) -> String {
        let difference = now.utc - self.utc;
        let seconds = difference.unsigned_abs();
        let (count, unit) = match seconds {
            0..60 => return "just now".to_owned(),
            60..3_600 => (seconds / 60, "minute"),
            3_600..86_400 => (seconds / 3_600, "hour"),
            86_400..2_592_000 => (seconds / 86_400, "day"),
            2_592_000..31_536_000 => (seconds / 2_592_000, "month"),
            _ => (seconds / 31_536_000, "year"),
        };
        let plural = if count == 1 { "" } else { "s" };
        if difference > 0 {
            format!("{count} {unit}{plural} ago")
        } else {
            format!("in {count} {unit}{plural}")
        }
    }
}

fn parse(text: &str) -> Option<Moment> {
    let text = text.trim();
    let bytes = text.as_bytes();
    let number = |range: std::ops::Range<usize>| -> Option<i64> {
        let digits = text.get(range)?;
        digits
            .bytes()
            .all(|b| b.is_ascii_digit())
            .then(|| digits.parse().ok())?
    };

    if bytes.get(4) != Some(&b'-') || bytes.get(7) != Some(&b'-') {
        return None;
    }
    let (year, month, day) = (number(0..4)?, number(5..7)?, number(8..10)?);
    if !(1..=12).contains(&month) || day < 1 || day > days_in_month(year, month) {
        return None;
    }
    let mut seconds = 0;
    let mut offset = 0;
    let mut rest = &text[10..];

    if let Some(time) = rest.strip_prefix(['T', 't', ' ']) {
        let time_bytes = time.as_bytes();
        if time_bytes.get(2) != Some(&b':') {
            return None;
        }
        let field = |range: std::ops::Range<usize>| -> Option<i64> {
            let digits = time.get(range)?;
            digits
                .bytes()
                .all(|b| b.is_ascii_digit())
                .then(|| digits.parse().ok())?
        };
        let (hour, minute) = (field(0..2)?, field(3..5)?);
        let mut used = 5;
        let second = if time_bytes.get(5) == Some(&b':') {
            used = 8;
            field(6..8)?
        } else {
            0
        };
        if hour > 23 || minute > 59 || second > 60 {
            return None;
        }
        if time_bytes.get(used) == Some(&b'.') {
            used += 1 + time[used + 1..].bytes().take_while(u8::is_ascii_digit).count();
        }
        seconds = hour * 3600 + minute * 60 + second;
        rest = &time[used..];

        match rest.as_bytes().first() {
            None => {}
            Some(b'Z' | b'z') if rest.len() == 1 => rest = "",
            Some(sign @ (b'+' | b'-')) => {
                let zone = rest[1..].replace(':', "");
                if zone.len() != 4 || !zone.bytes().all(|b| b.is_ascii_digit()) {
                    return None;
                }
                let hours: i32 = zone[..2].parse().ok()?;
                let minutes: i32 = zone[2..].parse().ok()?;
                offset = (hours * 3600 + minutes * 60) * if *sign == b'-' { -1 } else { 1 };
                rest = "";
            }
            _ => return None,
        }
    }
    if !rest.is_empty() {
        return None;
    }

    let local = days_from_civil(year, month, day) * 86_400 + seconds;
    Some(Moment {
        utc: local - i64::from(offset),
        offset,
    })
}

const fn is_leap(year: i64) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

const fn days_in_month(year: i64, month: i64) -> i64 {
    match month {
        2 if is_leap(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// Days since 1970-01-01 for a date in the proleptic Gregorian calendar, after Howard
/// Hinnant's `days_from_civil`.
const fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let day_of_year = (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// The date `days` after 1970-01-01, after Howard Hinnant's `civil_from_days`.
const fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let days = days + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days - era * 146_097;
    let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    let year = year_of_era + era * 400 + if month <= 2 { 1 } else { 0 };
    (year, month, day)
}

#[cfg(test)]
mod tests {
    use super::{civil_from_days, days_from_civil};

    #[test]
    fn days_round_trip_across_centuries_and_leap_years() {
        for days in (-800_000..800_000).step_by(37) {
            let (year, month, day) = civil_from_days(days);
            assert_eq!(days_from_civil(year, month, day), days);
        }
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(days_from_civil(2000, 2, 29), 11_016);
    }
}
