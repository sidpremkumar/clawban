//! The `Clock` trait, its one real implementation, and time formatting.

use std::fmt;
use std::ops::{Add, Sub};
use std::str::FromStr;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Deserializer, Serialize, Serializer, de};

/// Where code gets the time. Take a `&dyn Clock`, so tests can hold it still or move it on.
pub trait Clock: Send + Sync {
    /// Wall-clock time, for anything stored or shown.
    fn now(&self) -> SystemTime;
    /// Monotonic time, for measuring how long something took.
    fn instant(&self) -> Instant;
}

/// The machine's clock: the only `Clock` that reads real time.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemClock;

impl Clock for SystemClock {
    #[expect(clippy::disallowed_methods, reason = "the one real Clock")]
    fn now(&self) -> SystemTime {
        SystemTime::now()
    }

    #[expect(clippy::disallowed_methods, reason = "the one real Clock")]
    fn instant(&self) -> Instant {
        Instant::now()
    }
}

/// A moment in UTC, to the millisecond. Saved as ISO 8601 (`2026-12-07T17:05:54.746Z`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Timestamp(i64);

/// The time between two moments, to the millisecond. Negative when the second comes first.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Span(i64);

/// Seconds from 1970 to the start of 2001, where Apple's dates start.
const START_OF_2001: f64 = 978_307_200.0;

/// The text wasn't an ISO 8601 date and time.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("`{0}` is not an ISO 8601 date and time")]
pub struct InvalidTimestamp(String);

impl Timestamp {
    /// This many seconds after 1970-01-01T00:00:00Z.
    pub const fn from_unix(seconds: i64) -> Self {
        Self(seconds * 1000)
    }

    /// This many milliseconds after 1970-01-01T00:00:00Z.
    pub const fn from_unix_millis(millis: i64) -> Self {
        Self(millis)
    }

    /// Milliseconds since 1970-01-01T00:00:00Z.
    pub const fn unix_millis(self) -> i64 {
        self.0
    }

    /// This many seconds after the start of 2001, as Swift saves a date. Rounded to the millisecond.
    pub fn from_apple_seconds(seconds: f64) -> Self {
        #[expect(clippy::cast_possible_truncation, reason = "`as` stops at the ends")]
        Self(((seconds + START_OF_2001) * 1000.0).round() as i64)
    }

    /// Seconds since the start of 2001, as Swift saves a date.
    pub fn apple_seconds(self) -> f64 {
        #[expect(
            clippy::cast_precision_loss,
            reason = "milliseconds of any real date fit"
        )]
        let since_1970 = self.0 as f64 / 1000.0;
        since_1970 - START_OF_2001
    }

    /// How long after `earlier` this is.
    pub const fn since(self, earlier: Self) -> Span {
        Span(self.0 - earlier.0)
    }
}

impl From<SystemTime> for Timestamp {
    fn from(time: SystemTime) -> Self {
        let millis = |d: Duration| i64::try_from(d.as_millis()).unwrap_or(i64::MAX);
        match time.duration_since(UNIX_EPOCH) {
            Ok(after) => Self(millis(after)),
            Err(before) => Self(-millis(before.duration())),
        }
    }
}

impl Add<Span> for Timestamp {
    type Output = Self;
    fn add(self, span: Span) -> Self {
        Self(self.0 + span.0)
    }
}

impl Sub<Span> for Timestamp {
    type Output = Self;
    fn sub(self, span: Span) -> Self {
        Self(self.0 - span.0)
    }
}

impl Span {
    /// This many seconds.
    pub const fn seconds(n: i64) -> Self {
        Self(n * 1000)
    }

    /// This many minutes.
    pub const fn minutes(n: i64) -> Self {
        Self::seconds(n * 60)
    }

    /// This many hours.
    pub const fn hours(n: i64) -> Self {
        Self::minutes(n * 60)
    }

    /// This many days.
    pub const fn days(n: i64) -> Self {
        Self::hours(n * 24)
    }

    /// Whole seconds, rounded towards zero.
    pub const fn as_seconds(self) -> i64 {
        self.0 / 1000
    }

    /// "5m", "3h", "2d": how long something has waited. Never negative.
    pub fn compact(self) -> String {
        let s = self.as_seconds().max(0);
        match s {
            ..3600 => format!("{}m", s / 60),
            3600..86_400 => format!("{}h", s / 3600),
            _ => format!("{}d", s / 86_400),
        }
    }

    /// "40s ago", "12m ago", "3h ago". Never negative.
    pub fn ago(self) -> String {
        let s = self.as_seconds().max(0);
        match s {
            ..90 => format!("{s}s ago"),
            90..5400 => format!("{}m ago", s / 60),
            _ => format!("{}h ago", s / 3600),
        }
    }
}

const DAY_MILLIS: i64 = 86_400_000;

/// Days from 1970-01-01 to a date in the Gregorian calendar.
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    // Years start in March, so a leap day is the last of its year.
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let of_era = year.rem_euclid(400);
    let of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468
}

/// The year, month and day `days` after 1970-01-01.
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let of_era = z.rem_euclid(146_097);
    let year_of_era = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted = (5 * of_year + 2) / 153;
    let month = if shifted < 10 {
        shifted + 3
    } else {
        shifted - 9
    };
    let year = year_of_era + z.div_euclid(146_097) * 400 + i64::from(month <= 2);
    (year, month, of_year - (153 * shifted + 2) / 5 + 1)
}

impl fmt::Display for Timestamp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (year, month, day) = civil_from_days(self.0.div_euclid(DAY_MILLIS));
        let of_day = self.0.rem_euclid(DAY_MILLIS);
        let (seconds, millis) = (of_day / 1000, of_day % 1000);
        write!(
            f,
            "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}",
            seconds / 3600,
            seconds / 60 % 60,
            seconds % 60
        )?;
        if millis != 0 {
            write!(f, ".{millis:03}")?;
        }
        f.write_str("Z")
    }
}

fn parse_iso(text: &str) -> Option<Timestamp> {
    let number = |from: usize, to: usize| -> Option<i64> {
        let part = text.get(from..to)?;
        if part.bytes().all(|b| b.is_ascii_digit()) {
            part.parse().ok()
        } else {
            None
        }
    };
    let bytes = text.as_bytes();
    let mark = |at: usize, wanted: &[u8]| bytes.get(at).is_some_and(|b| wanted.contains(b));
    if !(mark(4, b"-") && mark(7, b"-") && mark(10, b"Tt") && mark(13, b":") && mark(16, b":")) {
        return None;
    }
    let (year, month, day) = (number(0, 4)?, number(5, 7)?, number(8, 10)?);
    let (hour, minute, second) = (number(11, 13)?, number(14, 16)?, number(17, 19)?);
    if hour > 23 || minute > 59 || second > 60 || !(1..=12).contains(&month) {
        return None;
    }
    let days = days_from_civil(year, month, day);
    if civil_from_days(days) != (year, month, day) {
        return None;
    }
    let mut rest = text.get(19..)?;
    let mut millis = 0;
    if let Some(fraction) = rest.strip_prefix('.') {
        let len = fraction.bytes().take_while(u8::is_ascii_digit).count();
        if len == 0 {
            return None;
        }
        // Milliseconds only; finer digits are dropped.
        millis = format!("{:0<3}", &fraction[..len.min(3)]).parse().ok()?;
        rest = &fraction[len..];
    }
    let offset_minutes = match rest {
        "Z" | "z" => 0,
        _ => {
            let sign = if rest.starts_with('+') {
                1
            } else if rest.starts_with('-') {
                -1
            } else {
                return None;
            };
            let digits = rest[1..].replacen(':', "", 1);
            if digits.len() != 4 || !digits.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            let of = |r: std::ops::Range<usize>| digits[r].parse::<i64>().ok();
            sign * (of(0..2)? * 60 + of(2..4)?)
        }
    };
    let seconds = hour * 3600 + minute * 60 + second - offset_minutes * 60;
    Some(Timestamp(days * DAY_MILLIS + seconds * 1000 + millis))
}

impl FromStr for Timestamp {
    type Err = InvalidTimestamp;
    fn from_str(text: &str) -> Result<Self, InvalidTimestamp> {
        parse_iso(text).ok_or_else(|| InvalidTimestamp(text.to_owned()))
    }
}

impl Serialize for Timestamp {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Timestamp {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        String::deserialize(deserializer)?
            .parse()
            .map_err(de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    // RecentlyFinishedTests
    #[test]
    fn parses_t3_timestamps() {
        let whole: Timestamp = "2026-12-07T17:05:54Z".parse().unwrap();
        let fraction: Timestamp = "2026-12-07T17:05:54.746Z".parse().unwrap();
        assert_eq!(fraction.unix_millis() - whole.unix_millis(), 746);
        assert!("nope".parse::<Timestamp>().is_err());
    }

    #[test]
    fn counts_from_2001_as_swift_does() {
        let start: Timestamp = "2001-01-01T00:00:00Z".parse().unwrap();
        assert_eq!(Timestamp::from_apple_seconds(0.0), start);
        // Swift's own number is a hair under the millisecond.
        let time: Timestamp = "2026-07-29T03:06:40.746Z".parse().unwrap();
        assert_eq!(Timestamp::from_apple_seconds(806_987_200.745_999_9), time);
        assert_eq!(Timestamp::from_apple_seconds(time.apple_seconds()), time);
    }

    #[test]
    fn reads_offsets_and_refuses_impossible_dates() {
        let utc: Timestamp = "2026-03-01T00:30:00Z".parse().unwrap();
        assert_eq!("2026-03-01T02:30:00+02:00".parse(), Ok(utc));
        assert_eq!("2026-02-28T17:30:00-0700".parse(), Ok(utc));
        assert_eq!(utc, Timestamp::from_unix(1_772_325_000));
        for bad in [
            "2026-02-29T00:00:00Z",
            "2026-13-01T00:00:00Z",
            "2026-01-01T24:00:00Z",
            "2026-01-01T00:00:00",
            "2026-01-01T00:00:00.Z",
        ] {
            assert!(bad.parse::<Timestamp>().is_err(), "{bad}");
        }
    }

    #[test]
    fn spans_read_as_people_say_them() {
        assert_eq!(Span::seconds(-5).compact(), "0m");
        assert_eq!(Span::minutes(59).compact(), "59m");
        assert_eq!(Span::hours(23).compact(), "23h");
        assert_eq!(Span::days(2).compact(), "2d");
        assert_eq!(Span::seconds(89).ago(), "89s ago");
        assert_eq!(Span::minutes(89).ago(), "89m ago");
        assert_eq!(Span::minutes(90).ago(), "1h ago");
    }

    proptest! {
        #[test]
        fn every_moment_round_trips(millis in -62_135_596_800_000_i64..253_402_300_800_000) {
            let at = Timestamp::from_unix_millis(millis);
            prop_assert_eq!(at.to_string().parse(), Ok(at));
        }
    }
}
