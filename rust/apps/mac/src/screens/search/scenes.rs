//! States of the search worth a picture.

use clawban_engine::command::CardCommand;

use crate::screens::Scene;
use crate::shell::route::{About, Route, Sheet};
use crate::shell::state::AppState;

pub const ALL: &[Scene] = &[
    ("search/results", |app| ask(app, "trail")),
    ("search/number", |app| ask(app, "#34")),
    ("search/nothing", |app| ask(app, "zeppelin")),
    ("search/no-agents", |app| {
        let view = app.view();
        let cards = view.iter().flat_map(|view| view.cards_with_agents());
        let cards: Vec<_> = cards.map(|card| card.id).collect();
        for card in cards {
            if let Some(engine) = app.engine() {
                let _ = engine.apply(CardCommand::SetAgent(card, None));
            }
        }
        ask(app, "");
    }),
];

fn ask(app: &mut AppState, text: &str) {
    app.show_route(Route::Board);
    app.sheet = Some(Sheet {
        route: Route::Search,
        about: About::Text(text.to_owned()),
    });
    app.search_for(text.to_owned());
}
