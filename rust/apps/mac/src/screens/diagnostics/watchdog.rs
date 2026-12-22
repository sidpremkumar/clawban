//! Notices when the main thread stops answering and writes down where it is stuck, so a freeze on someone else's Mac can be
//! found out from their log. A thread of its own asks the main thread for a sign of life every half second
//! while the window can be seen.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use clawban_domain::time::Clock;
use clawban_engine::services::{Care, Patient, Round as Went};

use super::logs::Entry;
use crate::repeat::next_order;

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

    /// Looking panicked, perhaps halfway: whether the thread was asked can't be told, so it is asked again.
    const fn forget(&mut self, now: Instant) {
        self.answered_at = now;
        self.is_asked = false;
        self.hung_since = None;
        self.reports = 0;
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

/// Watches until it is dropped. It is told whether the window can be seen.
pub struct Watchdog(Sender<bool>);

impl Watchdog {
    /// `build` says which build it is, and `log` is the file for its reports. `care` looks after it.
    pub fn start(
        watched: Arc<dyn Watched>,
        pace: Pace,
        clock: Arc<dyn Clock>,
        build: String,
        log: PathBuf,
        care: &Arc<Care>,
    ) -> std::io::Result<Self> {
        let (tell, told) = channel();
        let patient = care.of("watchdog", pace.every);
        let round = Round::new(watched, pace, Reporter { clock, build, log });
        // A thread of its own: it sleeps for as long as the app runs, which would keep one of the pool's.
        std::thread::Builder::new()
            .name("clawban-watchdog".to_owned())
            .spawn(move || watch(round, &told, patient))?;
        Ok(Self(tell))
    }

    /// Rests while the window can't be seen: nobody waits for it then.
    pub fn show(&self, is_visible: bool) {
        // The thread is only gone when the app is ending, or when it panicked too often.
        let _ = self.0.send(is_visible);
    }
}

fn watch(mut round: Round, told: &Receiver<bool>, mut patient: Patient) {
    let mut is_visible = true;
    let mut pause = round.every;
    loop {
        let work = match next_order(told, is_visible.then_some(pause)) {
            Ok(now) => {
                let is_back = now && !is_visible;
                is_visible = now;
                if !is_back {
                    continue;
                }
                Round::begin_again
            }
            Err(RecvTimeoutError::Timeout) => Round::go,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        pause = match patient.round(|| work(&mut round)) {
            Went::Done(()) => round.every,
            Went::Again(pause) => {
                round.forget();
                pause
            }
            Went::Over => return,
        };
    }
}

/// What the watchdog does each time it wakes.
struct Round {
    watched: Arc<dyn Watched>,
    every: Duration,
    reporter: Arc<Reporter>,
    watch: Arc<Mutex<Watch>>,
    last: Instant,
}

impl Round {
    fn new(watched: Arc<dyn Watched>, pace: Pace, reporter: Reporter) -> Self {
        let now = reporter.clock.instant();
        Self {
            watched,
            every: pace.every,
            reporter: Arc::new(reporter),
            watch: Arc::new(Mutex::new(Watch::new(pace, now))),
            last: now,
        }
    }

    fn forget(&self) {
        let now = self.reporter.clock.instant();
        let mut known = self.watch.lock().unwrap_or_else(PoisonError::into_inner);
        known.forget(now);
    }

    /// After a rest. That it heard nothing meanwhile is no hang.
    fn begin_again(&mut self) {
        self.last = self.reporter.clock.instant();
        let mut known = self.watch.lock().unwrap_or_else(PoisonError::into_inner);
        known.start_over(self.last);
        drop(known);
        self.go();
    }

    fn go(&mut self) {
        /// Later than this isn't the watched thread's doing.
        const LATE: Duration = Duration::from_secs(1);
        let now = self.reporter.clock.instant();
        let slept = now.saturating_duration_since(self.last);
        self.last = now;
        let mut known = self.watch.lock().unwrap_or_else(PoisonError::into_inner);
        if slept > self.every + LATE {
            known.start_over(now);
            return;
        }
        let must_ask = !std::mem::replace(&mut known.is_asked, true);
        let stuck = known.look(now);
        drop(known);
        if must_ask {
            let (watch, reporter) = (Arc::clone(&self.watch), Arc::clone(&self.reporter));
            self.watched.ask(Box::new(move || {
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
            self.reporter.write(says, self.watched.stack());
        }
    }
}

/// `HangWatchdogTests`, on a made-up thread and with time that passes when a test says so.
#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use clawban_domain::time::SystemClock;
    use clawban_engine::demo;
    use clawban_engine::ports::fakes::FakeClock;

    use super::*;
    use crate::screens::diagnostics::logs;
    use crate::testing::{care_in_a_folder, services_log};

    const EVERY: Duration = Duration::from_millis(500);

    type Job = Box<dyn FnOnce() + Send>;

    /// A thread that gets to what it is asked when a test lets it.
    #[derive(Default)]
    struct Busy(Mutex<Vec<Job>>);

    impl Busy {
        fn get_to_it(&self) {
            let jobs = std::mem::take(&mut *self.0.lock().unwrap());
            jobs.into_iter().for_each(|job| job());
        }
    }

    impl Watched for Busy {
        fn ask(&self, answer: Job) {
            self.0.lock().unwrap().push(answer);
        }

        fn stack(&self) -> Vec<String> {
            vec!["0  here +0x1".to_owned()]
        }
    }

    struct Lab {
        thread: Arc<Busy>,
        clock: Arc<FakeClock>,
        round: Round,
        log: PathBuf,
        _folder: tempfile::TempDir,
    }

    impl Lab {
        fn new() -> Self {
            let folder = tempfile::tempdir().unwrap();
            let log = folder.path().join("logs/hangs.log");
            let thread = Arc::new(Busy::default());
            let clock = Arc::new(FakeClock::at(demo::NOW));
            let reporter = Reporter {
                clock: clock.clone(),
                build: "lab 1 (1)".to_owned(),
                log: log.clone(),
            };
            Self {
                round: Round::new(thread.clone(), Pace::default(), reporter),
                thread,
                clock,
                log,
                _folder: folder,
            }
        }

        /// The next round, half a second later.
        fn go(&mut self) {
            self.clock.pass(Pace::default().every);
            self.round.go();
        }

        fn written(&self) -> Vec<Entry> {
            logs::hangs(&self.log).unwrap()
        }
    }

    #[test]
    fn a_blocked_thread_is_reported_with_its_stack_and_then_its_recovery() {
        let mut lab = Lab::new();
        for _ in 0..20 {
            lab.go();
            lab.thread.get_to_it();
        }
        assert_eq!(lab.written(), [], "a thread that answers isn't stuck");
        for _ in 0..5 {
            lab.go();
        }
        let blocked = lab.written();
        assert_eq!(blocked.len(), 1, "{blocked:?}");
        assert_eq!(blocked[0].says, "Main thread blocked for 2.0 s");
        assert_eq!(blocked[0].stack, ["0  here +0x1"]);
        lab.go();
        lab.thread.get_to_it();
        let all = lab.written();
        assert_eq!(all.len(), 2, "{all:?}");
        let ended = "Main thread answered again after a 3.0 s hang";
        assert!(all.iter().any(|entry| entry.says == ended), "{all:?}");
    }

    #[test]
    fn short_stalls_are_not_reported() {
        let mut lab = Lab::new();
        for _ in 0..3 {
            for _ in 0..4 {
                lab.go();
            }
            lab.thread.get_to_it();
        }
        assert_eq!(lab.written(), []);
    }

    /// What it is told is all there before it starts, so no pause between two rounds comes in.
    #[test]
    fn a_window_that_cannot_be_seen_is_not_watched_and_asked_once_when_it_can() {
        let asked = |told: &[bool]| {
            let lab = Lab::new();
            let (tell, hears) = channel();
            told.iter().for_each(|now| tell.send(*now).unwrap());
            drop(tell);
            watch(
                lab.round,
                &hears,
                care_in_a_folder().1.of("watchdog", EVERY),
            );
            lab.thread.0.lock().unwrap().len()
        };
        assert_eq!(asked(&[false, false]), 0);
        assert_eq!(asked(&[false, true, true]), 1);
    }

    /// Panics the first times it is asked, and counts how often it is.
    struct Fragile {
        panics: usize,
        asked: AtomicUsize,
    }

    impl Watched for Fragile {
        fn ask(&self, _: Job) {
            let before = self.asked.fetch_add(1, Ordering::SeqCst);
            assert!(before >= self.panics, "can't ask");
        }

        fn stack(&self) -> Vec<String> {
            Vec::new()
        }
    }

    /// The window comes back five times, all of it told before the watchdog starts, so no pause comes in.
    #[test]
    fn a_round_that_panics_is_written_down_and_the_next_one_asks_again() {
        let times_asked = |panics| {
            let mut lab = Lab::new();
            let fragile = Arc::new(Fragile {
                panics,
                asked: AtomicUsize::new(0),
            });
            lab.round.watched = fragile.clone();
            let (tell, hears) = channel();
            for _ in 0..5 {
                tell.send(false).unwrap();
                tell.send(true).unwrap();
            }
            drop(tell);
            let (folder, care) = care_in_a_folder();
            watch(lab.round, &hears, care.of("watchdog", EVERY));
            let asked = fragile.asked.load(Ordering::SeqCst);
            (asked, services_log(&folder), care.troubles())
        };
        // Once more after the panic, and then no more, as it hasn't answered.
        let (asked, log, troubles) = times_asked(1);
        assert_eq!(asked, 2);
        assert_eq!(log.len(), 1, "{log:?}");
        assert!(log[0].ends_with("watchdog panicked and starts again: can't ask"));
        assert!(troubles.is_empty());

        let (asked, log, troubles) = times_asked(usize::MAX);
        assert_eq!((asked, log.len()), (3, 3), "like any service");
        assert!(
            troubles.len() == 1 && troubles[0].contains("\"watchdog\" service"),
            "{troubles:?}"
        );
    }

    #[test]
    fn an_hour_out_of_sight_is_no_hang() {
        let mut lab = Lab::new();
        lab.go();
        lab.thread.get_to_it();
        lab.clock.pass(Duration::from_secs(60 * 60));
        lab.round.begin_again();
        assert_eq!(lab.thread.0.lock().unwrap().len(), 1, "asked at once");
        lab.thread.get_to_it();
        lab.go();
        assert_eq!(lab.written(), []);
        for _ in 0..5 {
            lab.go();
        }
        assert_eq!(lab.written().len(), 1, "and it watches again");
    }

    #[test]
    fn it_watches_on_a_thread_of_its_own_until_it_is_dropped() {
        struct Rings(Mutex<std::sync::mpsc::Sender<Option<String>>>);
        impl Watched for Rings {
            fn ask(&self, _: Job) {
                let name = std::thread::current().name().map(str::to_owned);
                self.0.lock().unwrap().send(name).unwrap();
            }

            fn stack(&self) -> Vec<String> {
                Vec::new()
            }
        }
        let (ring, rang) = std::sync::mpsc::channel();
        let folder = tempfile::tempdir().unwrap();
        let pace = Pace {
            every: Duration::from_millis(1),
            threshold: Duration::MAX,
            again_at: Vec::new(),
        };
        let watched = Arc::new(Rings(Mutex::new(ring)));
        let (clock, log) = (Arc::new(SystemClock), folder.path().join("hangs.log"));
        let dog = Watchdog::start(
            watched,
            pace,
            clock,
            "lab".to_owned(),
            log,
            &care_in_a_folder().1,
        )
        .unwrap();
        let name = rang.recv().unwrap();
        assert_eq!(name.as_deref(), Some("clawban-watchdog"));
        drop(dog);
        assert!(rang.recv().is_err(), "the thread ended");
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
