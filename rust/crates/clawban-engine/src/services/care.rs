//! What happens to a service that panics: it is written down and starts again, and the others don't notice. One that
//! panics again and again is left alone, and the app says so. A worker that answers requests is never left alone: the
//! next request may be fine.

use std::any::Any;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use clawban_domain::time::Clock;
use clawban_integrations::rex::redact::Redactor;
use clawban_store::paths::DataRoot;

use super::pace;
use crate::automation::log::Log;

/// After this many panics in a row a service stays stopped.
const MOST_IN_A_ROW: u32 = 3;
/// What the pause after a panic grows from, for a service that repeats more often than this.
const SHORTEST_PAUSE: Duration = pace(1000);
const LONGEST_PAUSE: Duration = pace(60_000);

/// What the user hears when something they asked for panicked.
pub const PANICKED: &str =
    "Something in Clawban itself went wrong. What it was is in logs/services.log.";

/// Looks after all services, and the workers of the app around the engine: [`Engine::care`](crate::engine::Engine::care).
pub struct Care {
    /// `services.log`.
    log: Log,
    redactor: Arc<Redactor>,
    stopped: Mutex<Vec<&'static str>>,
}

impl Care {
    /// One that writes in `root`'s logs. An engine has its own, so this is for what runs without one.
    pub fn new(root: &DataRoot, clock: Arc<dyn Clock>, redactor: Arc<Redactor>) -> Self {
        Self {
            log: Log::at(root, clock, "services.log"),
            redactor,
            stopped: Mutex::default(),
        }
    }

    /// Looks after the service `name`, which starts now and does something `every` so often.
    pub fn of(self: &Arc<Self>, name: &'static str, every: Duration) -> Patient {
        self.stopped().retain(|stopped| *stopped != name);
        Patient {
            care: self.clone(),
            name,
            every,
            in_a_row: 0,
        }
    }

    /// Does one piece of work for somebody who has to note how it ended: a flag to clear, a time to set, an answer to
    /// give. `None` when it panicked, which is written down. `name` is no service's.
    pub fn once<T>(self: &Arc<Self>, name: &'static str, work: impl FnOnce() -> T) -> Option<T> {
        self.of(name, Duration::ZERO).serve(work).ok()
    }

    fn stopped(&self) -> MutexGuard<'_, Vec<&'static str>> {
        self.stopped.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Writes down that `name` panicked, and what it does `next`.
    pub(crate) fn note(&self, name: &str, next: &str, panic: &(dyn Any + Send)) {
        let why = self.redactor.redact(words(panic));
        self.log.note(&format!("{name} panicked and {next}: {why}"));
    }

    /// The services that stay stopped, for the app to show.
    pub fn troubles(&self) -> Vec<String> {
        let stopped = self.stopped();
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
pub struct Patient {
    care: Arc<Care>,
    name: &'static str,
    every: Duration,
    in_a_row: u32,
}

/// How a round went.
pub enum Round<T> {
    Done(T),
    /// It panicked, and goes on after this pause.
    Again(Duration),
    /// It panicked once too often.
    Over,
}

impl Patient {
    fn attempt<T>(&mut self, work: impl FnOnce() -> T) -> std::thread::Result<T> {
        // What services share is behind locks that don't mind a panic, and changes to the boards are made on a copy.
        let done = catch_unwind(AssertUnwindSafe(work));
        self.in_a_row = match done {
            Ok(_) => 0,
            Err(_) => self.in_a_row.saturating_add(1),
        };
        done
    }

    /// Longer after each panic in a row.
    fn pause(&self) -> Duration {
        let longer = 2u32.saturating_pow(self.in_a_row);
        let pause = self.every.max(SHORTEST_PAUSE).saturating_mul(longer);
        pause.min(LONGEST_PAUSE)
    }

    /// Answers one request, for a worker that goes on whatever happens. One that panics is written down, and what it was
    /// about may be tried again after this pause.
    pub fn serve<T>(&mut self, work: impl FnOnce() -> T) -> Result<T, Duration> {
        self.attempt(work).map_err(|panic| {
            self.care.note(self.name, "goes on", &*panic);
            self.pause()
        })
    }

    /// Does the work once.
    pub fn round<T>(&mut self, work: impl FnOnce() -> T) -> Round<T> {
        let panic = match self.attempt(work) {
            Ok(done) => return Round::Done(done),
            Err(panic) => panic,
        };
        let is_over = self.in_a_row >= MOST_IN_A_ROW;
        let next = if is_over {
            "has stopped"
        } else {
            "starts again"
        };
        self.care.note(self.name, next, &*panic);
        if is_over {
            self.care.stopped().push(self.name);
            return Round::Over;
        }
        Round::Again(self.pause())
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
        rig.engine.care()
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
    fn a_service_that_starts_again_is_no_trouble_any_more() {
        let rig = Rig::new();
        let care = care(&rig);
        rounds(&care, usize::MAX, |_| panic!("again"));
        assert_eq!(care.troubles().len(), 1);
        rounds(&care, 1, |_| {});
        assert!(care.troubles().is_empty());
    }

    #[test]
    fn a_worker_that_answers_requests_never_stops_and_pauses_longer_each_time() {
        let rig = Rig::new();
        let care = care(&rig);
        let mut worker = care.of("worker", EVERY);
        let pauses: Vec<_> = (0..40)
            .map(|_| worker.serve(|| -> u8 { panic!("a bad request") }))
            .collect();
        let first = [200, 400, 600].map(|millis| Err(Duration::from_millis(millis)));
        assert_eq!(pauses[..3], first);
        assert_eq!(pauses[39], Err(LONGEST_PAUSE));
        assert_eq!(worker.serve(|| 7), Ok(7));
        assert_eq!(worker.serve(|| -> u8 { panic!("another") }), first[0]);
        assert!(log(&rig)[0].ends_with("worker panicked and goes on: a bad request"));
        assert!(care.troubles().is_empty());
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
        let clock = rig.fakes.clock.clone();
        let care = Arc::new(Care::new(&rig.root(), clock, redactor));
        let mut slow = care.of("slow", LONGEST_PAUSE);
        let round = slow.round(|| panic!("no entry with sample-secret-value"));
        assert!(matches!(round, Round::<()>::Again(LONGEST_PAUSE)));
        assert!(!log(&rig)[0].contains("sample-secret-value"));
    }
}
