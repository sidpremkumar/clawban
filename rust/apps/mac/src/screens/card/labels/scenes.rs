//! The labels sheet in each of its states, for a card of the demo.

use clawban_engine::command::{CardCommand, CardField};
use clawban_integrations::github::labels::LabelError;
use rune::TextEdit;

use super::State;
use crate::screens::Scene;
use crate::screens::card::scenes::sheet;
use crate::screens::settings::fixtures;
use crate::screens::settings::repos::NoLabels;
use crate::shell::route::Route;
use crate::shell::state::AppState;

const CARD: &str = "Weather forecast for the trip dates";

pub const ALL: &[Scene] = &[
    ("card/labels/board", |app| fill(app, |_| {})),
    ("card/labels/own", |app| {
        fill(app, |state| state.text = TextEdit::new("bug, long gone"));
    }),
    ("card/labels/loading", |app| {
        fill(app, |state| state.found = None)
    }),
    ("card/labels/failed", |app| {
        fill(app, |state| {
            let folder = "~/code/trailhead".into();
            let why = LabelError::NoFolder(folder).to_string();
            state.found = Some(Err(NoLabels::Because(why)));
        });
    }),
    ("card/labels/signed-out", |app| {
        fill(app, |state| state.found = Some(Err(NoLabels::SignedOut)));
    }),
];

/// With the repo's labels already read.
fn fill(app: &mut AppState, more: impl FnOnce(&mut State)) {
    let Some(card) = sheet(app, CARD, Route::CardLabels) else {
        return;
    };
    let labels = CardField::PrLabels(None);
    if let Some(engine) = app.engine() {
        let _ = engine.apply(CardCommand::Edit(card, vec![labels]));
    }
    let view = app.view();
    let now = view.as_ref().and_then(|view| {
        let card = view.card(card)?;
        Some(card.agent_pr_labels(view.board(card.board_id)?))
    });
    let now = now.unwrap_or_default();
    let mut state = State {
        of: Some(card),
        first: now.clone(),
        found: Some(Ok(fixtures::labels())),
        ..State::default()
    };
    state.set(&now);
    more(&mut state);
    app.screens.insert(state);
}
