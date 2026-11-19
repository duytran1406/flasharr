//! UTC dates for the Sonarr and Radarr calendar and air dates.
//!
//! Sonarr and Radarr exchange ISO 8601 (`2020-06-15T20:00:00Z`) and ask for a
//! calendar range as `YYYY-MM-DD`. The workspace has no date crate, and adding
//! one for two conversions a task does not name would break the dependency rule,
//! so the two conversions are written out here and pinned by tests.
//!
//! Only UTC, only the forms the two servers write. Anything else is `None`,
//! never a guessed date.

use flasharr_core::domain::time::Timestamp;

/// Milliseconds in a day.
const DAY_MS: i64 = 86_400_000;

/// The `YYYY-MM-DD` day a timestamp falls on, in UTC.
pub fn iso_day(at: Timestamp) -> String {
    let (year, month, day) = civil_from_days(at.millis().div_euclid(DAY_MS));
    format!("{year:04}-{month:02}-{day:02}")
}

/// Parses `YYYY-MM-DD` or `YYYY-MM-DDTHH:MM:SS[.fff]Z` / `+HH:MM` into a
/// timestamp.
///
/// A bare date is midnight UTC. A time is taken as given, including an offset.
/// Anything shorter or otherwise malformed is `None`.
pub fn parse_rfc3339(value: &str) -> Option<Timestamp> {
    let bytes = value.as_bytes();
    let date = value.get(..10)?;
    let (year, month, day) = split_date(date)?;
    let days = days_from_civil(year, month, day);
    if bytes.len() == 10 {
        return Some(Timestamp(days * DAY_MS));
    }
    let rest = value.get(10..)?.strip_prefix(['T', ' '])?;
    let hour: i64 = rest.get(0..2)?.parse().ok()?;
    let minute: i64 = rest.get(3..5)?.parse().ok()?;
    let second: i64 = rest.get(6..8)?.parse().ok()?;
    if !(0..24).contains(&hour) || !(0..60).contains(&minute) || !(0..61).contains(&second) {
        return None;
    }
    let mut after = rest.get(8..)?;
    let mut millis = 0;
    if let Some(fraction) = after.strip_prefix('.') {
        let digits: String = fraction.chars().take_while(char::is_ascii_digit).collect();
        if digits.is_empty() {
            return None;
        }
        let padded = format!("{digits:0<3}");
        millis = padded.get(..3)?.parse::<i64>().ok()?;
        after = &fraction[digits.len()..];
    }
    let offset_minutes = match after {
        "Z" | "z" => 0,
        other => {
            let sign = match other.as_bytes().first()? {
                b'+' => 1,
                b'-' => -1,
                _ => return None,
            };
            let hours: i64 = other.get(1..3)?.parse().ok()?;
            let minutes: i64 = other.get(4..6)?.parse().ok()?;
            sign * (hours * 60 + minutes)
        }
    };
    let local = days * DAY_MS + (hour * 3_600 + minute * 60 + second) * 1_000 + millis;
    Some(Timestamp(local - offset_minutes * 60_000))
}

fn split_date(date: &str) -> Option<(i64, i64, i64)> {
    let mut parts = date.split('-');
    let year: i64 = parts.next()?.parse().ok()?;
    let month: i64 = parts.next()?.parse().ok()?;
    let day: i64 = parts.next()?.parse().ok()?;
    if parts.next().is_some() || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    Some((year, month, day))
}

/// Howard Hinnant's `days_from_civil`: days since 1970-01-01.
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let year_of_era = year - era * 400;
    let shifted_month = (month + 9) % 12;
    let day_of_year = (153 * shifted_month + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// The inverse, `civil_from_days`.
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let day_of_era = z - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    (if month <= 2 { year + 1 } else { year }, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_days_round_trip() {
        for (ms, text) in [
            (0, "1970-01-01"),
            (86_399_999, "1970-01-01"),
            (86_400_000, "1970-01-02"),
            (1_592_179_200_000, "2020-06-15"),
            (1_592_179_199_999, "2020-06-14"),
            (1_735_689_600_000, "2025-01-01"),
        ] {
            assert_eq!(iso_day(Timestamp(ms)), text, "{ms}");
            assert_eq!(
                parse_rfc3339(text),
                Some(Timestamp(ms.div_euclid(DAY_MS) * DAY_MS))
            );
        }
    }

    #[test]
    fn parses_the_forms_sonarr_writes() {
        assert_eq!(
            parse_rfc3339("2020-06-15T20:00:00Z"),
            Some(Timestamp(1_592_251_200_000))
        );
        assert_eq!(
            parse_rfc3339("2020-06-15T20:00:00.000Z"),
            Some(Timestamp(1_592_251_200_000))
        );
        assert_eq!(
            parse_rfc3339("2020-06-15T22:00:00+02:00"),
            Some(Timestamp(1_592_251_200_000))
        );
    }

    #[test]
    fn rejects_anything_else() {
        for value in [
            "",
            "2020",
            "2020-6-15",
            "2020-06-15T",
            "2020-06-15T99:00:00Z",
            "2020-13-15T00:00:00Z",
            "2020-06-32T00:00:00Z",
            "2020-06-15T00:00:00X",
            "2020-06-15T00:00:00.Z",
        ] {
            assert_eq!(parse_rfc3339(value), None, "{value:?} must be rejected");
        }
    }

    #[test]
    fn leap_days_are_counted() {
        assert_eq!(
            parse_rfc3339("2024-02-29"),
            Some(Timestamp(1_709_164_800_000))
        );
        assert_eq!(iso_day(Timestamp(1_709_164_800_000)), "2024-02-29");
    }
}
