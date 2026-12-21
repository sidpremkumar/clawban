//! The `Clock` trait, its one real implementation, and time formatting.

use std::time::{Instant, SystemTime};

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
