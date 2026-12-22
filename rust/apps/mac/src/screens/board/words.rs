//! Dates and times as the board says them.

use clawban_domain::time::{Span, Timestamp};
use clawban_integrations::linear::dates::{Day, FixedOffset, LocalTime};

use crate::platform::zone::SystemZone;
use crate::shell::state::AppState;

/// The moment the board is drawn at and the user's days around it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Now {
    pub at: Timestamp,
    /// How far local time is ahead of UTC.
    pub offset: Span,
}

impl Now {
    /// The demo is the same everywhere, so its days are UTC's.
    pub fn of(app: &AppState) -> Self {
        let at = app.now();
        let offset = if app.place.is_demo() {
            Span::seconds(0)
        } else {
            SystemZone.utc_offset(at)
        };
        Self { at, offset }
    }

    fn day(self, at: Timestamp) -> Day {
        Day::of(at, &FixedOffset(self.offset))
    }

    /// "Today", "Tomorrow", "Yesterday" or "Wed, Mar 4".
    pub fn due(self, due: Timestamp) -> String {
        let day = self.day(due);
        let near = [(0, "Today"), (1, "Tomorrow"), (-1, "Yesterday")];
        near.into_iter()
            .find(|(days, _)| self.day(self.at + Span::days(*days)) == day)
            .map_or_else(|| day.short(), |(_, name)| name.to_owned())
    }

    pub fn is_late(self, due: Timestamp) -> bool {
        due < self.at && self.day(due) != self.day(self.at)
    }

    /// "3:05 PM".
    pub fn clock(self, at: Timestamp) -> String {
        let seconds = (at + self.offset).unix_millis().div_euclid(1000);
        let minutes = seconds.div_euclid(60).rem_euclid(24 * 60);
        let (hour, minute) = (minutes / 60, minutes % 60);
        let half = if hour < 12 { "AM" } else { "PM" };
        format!("{}:{minute:02} {half}", (hour + 11) % 12 + 1)
    }

    /// "5 minutes ago", "yesterday".
    pub fn ago(self, at: Timestamp) -> String {
        let seconds = self.at.since(at).as_seconds().max(0);
        let (count, unit) = match seconds {
            ..1 => return "now".to_owned(),
            1..60 => (seconds, "second"),
            60..3600 => (seconds / 60, "minute"),
            3600..86_400 => (seconds / 3600, "hour"),
            86_400..172_800 => return "yesterday".to_owned(),
            172_800..604_800 => (seconds / 86_400, "day"),
            604_800..1_209_600 => return "last week".to_owned(),
            1_209_600..2_592_000 => (seconds / 604_800, "week"),
            2_592_000..5_184_000 => return "last month".to_owned(),
            5_184_000..31_536_000 => (seconds / 2_592_000, "month"),
            31_536_000..63_072_000 => return "last year".to_owned(),
            _ => (seconds / 31_536_000, "year"),
        };
        let s = if count == 1 { "" } else { "s" };
        format!("{count} {unit}{s} ago")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now() -> Now {
        Now {
            at: "2026-03-04T18:00:00Z".parse().unwrap(),
            offset: Span::hours(-8),
        }
    }

    #[test]
    fn a_due_date_is_named_after_the_users_day() {
        let due = |at: &str| now().due(at.parse().unwrap());
        assert_eq!(due("2026-03-05T07:00:00Z"), "Today");
        assert_eq!(due("2026-03-05T20:00:00Z"), "Tomorrow");
        assert_eq!(due("2026-03-03T20:00:00Z"), "Yesterday");
        assert_eq!(due("2026-03-14T20:00:00Z"), "Sat, Mar 14");
    }

    #[test]
    fn a_card_is_late_from_the_day_after() {
        let late = |at: &str| now().is_late(at.parse().unwrap());
        assert!(!late("2026-03-04T09:00:00Z"));
        assert!(late("2026-03-04T07:00:00Z"));
        assert!(!late("2026-03-09T07:00:00Z"));
    }

    #[test]
    fn a_time_of_day_is_the_users() {
        let clock = |at: &str| now().clock(at.parse().unwrap());
        assert_eq!(clock("2026-03-04T18:05:00Z"), "10:05 AM");
        assert_eq!(clock("2026-03-04T08:00:00Z"), "12:00 AM");
        assert_eq!(clock("2026-03-04T20:30:00Z"), "12:30 PM");
    }

    #[test]
    fn how_long_ago_in_words() {
        let ago = |seconds| now().ago(now().at - Span::seconds(seconds));
        let said = [0, 30, 60, 7200, 90_000, 260_000, 700_000].map(ago);
        assert_eq!(
            said,
            [
                "now",
                "30 seconds ago",
                "1 minute ago",
                "2 hours ago",
                "yesterday",
                "3 days ago",
                "last week",
            ]
        );
    }
}
