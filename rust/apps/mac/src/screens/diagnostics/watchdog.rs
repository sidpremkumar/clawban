//! Notices when the main thread stops answering and writes down where it is stuck, so a freeze on someone else's Mac can be
//! found out from their log. A thread of its own asks the main thread for a sign of life every half second.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use clawban_domain::time::Clock;

use super::logs::Entry;

/// How often it asks, and what silence counts as a hang.
#[derive(Clone, Debug)]
pub struct Pace {
    pub every: Duration,
    pub threshold: Duration,
    /// The stack is written again when a hang gets this long: one that changed is a loop, the same one is a wait.
    pub again_at: Vec<Duration>,
}

impl Default for Pace {
    fn default() -> Self {
        Self {
            every: Duration::from_millis(500),
            threshold: Duration::from_secs(2),
            again_at: [10, 30].map(Duration::from_secs).into(),
        }
    }
}

/// The thread that is watched.
pub trait Watched: Send + Sync {
    /// Has it run `answer` as soon as it gets to it.
    fn ask(&self, answer: Box<dyn FnOnce() + Send>);
    /// Where it is right now, innermost first. Empty when that can't be told.
    fn stack(&self) -> Vec<String>;
}

/// What is known of the watched thread.
#[derive(Debug)]
struct Watch {
    pace: Pace,
    answered_at: Instant,
    is_asked: bool,
    /// The last sign of life before a hang that was reported.
    hung_since: Option<Instant>,
    reports: usize,
}

impl Watch {
    const fn new(pace: Pace, now: Instant) -> Self {
        Self {
            pace,
            answered_at: now,
            is_asked: false,
            hung_since: None,
            reports: 0,
        }
    }

    /// The watchdog itself woke much too late: the Mac slept, or a debugger held the app. The silence says nothing then.
    const fn start_over(&mut self, now: Instant) {
        if self.hung_since.is_none() {
            self.answered_at = now;
        }
    }

    /// How long the thread has been stuck, when that is due to be reported.
    fn look(&mut self, now: Instant) -> Option<Duration> {
        let silent = now.saturating_duration_since(self.answered_at);
        let stuck = silent.saturating_sub(self.pace.every);
        let next = match self.reports.checked_sub(1) {
            None => self.pace.threshold,
            Some(again) => *self.pace.again_at.get(again)?,
        };
        if stuck < next {
            return None;
        }
        self.hung_since.get_or_insert(self.answered_at);
        self.reports += 1;
        Some(stuck)
    }

    /// Says how long the hang was that this ends, if there was one.
    fn answered(&mut self, now: Instant) -> Option<Duration> {
        self.answered_at = now;
        self.is_asked = false;
        self.reports = 0;
        let since = self.hung_since.take()?;
        Some(now.saturating_duration_since(since))
    }
}

/// Where the reports go and what is in each.
struct Reporter {
    clock: Arc<dyn Clock>,
    build: String,
    log: PathBuf,
}

impl Reporter {
    fn write(&self, says: String, stack: Vec<String>) {
        let entry = Entry {
            at: self.clock.now().into(),
            build: self.build.clone(),
            says,
            stack,
        };
        if let Err(why) = entry.add_to(&self.log) {
            eprintln!("can't write the log of hangs: {why}");
        }
    }
}

/// Watches until it is dropped.
pub struct Watchdog {
    is_over: Arc<AtomicBool>,
}

impl Drop for Watchdog {
    fn drop(&mut self) {
        self.is_over.store(true, Ordering::Relaxed);
    }
}

impl Watchdog {
    /// `build` says which build it is, and `log` is the file for its reports.
    pub fn start(
        watched: Arc<dyn Watched>,
        pace: Pace,
        clock: Arc<dyn Clock>,
        build: String,
        log: PathBuf,
    ) -> std::io::Result<Self> {
        let is_over = Arc::new(AtomicBool::new(false));
        let stop = Arc::clone(&is_over);
        let reporter = Arc::new(Reporter { clock, build, log });
        // A thread of its own: it sleeps for as long as the app runs, which would keep one of the pool's.
        std::thread::Builder::new()
            .name("clawban-watchdog".to_owned())
            .spawn(move || watch(&*watched, pace, &reporter, &stop))?;
        Ok(Self { is_over })
    }
}

fn watch(watched: &dyn Watched, pace: Pace, reporter: &Arc<Reporter>, is_over: &AtomicBool) {
    /// Later than this isn't the watched thread's doing.
    const LATE: Duration = Duration::from_secs(1);
    let every = pace.every;
    let mut last = reporter.clock.instant();
    let watch = Arc::new(Mutex::new(Watch::new(pace, last)));
    while !is_over.load(Ordering::Relaxed) {
        std::thread::sleep(every);
        let now = reporter.clock.instant();
        let slept = now.saturating_duration_since(last);
        last = now;
        let mut known = watch.lock().unwrap_or_else(PoisonError::into_inner);
        if slept > every + LATE {
            known.start_over(now);
            continue;
        }
        let must_ask = !std::mem::replace(&mut known.is_asked, true);
        let stuck = known.look(now);
        drop(known);
        if must_ask {
            let (watch, reporter) = (Arc::clone(&watch), Arc::clone(reporter));
            watched.ask(Box::new(move || {
                let now = reporter.clock.instant();
                let ended = watch
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .answered(now);
                if let Some(hang) = ended {
                    let secs = hang.as_secs_f64();
                    let says = format!("Main thread answered again after a {secs:.1} s hang");
                    reporter.write(says, Vec::new());
                }
            }));
        }
        if let Some(stuck) = stuck {
            let says = format!("Main thread blocked for {:.1} s", stuck.as_secs_f64());
            reporter.write(says, watched.stack());
        }
    }
}

/// `HangWatchdogTests`, on a thread that stands in for the main one.
#[cfg(test)]
mod tests {
    use std::sync::mpsc::{Sender, channel};

    use clawban_domain::time::SystemClock;

    use super::*;
    use crate::screens::diagnostics::logs;

    type Job = Box<dyn FnOnce() + Send>;

    /// A thread that does one job after the other.
    struct Worker(Mutex<Sender<Job>>);

    impl Worker {
        fn new() -> Arc<Self> {
            let (jobs, work) = channel::<Job>();
            std::thread::spawn(move || work.into_iter().for_each(|job| job()));
            Arc::new(Self(Mutex::new(jobs)))
        }
    }

    impl Watched for Worker {
        fn ask(&self, answer: Job) {
            // Nobody answers once the test is over.
            let _ = self.0.lock().unwrap().send(answer);
        }

        fn stack(&self) -> Vec<String> {
            vec!["0  here +0x1".to_owned()]
        }
    }

    const fn ms(millis: u64) -> Duration {
        Duration::from_millis(millis)
    }

    fn watched(threshold: Duration) -> (Arc<Worker>, Watchdog, PathBuf, tempfile::TempDir) {
        let folder = tempfile::tempdir().unwrap();
        let log = folder.path().join("logs/hangs.log");
        let worker = Worker::new();
        let pace = Pace {
            every: ms(50),
            threshold,
            again_at: Vec::new(),
        };
        let (clock, build) = (Arc::new(SystemClock), "lab 1 (1)".to_owned());
        let dog = Watchdog::start(worker.clone(), pace, clock, build, log.clone()).unwrap();
        (worker, dog, log, folder)
    }

    #[test]
    fn a_blocked_thread_is_reported_with_its_stack_and_then_its_recovery() {
        let (worker, _dog, log, _folder) = watched(ms(300));
        std::thread::sleep(ms(300));
        assert_eq!(logs::hangs(&log).unwrap(), [], "an idle thread isn't stuck");
        worker.ask(Box::new(|| std::thread::sleep(ms(900))));
        // On a busy machine the end of it can take a while to be written.
        let written = || logs::hangs(&log).unwrap();
        let looks = std::iter::repeat_with(|| {
            std::thread::sleep(ms(100));
            written()
        });
        let found = looks.take(100).find(|f| f.len() > 1);
        let found = found.unwrap_or_else(written);
        let [over, blocked] = found.as_slice() else {
            panic!("not one hang and its end: {found:?}");
        };
        assert!(blocked.says.starts_with("Main thread blocked for 0."));
        assert_eq!(blocked.stack, ["0  here +0x1"]);
        let ended = "Main thread answered again after a ";
        assert!(over.says.starts_with(ended), "{}", over.says);
    }

    #[test]
    fn short_stalls_are_not_reported() {
        let (worker, _dog, log, _folder) = watched(ms(800));
        for _ in 0..3 {
            worker.ask(Box::new(|| std::thread::sleep(ms(200))));
            std::thread::sleep(ms(300));
        }
        assert_eq!(logs::hangs(&log).unwrap(), []);
    }

    #[test]
    fn a_long_hang_is_looked_at_again_and_a_mac_that_slept_is_no_hang() {
        let start = SystemClock.instant();
        let at = |secs| start + Duration::from_secs(secs);
        let mut watch = Watch::new(Pace::default(), start);
        let due: Vec<_> = (1..60)
            .filter(|&secs| watch.look(at(secs)).is_some())
            .collect();
        assert_eq!(due, [3, 11, 31]);
        assert_eq!(watch.answered(at(60)), Some(Duration::from_secs(60)));
        assert_eq!(watch.answered(at(61)), None);
        watch.start_over(at(500));
        assert_eq!(watch.look(at(501)), None);
    }
}
