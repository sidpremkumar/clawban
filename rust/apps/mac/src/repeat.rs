//! Work that is done again and again while the app runs.

use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::Duration;

type Work = Arc<dyn Fn() + Send + Sync>;
/// Does something after a while, and holds no thread until then.
type Later = fn(Duration, Box<dyn FnOnce() + Send>) -> std::io::Result<()>;

/// Does `work` off the UI thread `pause` from now, and again that long after each time. Between two times it holds no
/// thread: Rune keeps only a few for the whole app.
pub fn repeat(pause: Duration, work: impl Fn() + Send + Sync + 'static) -> std::io::Result<()> {
    let later: Later = |pause, work| rune::task::spawn_after("clawban-repeat", pause, work);
    plan(later, pause, Arc::new(work))
}

/// The next order for a thread that also does something every `pause`. Without a pause it sleeps until there is an order.
pub fn next_order<T>(orders: &Receiver<T>, pause: Option<Duration>) -> Result<T, RecvTimeoutError> {
    match pause {
        Some(pause) => orders.recv_timeout(pause),
        None => Ok(orders.recv()?),
    }
}

fn plan(later: Later, pause: Duration, work: Work) -> std::io::Result<()> {
    let next = move || {
        work();
        if let Err(why) = plan(later, pause, work) {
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

    type Planned = (Duration, Box<dyn FnOnce() + Send>);

    thread_local! {
        static PLANNED: RefCell<Vec<Planned>> = const { RefCell::new(Vec::new()) };
    }

    #[test]
    fn it_plans_the_next_time_and_waits_for_none() {
        const PAUSE: Duration = Duration::from_secs(60 * 60);
        let done = Arc::new(AtomicU32::new(0));
        let count = Arc::clone(&done);
        let work: Work = Arc::new(move || {
            count.fetch_add(1, Ordering::Relaxed);
        });
        let later: Later = |pause, work| {
            PLANNED.with_borrow_mut(|planned| planned.push((pause, work)));
            Ok(())
        };
        plan(later, PAUSE, work).unwrap();
        for times in 0..3 {
            assert_eq!(done.load(Ordering::Relaxed), times, "not before its time");
            let mut planned = PLANNED.take();
            assert_eq!(planned.len(), 1, "one time ahead, never more");
            let (pause, next) = planned.remove(0);
            assert_eq!(pause, PAUSE);
            next();
        }
    }
}
