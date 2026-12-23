//! Work that is done again and again while the app runs.

use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::Duration;

use clawban_engine::services::{Care, Patient};

type Work = Arc<dyn Fn() + Send + Sync>;
/// Does something after a while, and holds no thread until then.
type Later = fn(Duration, Box<dyn FnOnce() + Send>) -> std::io::Result<()>;

/// Does `work` off the UI thread `pause` from now, and again that long after each time. Between two times it holds no
/// thread: Rune keeps only a few for the whole app. A time that panics is written down, and the next one comes as always.
pub fn repeat(
    care: &Arc<Care>,
    name: &'static str,
    pause: Duration,
    work: impl Fn() + Send + Sync + 'static,
) -> std::io::Result<()> {
    let later: Later = |pause, work| rune::task::spawn_after("clawban-repeat", pause, work);
    plan(later, pause, care.of(name, pause), Arc::new(work))
}

/// The next order for a thread that also does something every `pause`. Without a pause it sleeps until there is an order.
pub fn next_order<T>(orders: &Receiver<T>, pause: Option<Duration>) -> Result<T, RecvTimeoutError> {
    match pause {
        Some(pause) => orders.recv_timeout(pause),
        None => Ok(orders.recv()?),
    }
}

fn plan(later: Later, pause: Duration, mut patient: Patient, work: Work) -> std::io::Result<()> {
    let next = move || {
        // The usual pause is long enough after a panic too.
        let _ = patient.serve(|| work());
        if let Err(why) = plan(later, pause, patient, work) {
            eprintln!("something that repeats has stopped: {why}");
        }
    };
    later(pause, Box::new(next))
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::sync::atomic::{AtomicU32, Ordering};

    use super::*;
    use crate::testing::{care_in_a_folder, on_a_pool, services_log};

    type Planned = (Duration, Box<dyn FnOnce() + Send>);

    thread_local! {
        static PLANNED: RefCell<Vec<Planned>> = const { RefCell::new(Vec::new()) };
    }

    const PAUSE: Duration = Duration::from_secs(60 * 60);

    /// Repeats `work`, which is given the number of its time, five times over. After each, whether the next was planned at
    /// the usual pause and nothing else was. A panic goes no further than it does in Rune's pool.
    fn five_times(care: &Arc<Care>, work: impl Fn(u32) + Send + Sync + 'static) -> Vec<bool> {
        let done = Arc::new(AtomicU32::new(0));
        let count = Arc::clone(&done);
        let work: Work = Arc::new(move || work(count.fetch_add(1, Ordering::Relaxed)));
        let later: Later = |pause, work| {
            PLANNED.with_borrow_mut(|planned| planned.push((pause, work)));
            Ok(())
        };
        plan(later, PAUSE, care.of("sample", PAUSE), work).unwrap();
        let mut seen = vec![];
        for times in 0..5 {
            assert_eq!(done.load(Ordering::Relaxed), times, "not before its time");
            let Some((_, next)) = PLANNED.take().pop() else {
                break;
            };
            on_a_pool(next);
            seen.push(PLANNED.with_borrow(|planned| {
                let pauses: Vec<_> = planned.iter().map(|(pause, _)| *pause).collect();
                pauses == [PAUSE]
            }));
        }
        assert!(PLANNED.take().len() <= 1);
        seen
    }

    #[test]
    fn it_plans_the_next_time_and_waits_for_none() {
        let (folder, care) = care_in_a_folder();
        assert_eq!(five_times(&care, |_| {}), [true; 5]);
        assert!(services_log(&folder).is_empty());
    }

    #[test]
    fn a_time_that_panics_doesnt_end_it() {
        let (folder, care) = care_in_a_folder();
        let work = |time| assert_ne!(time, 1, "a bug");
        assert_eq!(five_times(&care, work), [true; 5]);
        let log = services_log(&folder);
        assert_eq!(log.len(), 1);
        assert!(log[0].contains("sample panicked and goes on"), "{log:?}");
    }

    #[test]
    fn one_that_always_panics_keeps_its_pace() {
        let (folder, care) = care_in_a_folder();
        let seen = five_times(&care, |time| panic!("a bug, time {time}"));
        assert_eq!(seen, [true; 5], "neither sooner nor later");
        assert_eq!(services_log(&folder).len(), 5);
        assert!(care.troubles().is_empty(), "it never stops");
    }
}
