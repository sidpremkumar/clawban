//! Linear's due dates are days without a time or zone; a card's due date is a moment. Turning one into the other needs
//! the user's time zone, which comes in through [`LocalTime`].

use std::fmt;
use std::str::FromStr;

use clawban_domain::time::{Span, Timestamp};
use serde::{Deserialize, Deserializer, Serialize, Serializer, de};

/// A calendar day, `yyyy-MM-dd`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Day(
    /// Its noon, read as if the zone were UTC.
    Timestamp,
);

/// The text wasn't a day.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("`{0}` is not a day like 2026-12-31")]
pub struct InvalidDay(String);

/// The user's time zone.
pub trait LocalTime: Send + Sync {
    /// How far local time is ahead of UTC at `at`.
    fn utc_offset(&self, at: Timestamp) -> Span;
}

/// A zone that never changes its clocks.
#[derive(Clone, Copy, Debug)]
pub struct FixedOffset(pub Span);

/// UTC itself.
pub const UTC: FixedOffset = FixedOffset(Span::seconds(0));

impl LocalTime for FixedOffset {
    fn utc_offset(&self, _: Timestamp) -> Span {
        self.0
    }
}

const NAMES: [&str; 7] = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

impl Day {
    /// The user's day at `at`.
    pub fn of(at: Timestamp, zone: &dyn LocalTime) -> Self {
        let local = (at + zone.utc_offset(at)).unix_millis();
        let noon = local.div_euclid(86_400_000) * 86_400 + 43_200;
        Self(Timestamp::from_unix(noon))
    }

    /// The user's noon on this day.
    pub fn noon(self, zone: &dyn LocalTime) -> Timestamp {
        // The offset is asked for twice: the first answer is for a moment that may be on the other side of a change.
        let near = self.0 - zone.utc_offset(self.0);
        self.0 - zone.utc_offset(near)
    }

    /// "Thu, Dec 10".
    pub fn short(self) -> String {
        let since_epoch = self.0.unix_millis().div_euclid(86_400_000);
        let weekday = usize::try_from(since_epoch.rem_euclid(7)).unwrap_or_default();
        let text = self.to_string();
        let part = |from| text[from..from + 2].parse::<usize>().unwrap_or(1);
        format!("{}, {} {}", NAMES[weekday], MONTHS[part(5) - 1], part(8))
    }
}

impl fmt::Display for Day {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0.to_string()[..10])
    }
}

impl fmt::Debug for Day {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Day({self})")
    }
}

impl FromStr for Day {
    type Err = InvalidDay;
    fn from_str(text: &str) -> Result<Self, InvalidDay> {
        let noon = format!("{text}T12:00:00Z").parse();
        noon.ok()
            .filter(|_| text.len() == 10)
            .map(Self)
            .ok_or_else(|| InvalidDay(text.to_owned()))
    }
}

impl Serialize for Day {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Day {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        String::deserialize(deserializer)?
            .parse()
            .map_err(de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str) -> Timestamp {
        text.parse().unwrap()
    }

    #[test]
    fn a_day_is_the_users_in_any_zone() {
        let day: Day = "2026-12-25".parse().unwrap();
        for hours in [-12, -8, 0, 5, 14] {
            let zone = FixedOffset(Span::hours(hours));
            assert_eq!(Day::of(day.noon(&zone), &zone), day, "{hours}");
        }
        let west = FixedOffset(Span::hours(-8));
        assert_eq!(day.noon(&west), at("2026-12-25T20:00:00Z"));
        assert_eq!(
            Day::of(at("2026-12-26T07:59:00Z"), &west).to_string(),
            "2026-12-25"
        );
    }

    #[test]
    fn noon_uses_the_offset_of_that_noon() {
        /// Clocks go forward an hour at 10:00 UTC on 8 March 2026.
        struct Pacific;
        impl LocalTime for Pacific {
            fn utc_offset(&self, moment: Timestamp) -> Span {
                Span::hours(if moment < at("2026-03-08T10:00:00Z") {
                    -8
                } else {
                    -7
                })
            }
        }
        let noon = |day: &str| day.parse::<Day>().unwrap().noon(&Pacific);
        assert_eq!(noon("2026-03-07"), at("2026-03-07T20:00:00Z"));
        assert_eq!(noon("2026-03-08"), at("2026-03-08T19:00:00Z"));
    }

    #[test]
    fn only_real_days_are_read() {
        for bad in [
            "",
            "not a day",
            "2026-02-30",
            "2026-1-01",
            "2026-01-01T00:00:00Z",
        ] {
            assert!(bad.parse::<Day>().is_err(), "{bad}");
        }
        assert_eq!("2026-12-10".parse::<Day>().unwrap().short(), "Thu, Dec 10");
    }
}
