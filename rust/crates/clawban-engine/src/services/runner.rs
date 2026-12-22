//! The threads that keep the services going.

use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

use clawban_integrations::poller::CancelToken;

use super::desk::Desk;
use crate::ports::Outside;

/// Between two rounds. The monitor decides which agents are due.
const ROUND: Duration = pace(5000);
/// Between two looks for pull requests to read, each of which has its own pace.
const PULLS: Duration = pace(5000);
/// Between two looks for mail that is due.
const MAIL: Duration = pace(1000);

/// Between two looks for errands: a mission's messages, and mates and agents to start.
const ERRANDS: Duration = pace(250);

/// Between two looks at how full the coordinators' sessions are.
const CONTEXT: Duration = pace(15_000);

/// Between two looks at the files with T3 Code's theme.
const THEME: Duration = pace(2000);

/// Tests don't wait for real rounds.
const fn pace(millis: u64) -> Duration {
    Duration::from_millis(if cfg!(test) { millis / 100 } else { millis })
}

/// The stream of what happens in Rex, which only stops when it's told to.
#[derive(Default)]
struct RexStream(Mutex<RexState>);

#[derive(Default)]
enum RexState {
    #[default]
    Quiet,
    Open(CancelToken),
    /// For good.
    Over,
}

impl RexStream {
    /// Leave to listen, unless it is over.
    fn open(&self) -> Option<CancelToken> {
        let mut state = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if matches!(*state, RexState::Over) {
            return None;
        }
        let token = CancelToken::default();
        *state = RexState::Open(token.clone());
        Some(token)
    }

    fn end(&self, next: RexState) {
        let mut state = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let RexState::Open(token) = &*state {
            token.cancel();
        }
        if !matches!(*state, RexState::Over) {
            *state = next;
        }
    }
}

/// The threads as they run. Dropping it stops them and waits until they have.
pub(super) struct Runner {
    stops: Vec<Sender<()>>,
    threads: Vec<JoinHandle<()>>,
    rex: Arc<RexStream>,
}

/// Does `work` at once and then `every` so often, until the other end of `stop` is gone.
fn repeat(stop: &Receiver<()>, every: Duration, mut work: impl FnMut()) {
    loop {
        work();
        if stop.recv_timeout(every) != Err(RecvTimeoutError::Timeout) {
            return;
        }
    }
}

impl Runner {
    pub(super) fn start(desk: &Arc<Desk>, outside: Arc<dyn Outside>) -> std::io::Result<Self> {
        let rex = Arc::new(RexStream::default());
        let mut runner = Self {
            stops: Vec::new(),
            threads: Vec::new(),
            rex: rex.clone(),
        };

        let (at, stream) = (desk.clone(), rex.clone());
        runner.spawn("clawban-monitor", ROUND, move || {
            at.round();
            if !is_rex_on(&at) {
                stream.end(RexState::Quiet);
            }
        })?;

        let at = desk.clone();
        runner.spawn("clawban-pulls", PULLS, move || {
            drop(at.monitor.poll_pulls())
        })?;

        let at = desk.clone();
        runner.spawn("clawban-outbox", MAIL, move || at.dispatcher.tick())?;

        let at = desk.clone();
        runner.spawn("clawban-errands", ERRANDS, move || {
            at.errands.send(&at.monitor, &at.dispatcher);
            at.moves.write();
        })?;

        let at = desk.clone();
        runner.spawn("clawban-linear", ERRANDS, move || at.syncer.tick())?;

        // Apart from the sync, as it can start a captain.
        let at = desk.clone();
        runner.spawn("clawban-due-today", MAIL, move || at.due_today.tick())?;

        let at = desk.clone();
        runner.spawn("clawban-suggestions", MAIL, move || at.suggestions.tick())?;

        // Apart from the round: a long transcript takes a while to read.
        let at = desk.clone();
        runner.spawn("clawban-context", CONTEXT, move || at.gauge.look(&[]))?;

        let at = desk.clone();
        runner.spawn("clawban-theme", THEME, move || at.theme.look())?;

        // On a thread of their own, as a start can take a minute and nobody should wait for it to be told something.
        let at = desk.clone();
        runner.spawn("clawban-starts", ERRANDS, move || {
            at.errands.start(&at.monitor)
        })?;

        let at = desk.clone();
        runner.spawn("clawban-rex", ROUND, move || {
            if is_rex_on(&at)
                && let Some(cancel) = rex.open()
            {
                outside.listen_to_rex(&cancel, &mut |event| drop(at.monitor.rex_event(event)));
            }
        })?;
        Ok(runner)
    }

    fn spawn(
        &mut self,
        name: &str,
        every: Duration,
        work: impl FnMut() + Send + 'static,
    ) -> std::io::Result<()> {
        let (stop, stopped) = mpsc::channel();
        let thread = std::thread::Builder::new().name(name.to_owned());
        self.threads
            .push(thread.spawn(move || repeat(&stopped, every, work))?);
        self.stops.push(stop);
        Ok(())
    }
}

fn is_rex_on(desk: &Desk) -> bool {
    desk.tools.engine.settings().rex.enabled
}

impl Drop for Runner {
    fn drop(&mut self) {
        self.stops.clear();
        self.rex.end(RexState::Over);
        for thread in self.threads.drain(..) {
            // One that panicked has stopped too.
            let _ = thread.join();
        }
    }
}
