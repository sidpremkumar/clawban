//! The states of a chat worth a picture, on the demo's boards.

use clawban_domain::board::Board;
use clawban_domain::card::Card;
use clawban_domain::card::agent::{CardAgent, RequestKind};
use clawban_domain::coordinator::HandoffDigest;
use clawban_domain::ids::{CanvasId, ThreadId};
use clawban_domain::time::Span;
use clawban_engine::command::{PanelEdit, UiCommand};
use clawban_engine::query::Loadable;
use clawban_engine::recycle::digest::Status;
use clawban_engine::recycle::pressure::ContextHealth;
use clawban_integrations::t3::command::RunId;
use clawban_integrations::t3::db::queue::{Queue, QueuedRun};
use clawban_integrations::t3::transcript::RunState;
use clawban_store::settings::ui_state::PanelTab;

use super::chat::{self, Chat, Fate};
use super::chats::message_notice;
use super::demo;
use super::pressure::Swap;
use super::pull_card::{Next, Place, PullCard};
use super::recovery::{Role, notice};
use super::source::Read;
use super::subject::{self, Who};
use crate::screens::{Scene, missions, prs};
use crate::shell::state::AppState;

/// Where `demo::PULL` is written in a window of 1280 by 800 points.
pub const PULL_LINK: [f32; 4] = [1058.5, 519.3, 179.4, 20.0];

pub const ALL: &[Scene] = &[
    ("captain/chat", |app| {
        captain(app);
    }),
    ("captain/loading", |app| {
        with(app, |chat| {
            *chat = Chat::default();
            chat.is_staged = true;
        });
    }),
    ("captain/no-messages", |app| {
        with(app, |chat| {
            *chat = Chat::default();
            chat.status = chat::Status::Ready;
        });
    }),
    ("captain/missing", |app| {
        with(app, |chat| {
            *chat = Chat::default();
            chat.heard(Read::Missing, "captain");
        });
    }),
    ("captain/load-error", |app| {
        with(app, |chat| {
            *chat = Chat::default();
            let why =
                "T3 Code has no database at ~/.t3/userdata/state.sqlite. Is T3 Code installed?";
            chat.heard(Read::Failed(why.to_owned()), "captain");
        });
    }),
    ("captain/pull-card", |app| {
        captain(app);
        // What GitHub says, which nobody reads in a demo.
        let pulls = prs::fixtures::demo().repos.into_iter();
        if let Some(agents) = app.agents_mut() {
            agents.pulls = pulls.flat_map(|repo| repo.pulls).collect();
        }
        app.chats_mut().pull_card = PullCard::Open {
            place: Place {
                url: demo::PULL.to_owned(),
                rect: PULL_LINK,
            },
            is_on_card: false,
            next: Next::Stay,
        };
    }),
    ("captain/not-sent", not_sent),
    ("captain/queue", queue),
    ("captain/recovery", |app| {
        with(app, |chat| {
            chat.draft.set("Ship trail search tonight?");
            let why = "Couldn't recreate the missing workspace of thread demo-mate, so the message was not sent. Could \
                       not recreate the worktree for branch 'trailhead/captain' at /tmp/trailhead.";
            chat.notice = Some(notice(why, Role::Captain, true, true));
        });
    }),
    ("captain/pressure", |app| {
        let since = app.now() - Span::seconds(20);
        filling(app, ContextHealth::estimate(592_000, 200_000), |swap| {
            swap.asked_at = Some(since);
        });
    }),
    ("captain/pressure-ready", |app| {
        let digest = HandoffDigest {
            session_id: "demo-mate".into(),
            written_at: app.now() - Span::minutes(5),
            path_or_canvas_id: "canvas:trail-plan".to_owned(),
        };
        let text = String::new();
        filling(app, ContextHealth::exact(172_000, 200_000), |swap| {
            swap.digest = Some(Status::Fresh { digest, text });
        });
    }),
    ("captain/question", |app| {
        request(app, RequestKind::Question)
    }),
    ("captain/approval", |app| {
        request(app, RequestKind::Approval)
    }),
    ("captain/secret", |app| request(app, RequestKind::Secret)),
    ("captain/set-aside", |app| {
        request(app, RequestKind::Question);
        let thread = agent_thread(app, |card| {
            card.agent.as_ref().is_some_and(|a| a.needs_input())
        });
        if let Some(thread) = thread {
            let chat = app.chats_mut().chat(&thread);
            chat.aside = chat.form.as_ref().map(|(id, _)| id.clone());
        }
    }),
    ("captain/tool-running", |app| {
        agent_thread(app, |card| {
            card.agent.as_ref().is_some_and(CardAgent::is_working)
        });
    }),
    ("captain/agent-failed", |app| {
        let failed = |card: &Card| {
            let agent = card.agent.as_ref();
            agent.is_some_and(|agent| agent.status.is_finished_badly())
        };
        if let Some(thread) = agent_thread(app, failed) {
            app.fill_demo_chat(&thread);
        }
    }),
];

/// The first board with a captain, with the panel on the captain's chat.
fn captain(app: &mut AppState) -> Option<ThreadId> {
    let view = app.view()?;
    let boards = view.boards();
    let board: &Board = boards.iter().find(|board| board.captain.is_some())?;
    let thread = board.captain.as_ref()?.thread.thread_id.clone();
    app.selected = Some(board.id);
    app.sheet = None;
    app.card = None;
    let engine = app.engine()?;
    for edit in [PanelEdit::Select(None), PanelEdit::OpenOn(PanelTab::Chat)] {
        let panel = UiCommand::Panel {
            board: board.id,
            edit,
        };
        let _ = engine.apply(panel);
    }
    missions::scenes::cancel_all(app, board.id);
    app.fill_demo_chat(&thread);
    Some(thread)
}

impl AppState {
    /// Puts what the demo has of a thread in its chat.
    pub fn fill_demo_chat(&mut self, thread: &ThreadId) {
        if let Some(view) = self.view() {
            let read = demo::read(&view, thread);
            self.chats_mut().chat(thread).heard(read, "agent");
        }
    }
}

/// The captain's chat in which it drew `canvas`, and a page of its own.
pub fn with_pages(app: &mut AppState, canvas: &CanvasId) -> Option<ThreadId> {
    let thread = captain(app)?;
    let page = "<h3>GPX and FIT</h3><table><tr><th>Format</th><th>Read by</th></tr><tr><td>GPX</td><td>every app</td>\
                </tr><tr><td>FIT</td><td>watches</td></tr></table>";
    let pages = &mut app.canvases_mut().pages;
    pages.insert(
        (thread.clone(), demo::DRAWN.to_owned()),
        Loadable::Ready(page.into()),
    );
    app.chats_mut()
        .chat(&thread)
        .heard(demo::drawn(canvas), "captain");
    let subject = subject::on_show(app)?;
    app.relink_chat(&subject);
    Some(thread)
}

/// The captain's chat when it is this full, with the gauge's panel open.
pub fn filling(app: &mut AppState, health: ContextHealth, change: impl FnOnce(&mut Swap)) {
    let (Some(thread), Some(board)) = (captain(app), app.selected) else {
        return;
    };
    let mut swap = Swap::default();
    swap.digest = Some(Status::Missing);
    change(&mut swap);
    let own = &mut app.chats_mut().pressure;
    own.staged.insert(thread, health);
    own.swaps.insert((board, Who::Captain), swap);
    own.open = Some((board, Who::Captain));
}

fn with(app: &mut AppState, change: impl FnOnce(&mut Chat)) {
    if let Some(thread) = captain(app) {
        change(app.chats_mut().chat(&thread));
    }
}

/// The chat of the first card's agent like this.
fn agent_thread(app: &mut AppState, is_it: impl Fn(&Card) -> bool) -> Option<ThreadId> {
    captain(app)?;
    let view = app.view()?;
    let card = view.cards_on(app.selected?).find(|card| is_it(card))?;
    let _ = app.engine()?.apply(UiCommand::OpenAgentChat(card.id));
    Some(card.agent.as_ref()?.thread_id.clone())
}

fn not_sent(app: &mut AppState) {
    with(app, |chat| {
        chat.draft.set("Hold the release until the filters are in.");
        let (post, _) = chat.post();
        let notice = message_notice("captain");
        chat.settle_post(post, Fate::NotSent(notice));
    });
}

fn queue(app: &mut AppState) {
    with(app, |chat| {
        let queued = |id: &str, text: &str, automatic| QueuedRun {
            id: RunId::new(id),
            text: Some(text.to_owned()),
            automatic,
        };
        chat.facts.run = RunState::Running;
        chat.facts.queue = Queue {
            queued: vec![queued("run-2", "Then write the release notes.", false)],
            active: Some(RunId::new("run-1")),
        };
    });
}

fn request(app: &mut AppState, kind: RequestKind) {
    let waits = |card: &Card| card.agent.as_ref().is_some_and(|agent| agent.needs_input());
    let Some(thread) = agent_thread(app, waits) else {
        return;
    };
    if let Some(view) = app.view() {
        let read = demo::asking(&view, &thread, kind);
        app.chats_mut().chat(&thread).heard(read, "agent");
    }
}
