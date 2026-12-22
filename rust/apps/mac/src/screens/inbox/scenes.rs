//! The states of the inbox worth a picture, on the demo's boards.

use clawban_domain::coordinator::{Captain, CoordinatorThread, Minion};
use clawban_domain::ids::{BoardId, InboxItemId};
use clawban_domain::inbox::messages::Responder;
use clawban_domain::inbox::{InboxItem, InboxKind, InboxOption};
use clawban_domain::time::Span;
use clawban_engine::command::{
    Command, CoordinatorCommand, InboxCommand, InboxMark, PanelEdit, UiCommand,
};
use clawban_store::settings::ui_state::PanelTab;

use crate::screens::Scene;
use crate::screens::missions::scenes::{cancel_all, post_crew};
use crate::shell::route::Route;
use crate::shell::state::AppState;

pub const ALL: &[Scene] = &[
    ("inbox/one", |app| {
        open(app, "Trailhead", PanelTab::Inbox);
    }),
    ("inbox/empty", |app| {
        open(app, "Chores", PanelTab::Inbox);
    }),
    ("inbox/full", |app| {
        full(app, PanelTab::Inbox);
    }),
    ("inbox/resolved", |app| {
        if let Some(board) = open(app, "Chores", PanelTab::Inbox) {
            let asked = item(app, 1, InboxKind::Decision, "Paint the fence green?", "");
            let told = item(app, 2, InboxKind::Fyi, "The gutters are clean", "");
            for (item, by) in [(asked, Responder::User), (told, Responder::Captain)] {
                let id = item.id.clone();
                add(app, board, item);
                let answer = "Yes, but only the outside".to_owned();
                let answer = InboxCommand::Answer {
                    board,
                    item: id,
                    answer,
                    by,
                };
                apply(app, answer);
            }
        }
        app.inbox_mut().shows_resolved = true;
    }),
    ("inbox/posts", |app| {
        if let Some(board) = open(app, "Trailhead", PanelTab::Inbox) {
            post_crew(app, board, None);
        }
        app.inbox_mut().shows_posts = true;
    }),
    ("inbox/tray", |app| {
        full(app, PanelTab::Chat);
    }),
    ("inbox/tray-open", |app| {
        full(app, PanelTab::Chat);
        app.inbox_mut().is_open = true;
    }),
];

pub fn apply(app: &AppState, command: impl Into<Command>) {
    if let Some(engine) = app.engine() {
        let _ = engine.apply(command);
    }
}

pub fn item(app: &AppState, n: u8, kind: InboxKind, summary: &str, detail: &str) -> InboxItem {
    let id = InboxItemId::new(format!("ib-00000{n}"));
    let at = app.now() - Span::minutes(i64::from(n) * 7);
    InboxItem::new(id, kind, summary, detail, at)
}

pub fn add(app: &AppState, board: BoardId, item: InboxItem) {
    let item = Box::new(item);
    apply(app, InboxCommand::Add { board, item });
}

/// Opens the captain's panel of the board called `name` on `tab`, with a captain when it has none. No mission stands
/// over the chat or in the inbox.
pub fn open(app: &mut AppState, name: &str, tab: PanelTab) -> Option<BoardId> {
    let view = app.view()?;
    let boards = view.boards();
    let board = boards.iter().find(|board| board.name == name)?;
    if board.captain.is_none() {
        let captain = Box::new(Captain::new("demo-captain", app.now()));
        apply(app, CoordinatorCommand::SetCaptain(board.id, Some(captain)));
    }
    cancel_all(app, board.id);
    app.show_route(Route::Board);
    app.selected = Some(board.id);
    for edit in [PanelEdit::Select(None), PanelEdit::OpenOn(tab)] {
        let board = board.id;
        apply(app, UiCommand::Panel { board, edit });
    }
    Some(board.id)
}

/// A board with a minion, and an item in each state.
pub fn full(app: &mut AppState, tab: PanelTab) -> Option<BoardId> {
    let board = open(app, "Trailhead", tab)?;
    let thread = CoordinatorThread::new("demo-minion", app.now());
    let minion = Some(Box::new(Minion { thread }));
    apply(app, CoordinatorCommand::SetMinion(board, minion));
    let mut ask = item(
        app,
        1,
        InboxKind::Decision,
        "Which map tiles for offline mode?",
        "Both work offline. **Vector** is a third of the size, but needs a new renderer.\n\nThe agent waits with this.",
    );
    let option = |label: &str, detail: &str| InboxOption {
        label: label.to_owned(),
        detail: Some(detail.to_owned()),
    };
    ask.options = vec![
        option("Vector tiles", "A third of the size, and a new renderer"),
        option("Raster tiles", "What the app draws today"),
    ];
    ask.pick = Some(0);
    let told = item(
        app,
        2,
        InboxKind::Fyi,
        "The nightly build is green again",
        "",
    );
    let held = item(app, 3, InboxKind::Decision, "Drop iOS 17?", "");
    let new = item(
        app,
        4,
        InboxKind::Action,
        "Renew the staging certificate",
        "",
    );
    let old = item(app, 5, InboxKind::Decision, "Ship 2.3 on Friday?", "");
    let reviewed = [&ask, &told, &held].map(|item| item.id.clone());
    let (held_id, answered) = (held.id.clone(), old.id.clone());
    for item in [ask, told, held, new, old] {
        add(app, board, item);
    }
    let what = InboxMark::Reviewed;
    let items = reviewed.into_iter().collect();
    apply(app, InboxCommand::Mark { board, items, what });
    let hold = InboxCommand::Hold {
        board,
        item: held_id,
        held: true,
    };
    apply(app, hold);
    let answer = InboxCommand::Answer {
        board,
        item: answered,
        answer: "Yes, after the last review".to_owned(),
        by: Responder::User,
    };
    apply(app, answer);
    Some(board)
}
