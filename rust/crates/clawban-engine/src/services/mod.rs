//! The engine's background work, started in one place.

mod care;
mod desk;
mod runner;
#[cfg(test)]
pub(crate) mod tests;

use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread::JoinHandle;
use std::time::Duration;

use crate::engine::Engine;
use crate::events::{Change, Event};
use crate::outbound::Outbound;
use crate::outbound::live::{LiveRefused, Permit};

use care::{Care, Patient, Round};
pub use desk::Desk;
use runner::Runner;

/// How long the settings and the view state stay as they are before they are written: a drag changes them many times a
/// second.
const SAVE_DELAY: Duration = Duration::from_millis(500);

/// Tests don't wait for real rounds.
const fn pace(millis: u64) -> Duration {
    Duration::from_millis(if cfg!(test) { millis / 100 } else { millis })
}

/// What the thread that saves hears.
enum Signal {
    Changed,
    Stop,
}

/// How the services run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Config {
    /// Act on the outside world. Off, the services still look at agents and pull requests and keep the boards current, but
    /// send, start and change nothing: the gate writes down what they would have done.
    pub live: bool,
}

/// The services as they run. Dropping it stops them, once what is left to save is saved.
#[must_use = "dropping it stops the services"]
pub struct Services {
    config: Config,
    engine: Engine,
    outside: Option<(Arc<Desk>, Runner)>,
    stop: Option<Sender<Signal>>,
    saver: Option<JoinHandle<()>>,
    /// Given back last, when the threads have gone.
    _claim: Claim,
}

/// The right to run the services, which one set has at a time: from before anything of it starts until all of it has
/// stopped.
struct Claim(Engine);

impl Claim {
    fn on(engine: &Engine) -> Option<Self> {
        engine.claim_services().then(|| Self(engine.clone()))
    }
}

impl Drop for Claim {
    fn drop(&mut self) {
        self.0.release_services();
    }
}

/// Why the services can't start.
#[derive(Debug, thiserror::Error)]
pub enum StartServicesError {
    #[error("can't start a thread for the engine's work: {0}")]
    Thread(#[from] std::io::Error),
    /// They may run, only not live.
    #[error(transparent)]
    Refused(#[from] LiveRefused),
    /// A second set would send everything twice.
    #[error("Clawban's services are running already.")]
    Running,
}

/// Starts everything the engine does by itself. The app calls it once, at launch.
pub fn start(engine: &Engine, config: Config) -> Result<Services, StartServicesError> {
    let claim = Claim::on(engine).ok_or(StartServicesError::Running)?;
    let outside = engine.ports().outside.as_ref();
    let redactor = outside.map(|outside| outside.redactor());
    let care = Arc::new(Care::new(engine, redactor.unwrap_or_default()));
    let outside = match engine.ports().outside.clone() {
        Some(outside) => {
            let out = gate(engine, &*outside, config)?;
            let desk = Arc::new(Desk::new(engine, &outside, out, care.clone()));
            let runner = Runner::start(&desk, outside, &care)?;
            engine.offer(&desk);
            Some((desk, runner))
        }
        None => None,
    };
    let (stop, signals) = mpsc::channel();
    let changed = stop.clone();
    engine.listen(move |event| !is_kept_beside(event) || changed.send(Signal::Changed).is_ok());
    let kept = engine.clone();
    let patient = care.of("settings", SAVE_DELAY);
    let saver = std::thread::Builder::new()
        .name("clawban-settings".to_owned())
        .spawn(move || save_settings(&kept, &signals, patient))?;
    Ok(Services {
        config,
        engine: engine.clone(),
        outside,
        stop: Some(stop),
        saver: Some(saver),
        _claim: claim,
    })
}

/// The one gate. Going live is refused while the installed app may be acting on the same agents.
fn gate(
    engine: &Engine,
    outside: &dyn crate::ports::Outside,
    config: Config,
) -> Result<Outbound, LiveRefused> {
    let clock = engine.ports().clock.clone();
    if !config.live {
        return Ok(Outbound::dry_run(clock));
    }
    let boards = engine.clone();
    let origin = Arc::new(move || boards.view().workspace().origin);
    let permit = Permit::ask(origin, outside.shipped())?;
    Ok(Outbound::live(outside.hands(engine), permit, clock))
}

/// The change is to the settings or the view state, which have files of their own.
const fn is_kept_beside(event: &Event) -> bool {
    matches!(
        event,
        Event::Change(
            Change::SettingsChanged
                | Change::ViewStateChanged
                | Change::PanelChanged(_)
                | Change::PanelResized(_)
        )
    )
}

/// Saves the settings and the view state a moment after they changed, until it is told to stop.
fn save_settings(engine: &Engine, signals: &Receiver<Signal>, mut patient: Patient) {
    let mut due_in = None;
    loop {
        let signal = match due_in {
            Some(pause) => signals.recv_timeout(pause),
            None => signals.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        match signal {
            Ok(Signal::Changed) => due_in = due_in.or(Some(SAVE_DELAY)),
            // One that fails is tried again until it works.
            Err(RecvTimeoutError::Timeout) => {
                due_in = match patient.round(|| engine.save_settings().is_err()) {
                    Round::Done(has_failed) => has_failed.then_some(SAVE_DELAY),
                    Round::Again(pause) => Some(pause),
                    Round::Over => return,
                }
            }
            Ok(Signal::Stop) | Err(RecvTimeoutError::Disconnected) => {
                patient.round(|| drop(engine.save_settings()));
                return;
            }
        }
    }
}

impl Services {
    pub const fn config(&self) -> Config {
        self.config
    }

    /// Stops them and waits until they have.
    pub fn stop(mut self) {
        self.end();
    }

    fn end(&mut self) {
        if let Some((desk, runner)) = self.outside.take() {
            self.engine.withdraw_services();
            drop(runner);
            desk.errands.leave();
            desk.dispatcher.save();
            desk.moves.write();
        }
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(Signal::Stop);
        }
        if let Some(saver) = self.saver.take() {
            let _ = saver.join();
        }
    }
}

impl Drop for Services {
    fn drop(&mut self) {
        self.end();
    }
}

impl std::fmt::Debug for Services {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut services = f.debug_struct("Services");
        services
            .field("config", &self.config)
            .finish_non_exhaustive()
    }
}
