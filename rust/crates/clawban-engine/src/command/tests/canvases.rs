use std::collections::BTreeMap;

use clawban_domain::board::canvas::{Canvas, CanvasQuery};
use clawban_domain::ids::{BoardId, CanvasId};
use clawban_domain::time::Span;

use crate::command::{CanvasCommand, CanvasDraft, CommandError, HTML_LIMIT, Made};
use crate::events::Change;
use crate::testing::Rig;

fn page(title: &str, html: &str) -> CanvasDraft {
    CanvasDraft {
        title: Some(title.to_owned()),
        html: html.to_owned(),
        ..CanvasDraft::default()
    }
}

fn send(rig: &Rig, board: BoardId, canvas: CanvasDraft) -> Canvas {
    let canvas = Box::new(canvas);
    match rig.run(CanvasCommand::Publish { board, canvas }).made {
        Made::Canvas(canvas) => *canvas,
        other => panic!("{other:?}"),
    }
}

pub(super) fn publish(rig: &Rig, board: BoardId, title: &str) -> Canvas {
    send(rig, board, page(title, "<h1>Hi</h1>"))
}

#[test]
fn description_and_favorite_are_kept_when_left_out_and_survive_a_reload() {
    let rig = Rig::new();
    let board = rig.personal("Plans");
    let first = CanvasDraft {
        summary: Some("  Plan\nand status  ".to_owned()),
        favorite: Some(true),
        ..page("Status", "x")
    };
    let canvas = send(&rig, board, first);
    assert_eq!(canvas.summary.as_deref(), Some("Plan and status"));
    assert!(canvas.favorite);
    let again = |html: &str| CanvasDraft {
        id: Some(canvas.id.to_string()),
        title: None,
        ..page("", html)
    };
    rig.fakes.clock.advance(Span::minutes(1));
    let kept = send(&rig, board, again("y"));
    assert_eq!((kept.title.as_str(), kept.version), ("Status", 2));
    assert_eq!(
        (kept.summary, kept.favorite),
        (canvas.summary.clone(), true)
    );
    assert!(kept.updated_at > canvas.updated_at);
    let cleared = CanvasDraft {
        summary: Some(String::new()),
        favorite: Some(false),
        ..again("z")
    };
    let cleared = send(&rig, board, cleared);
    assert_eq!((cleared.summary, cleared.favorite), (None, false));
    rig.run(CanvasCommand::SetFavorite {
        board,
        canvas: canvas.id.clone(),
        favorite: true,
    });
    let rig = rig.reopened();
    let saved = &rig.board(board).canvases[0];
    assert_eq!(
        (saved.favorite, saved.version),
        (true, cleared.version),
        "no new version"
    );
    assert_eq!(rig.engine.files().canvas_page(&canvas.id).unwrap(), "z");
}

#[test]
fn a_canvas_takes_a_proper_id_a_mission_and_queries() {
    let rig = Rig::new();
    let board = rig.personal("Plans");
    let mission = rig.propose(board, "Offline mode");
    let query = CanvasQuery {
        datasource: "prom".to_owned(),
        expr: Some("up".to_owned()),
        sql: None,
        legend: None,
    };
    let queries: BTreeMap<_, _> = [("up".to_owned(), query)].into();
    let draft = CanvasDraft {
        id: Some("plan-1".to_owned()),
        mission: Some(mission),
        queries: queries.clone(),
        ..page(" ", "x")
    };
    let canvas = send(&rig, board, draft);
    assert_eq!(
        (canvas.id.as_str(), canvas.title.as_str()),
        ("plan-1", "Canvas")
    );
    assert_eq!(
        (canvas.mission_id, canvas.queries),
        (Some(mission), queries)
    );
    // The next version has the data it says it has, and still belongs to the mission.
    let next = CanvasDraft {
        id: Some("plan-1".to_owned()),
        ..page("Plan", "y")
    };
    let next = send(&rig, board, next);
    assert_eq!((next.mission_id, next.queries.len()), (Some(mission), 0));
    let set = |canvas: Option<CanvasId>| CanvasCommand::SetMissionCanvas {
        board,
        mission,
        canvas,
    };
    let told = rig.run(set(Some(next.id.clone())));
    assert_eq!(told.changes, [Change::MissionsChanged(board)]);
    assert_eq!(rig.mission(mission).canvas_id, Some(next.id.clone()));
    // Deleting it, the mission no longer points at it, and its page is gone.
    let canvas = next.id;
    rig.run(CanvasCommand::Delete {
        board,
        canvas: canvas.clone(),
    });
    assert_eq!(rig.mission(mission).canvas_id, None);
    rig.engine.files().canvas_page(&canvas).unwrap_err();
    let refused = rig.refuse(CanvasCommand::Delete { board, canvas });
    assert!(matches!(refused, CommandError::CanvasGone));
}

#[test]
fn a_bad_id_and_a_huge_page_are_refused() {
    let rig = Rig::new();
    let board = rig.personal("Plans");
    let refused = |canvas| {
        let canvas = Box::new(canvas);
        rig.refuse(CanvasCommand::Publish { board, canvas })
    };
    let escape = CanvasDraft {
        id: Some("../../settings".to_owned()),
        ..page("x", "x")
    };
    assert!(matches!(refused(escape), CommandError::BadCanvasId));
    let huge = page("x", &"x".repeat(HTML_LIMIT + 1));
    assert!(matches!(refused(huge), CommandError::CanvasTooLarge));
}

#[test]
fn no_canvas_takes_the_page_of_another() {
    let rig = Rig::new();
    let (one, two) = (rig.personal("One"), rig.personal("Two"));
    let named = |id: &str, html: &str| CanvasDraft {
        id: Some(id.to_owned()),
        ..page("Plan", html)
    };
    let first = send(&rig, one, named("plan", "first"));
    for (board, id) in [(two, "plan"), (two, "PLAN"), (one, "Plan")] {
        let canvas = Box::new(named(id, "other"));
        let refused = rig.refuse(CanvasCommand::Publish { board, canvas });
        assert!(matches!(refused, CommandError::CanvasIdTaken(taken) if taken == id));
    }
    let files = rig.engine.files();
    assert_eq!(files.canvas_page(&first.id).unwrap(), "first");
    assert_eq!(send(&rig, one, named("plan", "second")).version, 2);
}

#[test]
fn a_studio_page_is_linked_once() {
    let rig = Rig::new();
    let board = rig.personal("B");
    let link = |id: &str, title: Option<&str>| {
        rig.run(CanvasCommand::Link {
            board,
            canvas: id.into(),
            title: title.map(str::to_owned),
        });
    };
    link("c1", None);
    assert_eq!(rig.board(board).linked_canvases[0].title, "Canvas");
    link("c1", Some("Tracker"));
    link("c1", None);
    link("c2", Some("Other"));
    let linked = rig.board(board).linked_canvases;
    let linked: Vec<_> = linked
        .iter()
        .map(|c| (c.id.as_str(), c.title.as_str()))
        .collect();
    assert_eq!(linked, [("c1", "Tracker"), ("c2", "Other")]);
    assert!(rig.board(board).canvas_section().contains("/c/c1"));
    for id in ["c1", "c2"] {
        rig.run(CanvasCommand::Unlink {
            board,
            canvas: id.into(),
        });
    }
    assert_eq!(rig.board(board).linked_canvases, []);
    assert_eq!(rig.board(board).canvas_section(), "");
}
