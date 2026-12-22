//! Doing something over and over on a background thread, until told to stop.

use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::Duration;

use clawban_domain::time::{Clock, Span, Timestamp};

/// Tells a [`Poller`] to stop. Clones share one switch, and turning it can't be undone.
#[derive(Clone, Debug, Default)]
pub struct CancelToken {
    shared: Arc<(Mutex<bool>, Condvar)>,
}

impl CancelToken {
    /// Stops whoever holds a clone, waking them if they wait.
    pub fn cancel(&self) {
        let (cancelled, woken) = &*self.shared;
        *cancelled.lock().unwrap_or_else(PoisonError::into_inner) = true;
        woken.notify_all();
    }

    pub fn is_cancelled(&self) -> bool {
        *self.shared.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Waits for `time`, or less when cancelled. Whether it was cancelled.
    fn wait(&self, time: Duration) -> bool {
        let (cancelled, woken) = &*self.shared;
        let cancelled = cancelled.lock().unwrap_or_else(PoisonError::into_inner);
        *woken
            .wait_timeout_while(cancelled, time, |cancelled| !*cancelled)
            .unwrap_or_else(PoisonError::into_inner)
            .0
    }
}

/// Repeats work at an interval, which doubles with every failure in a row.
pub struct Poller {
    clock: Arc<dyn Clock>,
    every: Span,
    at_most: Span,
    failures: u32,
    last: Option<Timestamp>,
}

impl Poller {
    /// Works at once, then `every` so often; after failures it waits longer, up to `at_most`.
    pub fn new(clock: Arc<dyn Clock>, every: Span, at_most: Span) -> Self {
        Self {
            clock,
            every,
            at_most,
            failures: 0,
            last: None,
        }
    }

    /// Repeats `work` until `cancel`. Blocks, so give it a thread of its own.
    pub fn run<E>(mut self, cancel: &CancelToken, mut work: impl FnMut() -> Result<(), E>) {
        while !cancel.is_cancelled() {
            let wait = self.tick(&mut work);
            if cancel.wait(wait) {
                return;
            }
        }
    }

    /// Does the work if its time has come. How long to wait before asking again.
    pub fn tick<E>(&mut self, work: impl FnOnce() -> Result<(), E>) -> Duration {
        let now = Timestamp::from(self.clock.now());
        if let Some(last) = self.last {
            let left = (last + self.delay()).since(now);
            // A clock set back would otherwise hold the work up until it caught up.
            if left > Span::default() && now >= last {
                return as_duration(left);
            }
        }
        self.failures = match work() {
            Ok(()) => 0,
            Err(_) => self.failures.saturating_add(1),
        };
        // From its end, so slow work doesn't follow itself without a break.
        self.last = Some(self.clock.now().into());
        as_duration(self.delay())
    }

    fn delay(&self) -> Span {
        let mut delay = self.every;
        for _ in 0..self.failures {
            if delay >= self.at_most {
                break;
            }
            delay = Span::seconds(delay.as_seconds() * 2);
        }
        if self.failures == 0 {
            delay
        } else {
            delay.min(self.at_most)
        }
    }
}

fn as_duration(span: Span) -> Duration {
    let epoch = Timestamp::from_unix(0);
    Duration::from_millis((epoch + span).unix_millis().try_into().unwrap_or(0))
}

#[cfg(test)]
mod tests;
