//! Opening the app at a screen of one's choice, for `scripts/ios-shots.sh` and the goldens.

use clawban_kit::board::Slot;

use crate::app::App;
use crate::state::canvas::{CanvasEvent, CanvasState};
use crate::state::model::Column;
use crate::state::nav::{Place, Thread};

/// Opens `shot`: `mate`, `inbox`, `board`, `mission:<id>` (its chat), `card:<id>`, `canvas`, `switcher` or `settings`,
/// after switching to `board`. What it doesn't know leaves the app at home.
pub fn open(app: &mut App, shot: Option<&str>, board: Option<&str>) {
    if let Some(board) = board {
        app.switch_board(board);
    }
    match shot.unwrap_or_default() {
        "inbox" => app.go(Place::Inbox),
        "board" => app.go(Place::Board),
        "canvas" => app.nav.canvas = true,
        "switcher" => app.open_switcher(),
        "settings" => app.open_settings(),
        other => {
            if let Some(id) = other.strip_prefix("card:") {
                app.open_card(id);
            } else if let Some(id) = other.strip_prefix("mission:") {
                app.open_thread(Thread::Mission(id.to_owned()));
            }
        }
    }
}

type Scene = (&'static str, fn(&mut App));

/// The screens the goldens are of.
pub const SCENES: &[Scene] = &[
    ("home", |_| {}),
    ("home-empty", |app| {
        open(app, Some("mate"), Some("personal"))
    }),
    ("mission", |app| {
        open(app, Some("mission:review-gate"), None);
        app.plan_open = true;
    }),
    ("mission-folded", |app| {
        open(app, Some("mission:review-gate"), None);
    }),
    ("inbox", |app| open(app, Some("inbox"), None)),
    ("inbox-empty", |app| {
        open(app, Some("inbox"), Some("personal"));
    }),
    ("board", |app| open(app, Some("board"), None)),
    ("board-lifted", |app| {
        open(app, Some("board"), None);
        let to = Slot::new(Column::NeedsYou.label(), 1);
        app.board.pose_drag("CLW-212", to, [40.0, 230.0], 3.0);
    }),
    ("board-empty-column", |app| {
        open(app, Some("board"), Some("rex"));
    }),
    ("board-no-cards", |app| {
        open(app, Some("board"), Some("personal"));
    }),
    ("card-question", |app| {
        open(app, Some("card:CLW-212"), None);
    }),
    ("card-review", |app| open(app, Some("card:CLW-208"), None)),
    ("card-quiet", |app| open(app, Some("card:CLW-221"), None)),
    ("canvas-loading", |app| open(app, Some("canvas"), None)),
    ("canvas-failed", |app| {
        open(app, Some("canvas"), None);
        app.canvas_event(CanvasEvent::Appeared);
        if let CanvasState::Loading(attempt) = app.canvas.state {
            let reason = "The page's process stopped.".to_owned();
            app.canvas_event(CanvasEvent::Failed(attempt, reason));
        }
    }),
    ("switcher", |app| open(app, Some("switcher"), None)),
    ("switcher-none", |app| {
        open(app, Some("switcher"), None);
        app.drafts.search = rune::TextEdit::new("zzz");
    }),
    ("settings", |app| open(app, Some("settings"), None)),
    ("rail", |app| app.insets = Some(RAIL)),
    ("rail-card", |app| {
        app.insets = Some(RAIL);
        open(app, Some("card:CLW-208"), None);
    }),
];

/// The safe area of a phone that keeps a column free on the right for the clock.
const RAIL: [f32; 4] = [0.0, 86.0, 20.0, 0.0];
