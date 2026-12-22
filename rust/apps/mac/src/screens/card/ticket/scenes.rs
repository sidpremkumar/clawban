//! The Link Linear Ticket sheet in each of its states, for a card of the demo.

use clawban_domain::board::LinearLink;
use clawban_domain::ids::CardId;
use clawban_engine::command::{BoardCommand, BoardField, CardCommand};
use clawban_engine::ports::fakes::SampleLinear;
use clawban_integrations::linear::LinearApi;
use clawban_integrations::linear::model::{IssueDetail, IssueHit};
use rune::TextEdit;

use super::State;
use crate::screens::Scene;
use crate::screens::card::scenes::sheet;
use crate::shell::route::Route;
use crate::shell::state::AppState;

const CARD: &str = "Fix the leaky kitchen tap";

pub const ALL: &[Scene] = &[
    ("card/ticket/open", |app| {
        fill(app, |_| {});
    }),
    ("card/ticket/reference", |app| {
        fill(app, |state| state.query = TextEdit::new("trl-41"));
    }),
    ("card/ticket/results", |app| {
        fill(app, |state| {
            searched(state, "map");
            state.hits = hits();
        });
    }),
    ("card/ticket/searching", |app| {
        fill(app, |state| {
            searched(state, "map");
            state.is_searching = true;
        });
    }),
    ("card/ticket/no-match", |app| {
        fill(app, |state| searched(state, "snowmobile"));
    }),
    ("card/ticket/failed", |app| {
        fill(app, |state| {
            searched(state, "map");
            state.error = Some("Linear could not be reached.".to_owned());
        });
    }),
    ("card/ticket/not-connected", |app| {
        fill(app, |state| state.is_connected = Some(false));
    }),
    ("card/ticket/keep", |app| {
        fill(app, |state| state.found = Some(ticket()));
    }),
    ("card/ticket/move", |app| {
        syncing_board(app);
        fill(app, |state| state.found = Some(ticket()));
    }),
    ("card/ticket/synced-elsewhere", |app| {
        syncing_board(app);
        synced_card(app);
        fill(app, |state| state.found = Some(ticket()));
    }),
];

fn fill(app: &mut AppState, more: impl FnOnce(&mut State)) -> Option<CardId> {
    let of = sheet(app, CARD, Route::CardTicket);
    let mut state = State {
        of,
        is_connected: Some(true),
        ..State::default()
    };
    more(&mut state);
    app.screens.insert(state);
    of
}

fn searched(state: &mut State, term: &str) {
    state.query = TextEdit::new(term);
    term.clone_into(&mut state.searched);
}

fn hits() -> Vec<IssueHit> {
    let found = SampleLinear::sample().search_issues("map", 10);
    found.unwrap_or_default()
}

pub fn ticket() -> Box<IssueDetail> {
    let mut issues = SampleLinear::sample().issues;
    Box::new(issues.swap_remove(0))
}

pub fn link() -> LinearLink {
    LinearLink {
        team_id: "team-trail".into(),
        team_key: "TRL".to_owned(),
        team_name: "Trailhead".to_owned(),
        project_id: None,
        project_name: None,
        last_synced_at: None,
        last_sync_error: None,
    }
}

/// Has "Trailhead" sync the team the ticket is in.
pub fn syncing_board(app: &AppState) {
    let view = app.view();
    let boards = view.iter().flat_map(|view| view.boards());
    let boards = boards.filter(|board| board.name == "Trailhead");
    for board in boards.map(|board| board.id) {
        let command = BoardCommand::Edit(board, BoardField::Linear(Some(link())));
        if let Some(engine) = app.engine() {
            let _ = engine.apply(command);
        }
    }
}

/// Gives the syncing board a card for the ticket.
pub fn synced_card(app: &AppState) {
    let view = app.view();
    let syncing = view.iter().flat_map(|view| view.boards());
    let syncing = syncing.filter(|board| board.linear.is_some());
    for board in syncing.map(|board| board.id) {
        let command = CardCommand::ImportIssue {
            board,
            issue: ticket(),
            column: None,
        };
        if let Some(engine) = app.engine() {
            let _ = engine.apply(command);
        }
    }
}
