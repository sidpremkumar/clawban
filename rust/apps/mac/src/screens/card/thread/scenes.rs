//! The Switch Thread sheet in each of its states, for a card of the demo.

use super::State;
use crate::screens::Scene;
use crate::screens::card::scenes::{sheet, with_past};
use crate::screens::settings::fixtures;
use crate::screens::settings::outside::Threads;
use crate::shell::route::Route;
use crate::shell::state::AppState;

const CARD: &str = "Weather forecast for the trip dates";
pub const PAST: [&str; 2] = ["demo-import-1", "demo-import-3"];

pub const ALL: &[Scene] = &[
    ("card/thread/threads", |app| {
        fill(app, Some(fixtures::threads()))
    }),
    ("card/thread/loading", |app| {
        fill(app, None);
        super::state(app).threads = None;
        super::state(app).error = None;
    }),
    ("card/thread/empty", |app| {
        fill(app, Some(Threads::default()))
    }),
    ("card/thread/no-cli", |app| fill(app, None)),
    ("card/thread/partial", |app| {
        let errors = vec!["website: T3 took too long to answer".to_owned()];
        fill(
            app,
            Some(Threads {
                errors,
                ..fixtures::threads()
            }),
        );
    }),
    ("card/thread/switching", |app| {
        fill(app, Some(fixtures::threads()));
        super::state(app).is_switching = true;
    }),
];

fn fill(app: &mut AppState, found: Option<Threads>) {
    let of = sheet(app, CARD, Route::CardThread);
    if let Some(card) = of {
        with_past(app, card, &PAST);
    }
    let mut state = State {
        of,
        ..State::default()
    };
    state.take(found);
    app.screens.insert(state);
}
