//! The Mac's time zone.

use clawban_domain::time::{Span, Timestamp};
use clawban_integrations::linear::dates::LocalTime;
use objc2_foundation::{NSDate, NSTimeZone};

pub struct SystemZone;

impl LocalTime for SystemZone {
    fn utc_offset(&self, at: Timestamp) -> Span {
        #[expect(
            clippy::cast_precision_loss,
            reason = "dates are far below 2^53 milliseconds"
        )]
        let date = NSDate::dateWithTimeIntervalSince1970(at.unix_millis() as f64 / 1000.0);
        let seconds = NSTimeZone::localTimeZone().secondsFromGMTForDate(&date);
        Span::seconds(i64::try_from(seconds).unwrap_or(0))
    }
}
