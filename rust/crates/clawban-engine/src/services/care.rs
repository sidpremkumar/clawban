//! What happens to a service that panics: it is written down and starts again, and the others don't notice. One that
//! panics again and again is left alone, and the app says so.

use std::any::Any;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use clawban_integrations::rex::redact::Redactor;

use super::pace;
use crate::automation::log::Log;
use crate::engine::Engine;

/// After this many panics in a row a service stays stopped.
const MOST_IN_A_ROW: u32 = 3;
/// What the pause after a panic grows from, for a service that repeats more often than this.
const SHORTEST_PAUSE: Duration = pace(1000);
const LONGEST_PAUSE: Duration = pace(60_000);

/// Looks after all services.
pub(super) struct Care {
    /// `services.log`.
    log: Log,
    redactor: Arc<Redactor>,
    stopped: Mutex<Vec<&'static str>>,
}

impl Care {
    pub(super) fn new(engine: &Engine, redactor: Arc<Redactor>) -> Self {
        Self {
            log: Log::new(engine, "services.log"),
            redactor,
            stopped: Mutex::default(),
        }
    }

    /// Looks after the service `name`, which does something `every` so often.
    pub(super) fn of(self: &Arc<Self>, name: &'static str, every: Duration) -> Patient {
        Patient {
            care: self.clone(),
            name,
            every,
            in_a_row: 0,
        }
    }

    /// The services that stay stopped, for the app to show.
    pub(super) fn troubles(&self) -> Vec<String> {
        let stopped = self.stopped.lock().unwrap_or_else(PoisonError::into_inner);
        let say = |name| {
            format!(
                "Clawban's \"{name}\" service failed {MOST_IN_A_ROW} times in a row and has stopped. Quit Clawban and \
                 open it again to start it. What went wrong is in logs/services.log."
            )
        };
        stopped.iter().map(say).collect()
    }
}

/// One service, and how often it has panicked since it last did its work.
pub(super) struct Patient {
    care: Arc<Care>,
    name: &'static str,
    every: Duration,
    in_a_row: u32,
}

/// How a round went.
pub(super) enum Round<T> {
    Done(T),
    /// It panicked, and goes on after this pause.
    Again(Duration),
    /// It panicked once too often.
    Over,
}

impl Patient {
    /// Does the work once.
    pub(super) fn round<T>(&mut self, work: impl FnOnce() -> T) -> Round<T> {
        // What services share is behind locks that don't mind a panic, and changes to the boards are made on a copy.
        let panic = match catch_unwind(AssertUnwindSafe(work)) {
            Ok(done) => {
                self.in_a_row = 0;
                return Round::Done(done);
            }
            Err(panic) => panic,
        };
        self.in_a_row += 1;
        let is_over = self.in_a_row >= MOST_IN_A_ROW;
        let next = if is_over {
            "has stopped"
        } else {
            "starts again"
        };
        let (name, why) = (self.name, self.care.redactor.redact(words(&*panic)));
        self.care
            .log
            .note(&format!("{name} panicked and {next}: {why}"));
        if is_over {
            let stopped = &self.care.stopped;
            let mut stopped = stopped.lock().unwrap_or_else(PoisonError::into_inner);
            stopped.push(name);
            return Round::Over;
        }
        let pause = self.every.max(SHORTEST_PAUSE) * 2u32.pow(self.in_a_row);
        Round::Again(pause.min(LONGEST_PAUSE))
    }

    /// Does the work at once and then again and again. `wait` waits that long and says whether to go on.
    pub(super) fn repeat(mut self, mut wait: impl FnMut(Duration) -> bool, mut work: impl FnMut()) {
        loop {
            let pause = match self.round(&mut work) {
                Round::Done(()) => self.every,
                Round::Again(pause) => pause,
                Round::Over => return,
            };
            if !wait(pause) {
                return;
            }
        }
    }
}

fn words(panic: &(dyn Any + Send)) -> &str {
    let owned = panic.downcast_ref::<String>().map(String::as_str);
    let words = owned.or_else(|| panic.downcast_ref::<&str>().copied());
    words.unwrap_or("it didn't say why")
}

#[cfg(test)]
mod tests {
    use clawban_domain::time::Clock;

    use super::*;
    use crate::ports::fakes::FakeClock;
    use crate::testing::{Rig, T0};

    const EVERY: Duration = Duration::from_millis(100);

    fn care(rig: &Rig) -> Arc<Care> {
        Arc::new(Care::new(&rig.engine, Arc::default()))
    }

    fn log(rig: &Rig) -> Vec<String> {
        let file = rig.root().path().join("logs/services.log");
        let text = std::fs::read_to_string(file).unwrap_or_default();
        text.lines().map(str::to_owned).collect()
    }

    /// Repeats `work`, which is given the number of its round, until it stops by itself or after `most` rounds. When each
    /// round was, on a clock that only the waiting moves.
    fn rounds(care: &Arc<Care>, most: usize, work: impl Fn(usize)) -> Vec<Duration> {
        let clock = FakeClock::at(T0);
        let start = clock.instant();
        let mut at = vec![];
        let left = std::cell::Cell::new(most);
        let wait = |pause| {
            clock.pass(pause);
            left.set(left.get() - 1);
            left.get() > 0
        };
        care.of("sample", EVERY).repeat(wait, || {
            at.push(clock.instant().duration_since(start));
            work(at.len());
        });
        at
    }

    #[test]
    fn a_service_that_panics_once_runs_again() {
        let rig = Rig::new();
        let care = care(&rig);
        let at = rounds(&care, 4, |round| assert!(round != 2, "a bad day"));
        assert_eq!(at, [0, 100, 300, 400].map(Duration::from_millis));
        let log = log(&rig);
        assert!(
            log.len() == 1 && log[0].ends_with("sample panicked and starts again: a bad day"),
            "{log:?}"
        );
        assert!(care.troubles().is_empty());
    }

    #[test]
    fn one_that_always_panics_stops_after_three_and_is_reported() {
        let rig = Rig::new();
        let care = care(&rig);
        let at = rounds(&care, usize::MAX, |round| panic!("round {round}"));
        assert_eq!(
            at,
            [0, 200, 600].map(Duration::from_millis),
            "longer pauses"
        );
        let log = log(&rig);
        assert_eq!(log.len(), 3, "{log:?}");
        assert!(log[2].ends_with("sample panicked and has stopped: round 3"));
        let troubles = care.troubles();
        assert!(
            troubles.len() == 1 && troubles[0].contains("\"sample\" service failed 3 times"),
            "{troubles:?}"
        );
    }

    #[test]
    fn only_panics_in_a_row_count() {
        let rig = Rig::new();
        let care = care(&rig);
        let at = rounds(&care, 9, |round| assert!(round % 3 == 0));
        assert_eq!(at.len(), 9);
        assert!(care.troubles().is_empty());
    }

    #[test]
    fn a_pause_has_an_end_and_a_log_no_secrets() {
        let rig = Rig::new();
        let redactor = Arc::<Redactor>::default();
        redactor.register("sample-secret-value");
        let care = Arc::new(Care::new(&rig.engine, redactor));
        let mut slow = care.of("slow", LONGEST_PAUSE);
        let round = slow.round(|| panic!("no entry with sample-secret-value"));
        assert!(matches!(round, Round::<()>::Again(LONGEST_PAUSE)));
        assert!(!log(&rig)[0].contains("sample-secret-value"));
    }
}
