//! What the tests in this folder share.

use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use clawban_domain::time::{Clock, SystemClock};

/// When every test takes place, in seconds.
pub(crate) const NOW: u64 = 1_797_336_000;

/// A clock that stands still until it's told to go on.
pub(crate) struct TestClock(Mutex<SystemTime>);

impl TestClock {
    pub(crate) fn new() -> Self {
        Self(Mutex::new(UNIX_EPOCH + Duration::from_secs(NOW)))
    }

    pub(crate) fn go_on(&self, by: Duration) {
        *self.0.lock().unwrap() += by;
    }
}

impl Clock for TestClock {
    fn now(&self) -> SystemTime {
        *self.0.lock().unwrap()
    }

    fn instant(&self) -> Instant {
        SystemClock.instant()
    }
}
