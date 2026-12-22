//! The engine's background work, started in one place.

use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread::JoinHandle;
use std::time::Duration;

use crate::engine::Engine;
use crate::events::{Change, Event};

/// How long the settings and the view state stay as they are before they are written: a drag changes them many times a
/// second.
const SAVE_DELAY: Duration = Duration::from_millis(500);

/// What the thread that saves hears.
enum Signal {
    Changed,
    Stop,
}

/// How the services run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Config {
    /// Talk to the outside world: poll agents, send messages, sync. Off, the engine only looks after its own files,
    /// which is all that tests, demos and a second copy of the app may do.
    pub live: bool,
}

/// The services as they run. Dropping it stops them, once what is left to save is saved.
#[must_use = "dropping it stops the services"]
#[derive(Debug)]
pub struct Services {
    config: Config,
    stop: Option<Sender<Signal>>,
    saver: Option<JoinHandle<()>>,
}

/// Why the services can't start.
#[derive(Debug, thiserror::Error)]
#[error("can't start the thread that saves the settings: {0}")]
pub struct StartServicesError(#[from] std::io::Error);

/// Starts everything the engine does by itself. The app calls it once, at launch.
pub fn start(engine: &Engine, config: Config) -> Result<Services, StartServicesError> {
    let (stop, signals) = mpsc::channel();
    let changed = stop.clone();
    engine.listen(move |event| !is_kept_beside(event) || changed.send(Signal::Changed).is_ok());
    let engine = engine.clone();
    let saver = std::thread::Builder::new()
        .name("clawban-settings".to_owned())
        .spawn(move || save_settings(&engine, &signals))?;
    Ok(Services {
        config,
        stop: Some(stop),
        saver: Some(saver),
    })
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
fn save_settings(engine: &Engine, signals: &Receiver<Signal>) {
    let mut is_due = false;
    loop {
        let signal = if is_due {
            signals.recv_timeout(SAVE_DELAY)
        } else {
            signals.recv().map_err(|_| RecvTimeoutError::Disconnected)
        };
        match signal {
            Ok(Signal::Changed) => is_due = true,
            // One that fails is tried again until it works.
            Err(RecvTimeoutError::Timeout) => is_due = engine.save_settings().is_err(),
            Ok(Signal::Stop) | Err(RecvTimeoutError::Disconnected) => {
                let _ = engine.save_settings();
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

#[cfg(test)]
mod tests {
    use clawban_domain::ids::BoardId;
    use clawban_store::settings::Saved;
    use clawban_store::settings::ui_state::UiState;

    use super::*;
    use crate::command::{PanelEdit, UiCommand};
    use crate::testing::Rig;

    fn drag(rig: &Rig, board: BoardId, width: f64) {
        let edit = PanelEdit::Width(width);
        rig.run(UiCommand::Panel { board, edit });
    }

    /// What a second launch would find.
    fn saved(rig: &Rig) -> UiState {
        Saved::load(&rig.root(), rig.engine.now()).unwrap().value
    }

    #[test]
    fn the_view_state_is_saved_a_moment_after_it_changed() {
        let rig = Rig::new();
        let board = rig.personal("One");
        let services = start(&rig.engine, Config::default()).unwrap();
        assert!(
            !services.config().live,
            "nothing outside is touched unless asked"
        );
        for width in [400.0, 500.0, 520.0] {
            drag(&rig, board, width);
        }
        let mut waited = Duration::ZERO;
        while saved(&rig) != *rig.engine.ui_state() {
            assert!(waited < Duration::from_secs(20), "it was never saved");
            std::thread::sleep(Duration::from_millis(50));
            waited += Duration::from_millis(50);
        }
        services.stop();
    }

    #[test]
    fn stopping_saves_what_is_left() {
        let rig = Rig::new();
        let board = rig.personal("One");
        let services = start(&rig.engine, Config::default()).unwrap();
        drag(&rig, board, 520.0);
        services.stop();
        assert_eq!(saved(&rig), *rig.engine.ui_state());
        // The engine goes on without them.
        drag(&rig, board, 480.0);
    }
}
