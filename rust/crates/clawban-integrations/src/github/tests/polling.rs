//! The repeating of work on a background thread.

use std::sync::mpsc;
use std::thread;

use super::*;
use crate::github::poller::{CancelToken, Poller};

const EVERY: Span = Span::seconds(15);

fn poller() -> (Poller, Arc<TestClock>) {
    let clock = Arc::new(TestClock(Mutex::new(Timestamp::from_unix(1_000_000))));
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
    clock.advance(Span::seconds(10));
    assert_eq!(tick(&mut poller), (1, 5), "too early");
    clock.advance(Span::seconds(5));
    assert_eq!(tick(&mut poller), (2, 15));
    clock.advance(Span::seconds(-3600));
    assert_eq!(tick(&mut poller), (3, 15), "the clock was set back");
}

#[test]
fn failures_in_a_row_wait_longer_until_one_works() {
    let (mut poller, clock) = poller();
    let mut waits = Vec::new();
    for result in [Err(()), Err(()), Err(()), Err(()), Ok(()), Err(())] {
        let wait = poller.tick(|| result);
        waits.push(wait.as_secs());
        clock.advance(Span::seconds(i64::try_from(wait.as_secs()).unwrap()));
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
