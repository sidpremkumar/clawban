//! States of the card panel for `--scene` and goldens, on the demo's cards.

use clawban_domain::agent_runtime::{RexAgentRef, RexCli, RuntimeKind, WorktreeKind};
use clawban_domain::board::workspace::RexWorkspace;
use clawban_domain::card::agent::{AgentStatus, CardAgent};
use clawban_domain::ids::{AgentId, CardId, RexBlockId, RexSessionId, RexWindowId};
use clawban_domain::pr::{PrState, PullRequestRef};
use clawban_domain::time::Span;
use clawban_engine::command::{CardCommand, CardField};
use clawban_engine::monitor::Reach;
use clawban_integrations::github::GhError;
use rune::TextEdit;
use rune_kit::{DatePickerState, DateValue};

use crate::screens::Scene;
use crate::screens::board::scenes::busy;
use crate::shell::route::{About, Route, Sheet};
use crate::shell::state::AppState;

const RUNNING: &str = "Weather forecast for the trip dates";
const WAITING: &str = "Ask before deleting a trip";
const DONE: &str = "Trail page with an elevation chart";
const STUCK: &str = "Trail search with filters and saved queries";
const FAILED: &str = "Save trails to a wishlist";
const IDLE: &str = "Share a trip by read-only link";

pub const ALL: &[Scene] = &[
    ("card/running", |app| {
        open(app, RUNNING);
    }),
    ("card/waiting", |app| {
        open(app, WAITING);
    }),
    ("card/finished", finished),
    ("card/stuck", |app| {
        open(app, STUCK);
    }),
    ("card/failed", |app| {
        open(app, FAILED);
    }),
    ("card/missing-pane", missing_pane),
    ("card/missing-thread", missing_thread),
    ("card/settle-refused", settle_refused),
    ("card/start", start),
    ("card/starting", starting),
    ("card/no-repo", no_repo),
    ("card/calendar", calendar),
    ("card/notes", notes),
    ("card/prs", |app| {
        many_pulls(app);
    }),
    ("card/no-match", no_match),
    ("card/no-gh", |app| no_github(app, GhError::NotInstalled)),
    ("card/gh-signed-out", |app| {
        no_github(app, GhError::NotLoggedIn);
    }),
];

fn change(app: &AppState, command: CardCommand) {
    if let Some(engine) = app.engine() {
        let _ = engine.apply(command);
    }
}

/// Shows the board of this card, with the card open.
pub fn open(app: &mut AppState, title: &str) -> Option<CardId> {
    busy(app);
    let view = app.view()?;
    let boards = view.boards().into_iter();
    let mut cards = boards.flat_map(|board| view.cards_on(board.id));
    let card = cards.find(|card| card.title == title)?;
    (app.selected, app.card) = (Some(card.board_id), Some(card.id));
    Some(card.id)
}

/// Has the card's agent come after these threads, which it had before.
pub fn with_past(app: &AppState, card: CardId, threads: &[&str]) {
    let Some(now) = app.agent_of(card) else {
        return;
    };
    for thread in threads {
        let past = CardAgent {
            thread_id: (*thread).into(),
            ..now.clone()
        };
        change(app, CardCommand::SetAgent(card, Some(Box::new(past))));
    }
    change(app, CardCommand::SetAgent(card, Some(Box::new(now))));
}

/// Shows one of the card's sheets over it.
pub fn sheet(app: &mut AppState, title: &str, route: Route) -> Option<CardId> {
    let card = open(app, title)?;
    let about = About::Card(card);
    app.sheet = Some(Sheet { route, about });
    Some(card)
}

fn with_agent(
    app: &mut AppState,
    title: &str,
    edit: impl FnOnce(&mut CardAgent),
) -> Option<CardId> {
    let card = open(app, title)?;
    let mut agent = app.agent_of(card)?;
    edit(&mut agent);
    change(app, CardCommand::SetAgent(card, Some(Box::new(agent))));
    Some(card)
}

/// The run ended well, long enough ago for the captain to have had its turn, and left no pull request.
fn finished(app: &mut AppState) {
    let now = app.now();
    with_agent(app, DONE, |agent| {
        agent.pull_requests.clear();
        agent.updated_at = Some(now - Span::hours(3));
        agent.last_message = Some(
            "The chart is on the trail page behind the `elevation` flag. It reads the profile from the GPX file, and \
             trails without one show a note instead. Say if you want it on for everyone and I will open a pull request."
                .to_owned(),
        );
    });
}

pub fn in_rex(agent: &mut CardAgent, status: AgentStatus) {
    agent.runtime = Some(RuntimeKind::Rex);
    agent.status = status;
    agent.failure = None;
    agent.worktree_path = Some("/demo/worktrees/wishlist".to_owned());
    agent.rex = Some(RexAgentRef {
        agent_id: AgentId::new("cb_0123456789abcdef0123456789abcdef"),
        session_id: RexSessionId::new("session:1111"),
        window_id: RexWindowId::new("window:1111"),
        block_id: RexBlockId::new("block:1a2b3c4d5e6f"),
        cli: RexCli::Claude,
        model: None,
        worktree_kind: WorktreeKind::Git,
        pane_count: Some(1),
    });
}

pub fn repo() -> RexWorkspace {
    RexWorkspace {
        repo_title: "trailhead".to_owned(),
        ..RexWorkspace::new("/demo/trailhead")
    }
}

fn missing_pane(app: &mut AppState) {
    let card = with_agent(app, FAILED, |agent| in_rex(agent, AgentStatus::Missing));
    if let Some(card) = card {
        change(
            app,
            CardCommand::Edit(card, vec![CardField::Rex(Some(repo()))]),
        );
    }
}

fn missing_thread(app: &mut AppState) {
    with_agent(app, RUNNING, |agent| agent.status = AgentStatus::Missing);
}

fn settle_refused(app: &mut AppState) {
    let card = with_agent(app, FAILED, |agent| in_rex(agent, AgentStatus::Completed));
    let why = "Clove won't remove this worktree: 2 forks were made from it. Pass --keep-forks to keep them.";
    if let (Some(card), Some(agents)) = (card, app.agents_mut()) {
        agents.settle_error = Some((card, why.to_owned()));
    }
}

fn start(app: &mut AppState) {
    if let Some(card) = open(app, IDLE) {
        app.card_panel_mut(card).start.options_open = true;
    }
}

fn starting(app: &mut AppState) {
    let card = open(app, IDLE);
    if let Some(agents) = app.agents_mut() {
        agents.starting.extend(card);
    }
}

/// A card for Rex that has no repo yet.
fn no_repo(app: &mut AppState) {
    open(app, IDLE);
    let Some(board) = app.selected else { return };
    let runtime = clawban_engine::command::BoardCommand::Edit(
        board,
        clawban_engine::command::BoardField::T3(None),
    );
    if let Some(engine) = app.engine() {
        let _ = engine.apply(runtime);
    }
}

fn calendar(app: &mut AppState) {
    if let Some(card) = open(app, FAILED) {
        // A month of its own, so the picture doesn't change with the demo's clock.
        let state = DatePickerState::new(DateValue::new(2026, 3, 4));
        let panel = app.card_panel_mut(card);
        (panel.is_due_open, panel.due) = (true, Some(state));
    }
}

fn notes(app: &mut AppState) {
    if let Some(card) = open(app, IDLE) {
        app.card_panel_mut(card).notes_open = true;
    }
}

/// Fifty pull requests in two repos.
pub fn many_pulls(app: &mut AppState) -> Option<CardId> {
    with_agent(app, STUCK, |agent| {
        agent.loop_state = None;
        agent.pull_requests = (1..=50)
            .map(|number| PullRequestRef {
                number,
                repository: None,
                url: format!(
                    "https://github.com/acme/{}/pull/{number}",
                    if number % 3 == 0 {
                        "trails-api"
                    } else {
                        "trails"
                    }
                ),
                state: Some(match number % 4 {
                    0 => PrState::Merged,
                    1 => PrState::Closed,
                    _ => PrState::Open,
                }),
            })
            .collect();
    })
}

fn no_match(app: &mut AppState) {
    if let Some(card) = many_pulls(app) {
        app.card_panel_mut(card).pulls.query = TextEdit::new("snowmobile");
    }
}

fn no_github(app: &mut AppState, why: GhError) {
    open(app, STUCK);
    if let Some(agents) = app.agents_mut() {
        agents.health.github = Reach::Silent(why);
    }
}
