//! The threads that keep the services going.

use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

use clawban_integrations::poller::CancelToken;

use super::care::Care;
use super::desk::Desk;
use super::pace;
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

impl Runner {
    pub(super) fn start(
        desk: &Arc<Desk>,
        outside: Arc<dyn Outside>,
        care: &Arc<Care>,
    ) -> std::io::Result<Self> {
        let rex = Arc::new(RexStream::default());
        let mut runner = Self {
            stops: Vec::new(),
            threads: Vec::new(),
            rex: rex.clone(),
        };

        let (at, stream) = (desk.clone(), rex.clone());
        runner.spawn(care, "monitor", ROUND, move || {
            at.round();
            if !is_rex_on(&at) {
                stream.end(RexState::Quiet);
            }
        })?;

        let at = desk.clone();
        runner.spawn(care, "pulls", PULLS, move || drop(at.monitor.poll_pulls()))?;

        let at = desk.clone();
        runner.spawn(care, "outbox", MAIL, move || at.dispatcher.tick())?;

        let at = desk.clone();
        runner.spawn(care, "errands", ERRANDS, move || {
            at.errands.send(&at.monitor, &at.dispatcher);
            at.moves.write();
        })?;

        let at = desk.clone();
        runner.spawn(care, "linear", ERRANDS, move || at.syncer.tick())?;

        // Apart from the sync, as it can start a captain.
        let at = desk.clone();
        runner.spawn(care, "due-today", MAIL, move || at.due_today.tick())?;

        let at = desk.clone();
        runner.spawn(care, "suggestions", MAIL, move || at.suggestions.tick())?;

        // Apart from the round: a long transcript takes a while to read.
        let at = desk.clone();
        runner.spawn(care, "context", CONTEXT, move || at.gauge.look(&[]))?;

        let at = desk.clone();
        runner.spawn(care, "theme", THEME, move || at.theme.look())?;

        // On a thread of their own, as a start can take a minute and nobody should wait for it to be told something.
        let at = desk.clone();
        runner.spawn(care, "starts", ERRANDS, move || {
            at.errands.start(&at.monitor)
        })?;

        let at = desk.clone();
        runner.spawn(care, "rex", ROUND, move || {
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
        care: &Arc<Care>,
        name: &'static str,
        every: Duration,
        work: impl FnMut() + Send + 'static,
    ) -> std::io::Result<()> {
        let (stop, stopped) = mpsc::channel();
        let wait = move |pause| stopped.recv_timeout(pause) == Err(RecvTimeoutError::Timeout);
        let patient = care.of(name, every);
        let thread = std::thread::Builder::new().name(format!("clawban-{name}"));
        self.threads
            .push(thread.spawn(move || patient.repeat(wait, work))?);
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
            // A panic in it was caught and written down.
            let _ = thread.join();
        }
    }
}
