//! States of the board for `--scene` and goldens, on the demo's boards.

use clawban_domain::board::LinearLink;
use clawban_domain::board::card_refs::Filter;
use clawban_domain::board::column::ColumnRole;
use clawban_domain::card::Card;
use clawban_domain::card::agent::{AgentStatus, CardAgent};
use clawban_domain::ids::{CardId, ColumnId};
use clawban_domain::pr::list::PrFilter;
use clawban_engine::command::{
    BoardCommand, BoardDraft, BoardField, CardCommand, ColumnsDraft, Command, LinearCommand, Made,
};
use clawban_engine::monitor::Reach;
use clawban_integrations::github::GhError;
use clawban_integrations::http::status::{Level, Service, ServiceStatus};
use clawban_kit::board::Slot;

use super::header_drag::HeaderDrag;
use super::state::{Popover, access};
use crate::screens::Scene;
use crate::shell::route::Route;
use crate::shell::state::AppState;

pub const ALL: &[Scene] = &[
    ("board/busy", busy),
    ("board/dragging", dragging),
    ("board/dragging-agent", |app| {
        busy(app);
        hold(app, |card| {
            card.agent.as_ref().is_some_and(CardAgent::is_working)
        });
    }),
    ("board/moving-column", |app| {
        moving_column(app, ColumnRole::Todo)
    }),
    ("board/moving-agents", |app| {
        moving_column(app, ColumnRole::InProgress);
    }),
    ("board/empty-column", empty_column),
    ("board/loading", loading),
    ("board/not-connected", not_connected),
    ("board/sync-failed", sync_failed),
    ("board/missing-thread", missing_thread),
    ("board/starting", starting),
    ("board/prs", |app| pulls(app, Reach::Answers)),
    ("board/no-gh", |app| {
        pulls(app, Reach::Silent(GhError::NotInstalled))
    }),
    ("board/gh-signed-out", |app| {
        pulls(app, Reach::Silent(GhError::NotLoggedIn))
    }),
    ("board/no-prs", no_pulls),
    ("board/cards", cards),
    ("board/no-cards", no_cards),
    ("board/color", color),
];

fn change(app: &AppState, command: impl Into<Command>) -> Option<Made> {
    let outcome = app.engine()?.apply(command);
    outcome.ok().map(|o| o.made)
}

/// The board with agents at work.
pub fn busy(app: &mut AppState) {
    app.show_route(Route::Board);
    let view = app.view();
    let boards = view.iter().flat_map(|view| view.boards());
    let busiest = boards.max_by_key(|board| view.iter().flat_map(|v| v.cards_on(board.id)).count());
    app.selected = busiest.map(|b| b.id).or(app.selected);
}

fn column(app: &AppState, role: ColumnRole) -> Option<ColumnId> {
    let view = app.view()?;
    Some(app.board(&view)?.column_for(role)?.id)
}

fn card(app: &AppState, fits: impl Fn(&Card) -> bool) -> Option<CardId> {
    let view = app.view()?;
    let id = view.cards_on(app.selected?).find(|c| fits(c))?.id;
    Some(id)
}

pub fn dragging(app: &mut AppState) {
    busy(app);
    if let Some(todo) = column(app, ColumnRole::Todo) {
        hold(app, |card| card.column_id == todo);
    }
}

/// The first card like this in a hand, over the column where agents work.
fn hold(app: &mut AppState, is_it: impl Fn(&Card) -> bool) {
    let Some(to) = column(app, ColumnRole::InProgress) else {
        return;
    };
    let Some(held) = card(app, is_it) else {
        return;
    };
    app.sync_board(None);
    if let Some(state) = access(app) {
        let to = Slot::new(to.to_string(), 1);
        state.pose_drag(&held.to_string(), to, [560.0, 190.0], 4.0);
    }
}

fn moving_column(app: &mut AppState, role: ColumnRole) {
    busy(app);
    let Some(held) = column(app, role) else {
        return;
    };
    if let Some(screen) = app.board_screen_mut() {
        screen.header = HeaderDrag::Dragging {
            column: held.to_string(),
            at: [610.0, 24.0],
            grab: [150.0, 24.0],
            target: 2,
        };
    }
}

fn empty_column(app: &mut AppState) {
    busy(app);
    if let Some(todo) = column(app, ColumnRole::Todo) {
        while let Some(card) = card(app, |c| c.column_id == todo) {
            if change(app, CardCommand::Delete(card)).is_none() {
                break;
            }
        }
    }
}

/// A board linked to Linear that never synced, so it has no columns yet.
fn loading(app: &mut AppState) {
    app.show_route(Route::Board);
    let link = LinearLink {
        team_id: "team".into(),
        team_name: "Mobile".to_owned(),
        team_key: "MOB".to_owned(),
        project_id: None,
        project_name: Some("Trail maps".to_owned()),
        last_synced_at: None,
        last_sync_error: None,
    };
    let draft = BoardDraft {
        name: "Trail maps".to_owned(),
        columns: ColumnsDraft::These(Vec::new()),
        fields: vec![BoardField::Linear(Some(link))],
    };
    if let Some(Made::Board(board)) = change(app, BoardCommand::Create(Box::new(draft))) {
        app.selected = Some(board);
    }
}

fn not_connected(app: &mut AppState) {
    loading(app);
    app.integrations = vec![ServiceStatus::new(
        Service::Linear,
        Level::NeedsSetup,
        "Not connected",
    )];
}

fn sync_failed(app: &mut AppState) {
    loading(app);
    let Some(board) = app.selected else { return };
    let error = Some("The Internet connection appears to be offline.".to_owned());
    change(app, LinearCommand::Finished { board, error });
}

fn missing_thread(app: &mut AppState) {
    busy(app);
    let Some(id) = card(app, |c| {
        c.agent.as_ref().is_some_and(|a| a.status.is_active())
    }) else {
        return;
    };
    if let Some(mut agent) = app.agent_of(id) {
        agent.status = AgentStatus::Missing;
        change(app, CardCommand::SetAgent(id, Some(Box::new(agent))));
    }
}

fn starting(app: &mut AppState) {
    busy(app);
    let idle = card(app, |c| c.agent.is_none());
    if let Some(agents) = app.agents_mut() {
        agents.starting.extend(idle);
    }
}

fn open(app: &mut AppState, popover: Popover) {
    if let Some(screen) = app.board_screen_mut() {
        screen.toggle(popover);
    }
}

fn pulls(app: &mut AppState, github: Reach<GhError>) {
    busy(app);
    if let Some(agents) = app.agents_mut() {
        agents.health.github = github;
    }
    open(app, Popover::Pulls(PrFilter::All));
}

fn no_pulls(app: &mut AppState) {
    busy(app);
    while let Some(id) = card(app, |c| c.agent.is_some()) {
        if change(app, CardCommand::SetAgent(id, None)).is_none() {
            break;
        }
    }
    open(app, Popover::Pulls(PrFilter::Open));
}

fn refs(app: &mut AppState, anchor: &'static str, filter: Filter) {
    let mission = None;
    let popover = Popover::Refs {
        anchor,
        filter,
        mission,
    };
    open(app, popover);
}

fn cards(app: &mut AppState) {
    busy(app);
    refs(app, "next-open", Filter::Open);
}

fn no_cards(app: &mut AppState) {
    app.show_route(Route::Board);
    refs(app, "next-open", Filter::Working);
}

fn color(app: &mut AppState) {
    busy(app);
    // The picker opens on a colour of the theme, which the first frame would tell apart.
    app.note_system_dark(true);
    if let Some(column) = column(app, ColumnRole::InProgress) {
        app.pick_color(column);
    }
}
