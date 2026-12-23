//! Loading a canvas's page into the web view that the Swift shell makes for it.
//!
//! Every load has an [`Attempt`], and what the shell reports carries it, so news of an earlier load changes nothing.

use rune::machine::{Attempt, Effects, Seq};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum CanvasState {
    #[default]
    Idle,
    Loading(Attempt),
    Shown(Attempt),
    Failed(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CanvasEvent {
    /// Its place is on screen.
    Appeared,
    Retry,
    Finished(Attempt),
    /// It couldn't be loaded, or its process stopped later on.
    Failed(Attempt, String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CanvasEffect {
    Load(Attempt),
}

pub fn step(state: &mut CanvasState, seq: &mut Seq, event: CanvasEvent) -> Effects<CanvasEffect> {
    match (&*state, event) {
        (CanvasState::Idle, CanvasEvent::Appeared)
        | (CanvasState::Failed(_), CanvasEvent::Retry) => {
            let attempt = seq.next();
            *state = CanvasState::Loading(attempt);
            Effects::one(CanvasEffect::Load(attempt))
        }
        (CanvasState::Loading(now), CanvasEvent::Finished(attempt)) if *now == attempt => {
            *state = CanvasState::Shown(attempt);
            Effects::none()
        }
        (
            CanvasState::Loading(now) | CanvasState::Shown(now),
            CanvasEvent::Failed(attempt, reason),
        ) if *now == attempt => {
            *state = CanvasState::Failed(reason);
            Effects::none()
        }
        _ => Effects::none(),
    }
}
