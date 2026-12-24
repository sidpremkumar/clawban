//! The integrations of a Mac that isn't the demo's, made up.

use clawban_domain::time::Span;
use clawban_engine::command::FIRST_BOARD;
use clawban_engine::monitor::{Health, Reach};
use clawban_integrations::t3::server::Connection;

use super::facts::{Facts, Known};
use crate::screens::settings::services::Control;
use crate::shell::route::Route;
use crate::shell::state::AppState;

/// Every service set up, two of them in trouble, with the list open.
pub fn all(app: &mut AppState) {
    let facts = Facts {
        t3_installed: true,
        t3: Some(Control::Known(Connection::Connected)),
        rex_enabled: true,
        rex_installed: true,
        rex_answers: Some(false),
        has_linear: true,
        has_grafana: true,
        grafana: Some(Err("Grafana refused the token (401).".to_owned())),
        ..Facts::default()
    };
    let known = Known {
        health: Health {
            t3: Reach::Answers,
            ..Health::default()
        },
        needs_linear: true,
        linear_synced: Some(app.now() - Span::minutes(5)),
        ..Known::default()
    };
    app.integrations = facts.statuses(&known, app.now());
    app.looked.facts = Some(facts);
    app.sidebar.integrations_open = true;
}

/// A Mac with Rex and without T3, on the board a first launch makes.
pub fn rex_offer(app: &mut AppState) {
    app.show_route(Route::Board);
    if let Some(view) = app.view() {
        let boards = view.boards();
        app.selected = boards.iter().find(|b| b.name == FIRST_BOARD).map(|b| b.id);
    }
    let facts = Facts {
        rex_installed: true,
        ..Facts::default()
    };
    app.integrations = facts.statuses(&Known::default(), app.now());
    app.looked.facts = Some(facts);
}
