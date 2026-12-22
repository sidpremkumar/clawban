//! The repeating of work on a background thread.

use std::sync::mpsc;
use std::thread;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use clawban_domain::time::SystemClock;

use super::*;

/// A clock that moves only when told to.
struct TestClock(Mutex<SystemTime>);

impl TestClock {
    fn advance(&self, seconds: u64) {
        *self.0.lock().unwrap() += Duration::from_secs(seconds);
    }

    fn set_back(&self, seconds: u64) {
        *self.0.lock().unwrap() -= Duration::from_secs(seconds);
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

const EVERY: Span = Span::seconds(15);

fn poller() -> (Poller, Arc<TestClock>) {
    let clock = Arc::new(TestClock(Mutex::new(
        UNIX_EPOCH + Duration::from_secs(1_000_000),
    )));
    let poller = Poller::new(clock.clone(), EVERY, Span::seconds(100));
    (poller, clock)
}

#[test]
fn works_at_once_then_at_its_interval() {
    let (mut poller, clock) = poller();
    let mut worked = 0;
    let mut tick = |poller: &mut Poller| {
        let wait = poller.tick(|| {
            worked += 1;
            Ok::<_, ()>(())
        });
        (worked, wait.as_secs())
    };
    assert_eq!(tick(&mut poller), (1, 15));
    clock.advance(10);
    assert_eq!(tick(&mut poller), (1, 5), "too early");
    clock.advance(5);
    assert_eq!(tick(&mut poller), (2, 15));
    clock.set_back(3600);
    assert_eq!(tick(&mut poller), (3, 15), "the clock was set back");
}

#[test]
fn failures_in_a_row_wait_longer_until_one_works() {
    let (mut poller, clock) = poller();
    let mut waits = Vec::new();
    for result in [Err(()), Err(()), Err(()), Err(()), Ok(()), Err(())] {
        let wait = poller.tick(|| result);
        waits.push(wait.as_secs());
        clock.advance(wait.as_secs());
    }
    assert_eq!(waits, [30, 60, 100, 100, 15, 30]);
}

#[test]
fn cancelling_wakes_it() {
    let (poller, _clock) = poller();
    let cancel = CancelToken::default();
    let (worked, has_worked) = mpsc::channel();
    let token = cancel.clone();
    let thread = thread::spawn(move || {
        poller.run(&token, || worked.send(()));
    });
    has_worked.recv().unwrap();
    cancel.cancel();
    thread.join().unwrap();
    assert!(cancel.is_cancelled());
    assert!(has_worked.recv().is_err(), "it worked once");
}
