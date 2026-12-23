use clawban_domain::board::tidy::THRESHOLD;
use clawban_domain::ids::{BoardId, MissionId};
use clawban_domain::mission::MissionEvent;
use clawban_engine::command::{MissionCommand, Observed};

use super::*;
use crate::testing::thread;

const CAPTAIN: From<'_> = From::T3("captain");
const MATE: From<'_> = From::T3("mission-mate");

struct Set {
    rig: Rig,
    board: BoardId,
    mission: MissionId,
}

/// A board with a captain, a minion and a mission that has its own mate.
fn set() -> Set {
    let rig = Rig::new();
    let board = rig.board("Trailhead");
    rig.captain(board, thread("captain"));
    rig.minion(board, thread("minion"));
    let mission = rig.mission(board, "Saved trails work offline");
    rig.mate(board, mission, thread("mission-mate"));
    Set {
        rig,
        board,
        mission,
    }
}

impl Set {
    /// Publishes a canvas and returns its id.
    #[track_caller]
    fn publish(&self, from: From<'_>, title: &str, more: Value) -> String {
        let mut args =
            json!({"title": title, "description": "x", "html": format!("<p>{title}</p>")});
        let more = more.as_object().unwrap().clone();
        args.as_object_mut().unwrap().extend(more);
        id_in(&self.rig.ok(from, "clawban_canvas_publish", args))
    }

    fn ids(&self) -> Vec<String> {
        let view = self.rig.engine.view();
        let canvases = view.board(self.board).unwrap().canvases.iter();
        canvases.map(|c| c.id.to_string()).collect()
    }

    fn delete(&self, from: From<'_>, args: Value) -> Reply {
        self.rig.call(from, "clawban_canvas_delete", args)
    }
}

/// The chat finds the canvas from this line.
#[track_caller]
fn id_in(answer: &str) -> String {
    let (_, id) = answer.split_once("Canvas id: ").unwrap();
    let end = id.find(|c: char| !c.is_alphanumeric() && c != '-');
    id[..end.unwrap_or(id.len())].to_owned()
}

#[test]
fn a_captain_publishes_reads_lists_and_deletes_a_canvas() {
    let set = set();
    let id = set.publish(CAPTAIN, "Status", json!({"html": "<h1>Hi</h1>"}));
    let page = set.rig.ok(CAPTAIN, "clawban_canvas_get", json!({}));
    assert!(page.contains("<h1>Hi</h1>"), "{page}");
    let link = format!("clawban://canvas/{}/{id}", set.board);
    assert!(
        clawban_domain::board::link::parse_canvas_link(&link).is_some(),
        "{link}"
    );
    // The link alone is enough.
    let page = set
        .rig
        .ok(From::User, "clawban_canvas_get", json!({"id": link}));
    assert!(page.contains("<h1>Hi</h1>"), "{page}");
    let list = set.rig.ok(CAPTAIN, "clawban_canvas_list", json!({}));
    assert!(list.contains("Status"));
    assert!(!set.delete(CAPTAIN, json!({"id": id})).is_error);
    let said = set.rig.refused(CAPTAIN, "clawban_canvas_get", json!({}));
    assert!(said.contains("has no canvas yet"), "{said}");
    // The minion draws too.
    set.publish(From::T3("minion"), "Status", json!({}));
    assert_eq!(set.ids().len(), 1);
}

#[test]
fn a_canvas_keeps_what_it_is_for_and_that_it_is_a_favorite() {
    let set = set();
    let more = json!({"description": "Plan and status of the move", "favorite": true});
    let id = set.publish(CAPTAIN, "Status", more);
    let again = json!({"id": id, "html": "<h1>Two</h1>"});
    let answer = set.rig.ok(CAPTAIN, "clawban_canvas_publish", again);
    assert!(!answer.contains("no description"), "{answer}");
    let view = set.rig.engine.view();
    let canvas = &view.board(set.board).unwrap().canvases[0];
    assert_eq!(
        canvas.summary.as_deref(),
        Some("Plan and status of the move")
    );
    assert_eq!((canvas.favorite, canvas.version), (true, 2));

    let bare = json!({"html": "x", "title": "Other"});
    let answer = set.rig.ok(CAPTAIN, "clawban_canvas_publish", bare);
    assert!(answer.contains("no description"), "{answer}");
    let list = set.rig.ok(CAPTAIN, "clawban_canvas_list", json!({}));
    assert!(below(&list).starts_with("★ Status"), "{list}");
    let rows = &data(&list)["canvases"];
    assert_eq!(
        (&rows[0]["title"], &rows[1]["title"]),
        (&json!("Status"), &json!("Other"))
    );
    assert_eq!(rows[0]["favorite"], true);
    let got = set.rig.ok(CAPTAIN, "clawban_canvas_get", json!({"id": id}));
    assert!(got.contains("Plan and status of the move"));
}

#[test]
fn a_sketch_is_drawn_and_redrawn_as_one_canvas() {
    let set = set();
    let blocks = json!([{"type": "note", "text": "Hello"}]);
    let first = json!({"title": "Plan", "blocks": blocks, "description": "The whole plan", "favorite": "true"});
    let answer = set.rig.ok(CAPTAIN, "clawban_sketch", first);
    assert!(
        answer.ends_with(crate::tools::sketch::AFTER_DRAWING),
        "{answer}"
    );
    let redraw = json!({"id": id_in(&answer), "blocks": blocks});
    set.rig.ok(CAPTAIN, "clawban_sketch", redraw);
    let view = set.rig.engine.view();
    let [canvas] = view.board(set.board).unwrap().canvases.as_slice() else {
        panic!("one canvas");
    };
    assert_eq!(canvas.summary.as_deref(), Some("The whole plan"));
    assert_eq!((canvas.favorite, canvas.version), (true, 2));
}

#[test]
fn a_canvas_published_for_a_mission_becomes_its_canvas() {
    let set = set();
    let more = json!({"mission": "saved trails work offline"});
    let id = set.publish(CAPTAIN, "Offline plan", more);
    let of = || {
        let view = set.rig.engine.view();
        view.mission(set.mission).unwrap().1.canvas_id.clone()
    };
    assert_eq!(of().unwrap().as_str(), id);
    let args = json!({"title": "x", "description": "x", "html": "<p>x</p>", "mission": "nope"});
    let answer = set.rig.ok(CAPTAIN, "clawban_canvas_publish", args);
    assert!(answer.contains("No mission \"nope\""), "{answer}");
    assert_eq!(of().unwrap().as_str(), id);
    let shown = set.rig.ok(CAPTAIN, "clawban_update_mission", json!({}));
    assert_eq!(data(&shown)["canvas"], id);
}

#[test]
fn another_boards_canvas_is_never_written_over() {
    let set = set();
    let id = set.publish(CAPTAIN, "Status", json!({}));
    let other = set.rig.board("Other");
    set.rig.captain(other, thread("other"));
    let from = From::T3("other");
    for id in [id.clone(), id.to_uppercase()] {
        let args = json!({"id": id, "html": "<p>mine</p>"});
        let said = set.rig.refused(from, "clawban_canvas_publish", args);
        assert!(
            said.starts_with("Another canvas already has the id"),
            "{said}"
        );
    }
    let page = set.rig.ok(CAPTAIN, "clawban_canvas_get", json!({"id": id}));
    assert!(page.contains("<p>Status</p>"), "{page}");
}

#[test]
fn a_canvass_queries_are_checked_before_it_is_published() {
    let set = set();
    let publish = |queries: Value| {
        let args = json!({"html": "x", "data": queries});
        set.rig.refused(CAPTAIN, "clawban_canvas_publish", args)
    };
    let both = json!({"q": {"datasource": "mimir", "expr": "up", "sql": "select 1"}});
    assert!(publish(both).contains("needs exactly one of"));
    assert!(publish(json!({"q": {"datasource": "mimir"}})).contains("needs exactly one of"));
    assert!(publish(json!({"q": {"expr": "up"}})).contains("needs a `datasource`"));
    let named = json!({"a b": {"datasource": "mimir", "expr": "up"}});
    assert!(publish(named).contains("Query name \"a b\""));
    let many: serde_json::Map<_, _> = (0..21)
        .map(|n| (format!("q{n}"), json!({"datasource": "m", "expr": "up"})))
        .collect();
    assert!(publish(Value::Object(many)).contains("at most 20"));
    assert!(set.ids().is_empty());
}

#[test]
fn a_captain_deletes_several_and_hears_what_was_kept() {
    let set = set();
    let main = set.publish(CAPTAIN, "Status", json!({"favorite": true}));
    let (a, b) = (
        set.publish(CAPTAIN, "Sketch A", json!({})),
        set.publish(CAPTAIN, "Sketch B", json!({})),
    );
    let nothing = set.delete(CAPTAIN, json!({"id": main}));
    assert!(
        nothing.is_error && nothing.text.starts_with("Deleted nothing."),
        "{}",
        nothing.text
    );
    assert!(set.delete(CAPTAIN, json!({})).is_error);
    let gone = set.delete(CAPTAIN, json!({"ids": [a, b, main, "nope"]}));
    assert!(!gone.is_error, "{}", gone.text);
    assert_eq!(set.ids(), std::slice::from_ref(&main));
    for part in ["Deleted 2 canvases", "favorite", "nope: no such canvas"] {
        assert!(gone.text.contains(part), "{}", gone.text);
    }
    assert!(
        set.rig
            .engine
            .files()
            .canvas_page(&a.as_str().into())
            .is_err()
    );
    let all = json!({"id": main, "include_favorites": true});
    assert!(!set.delete(CAPTAIN, all).is_error);
    assert!(set.ids().is_empty());
}

#[test]
fn a_mission_mate_tidies_only_its_missions_canvases() {
    let set = set();
    let boards = set.publish(CAPTAIN, "Board sketch", json!({}));
    let own = json!({"mission": set.mission.to_string()});
    let plan = set.publish(MATE, "Plan", own);
    let draft = set.publish(MATE, "Draft", json!({}));
    let gone = set.delete(MATE, json!({"ids": [boards, plan, draft]}));
    assert!(!gone.is_error, "{}", gone.text);
    assert_eq!(set.ids(), [boards, plan]);
    assert!(
        gone.text.contains("the board's, not your mission's"),
        "{}",
        gone.text
    );
    assert!(gone.text.contains("still open"), "{}", gone.text);
}

#[test]
fn a_captain_leaves_a_missions_canvases_alone_until_it_is_over() {
    let set = set();
    let own = json!({"mission": set.mission.to_string()});
    let plan = set.publish(MATE, "Plan", own);
    let draft = set.publish(MATE, "Draft", json!({}));
    assert!(set.delete(CAPTAIN, json!({"ids": [plan, draft]})).is_error);
    set.rig.run(MissionCommand::Step {
        board: set.board,
        mission: set.mission,
        event: Box::new(MissionEvent::Cancelled),
        seen: Box::new(Observed::default()),
    });
    let gone = set.delete(CAPTAIN, json!({"ids": [plan, draft]}));
    assert!(!gone.is_error, "{}", gone.text);
    assert!(set.ids().is_empty());
}

#[test]
fn a_pile_of_canvases_is_to_be_tidied() {
    let set = set();
    set.publish(CAPTAIN, "Status", json!({"favorite": true}));
    let ids: Vec<_> = (1..THRESHOLD)
        .map(|n| set.publish(CAPTAIN, &format!("Sketch {n}"), json!({})))
        .collect();
    // Drawing one again doesn't grow the pile.
    let again = json!({"id": ids[0], "html": "<p>again</p>"});
    let answer = set.rig.ok(CAPTAIN, "clawban_canvas_publish", again);
    assert!(!answer.contains("Tidy up"), "{answer}");
    let more = json!({"title": "One more", "description": "x", "html": "x"});
    let answer = set.rig.ok(CAPTAIN, "clawban_canvas_publish", more);
    assert!(
        answer.contains("Tidy up") && answer.contains("clawban_canvas_delete {ids"),
        "{answer}"
    );
    assert!(
        !answer.contains("Status —") && !answer.contains("One more —"),
        "{answer}"
    );
    let list = set.rig.ok(CAPTAIN, "clawban_canvas_list", json!({}));
    assert!(
        list.contains("updated") && list.contains("Tidy up"),
        "{list}"
    );
}

#[test]
fn a_studio_canvas_is_linked_shown_and_unlinked() {
    let rig = Rig::new();
    let board = rig.board("Triage");
    let call = |tool: &str, args: Value| rig.call(From::User, tool, args);
    let none = call("clawban_get_canvases", json!({"board": "Triage"}));
    assert_eq!(data(&none.text)["canvases"], json!([]));
    let link = "https://studio.vitalize.build/c/zz9";
    let args = json!({"board": "Triage", "canvas": link, "title": "Backlog"});
    let linked = call("clawban_link_canvas", args);
    assert!(
        linked
            .text
            .starts_with("Linked canvas \"Backlog\" to \"Triage\".")
    );
    let shown = linked.text.rfind("\n\n").unwrap();
    assert_eq!(data(&linked.text[shown..])["canvases"][0]["link"], link);
    let info = call("clawban_get_board", json!({"board": "Triage"}));
    assert!(info.text.contains(link), "{}", info.text);
    assert!(
        call(
            "clawban_link_canvas",
            json!({"board": "Triage", "canvas": "no good"})
        )
        .is_error
    );
    let unlink = json!({"board": "Triage", "canvas": "zz9"});
    assert!(!call("clawban_unlink_canvas", unlink.clone()).is_error);
    assert!(
        rig.engine
            .view()
            .board(board)
            .unwrap()
            .linked_canvases
            .is_empty()
    );
    assert!(call("clawban_unlink_canvas", unlink).is_error);
}

#[test]
fn a_card_agents_canvas_goes_to_its_own_board() {
    let rig = Rig::new();
    let board = rig.board("Mine");
    rig.board("Other");
    let card = rig.card(board, "C", "");
    rig.agent(card, |agent| agent.thread_id = "thread-1".into());
    rig.ok(
        From::T3("thread-1"),
        "clawban_link_canvas",
        json!({"canvas": "abc"}),
    );
    let view = rig.engine.view();
    assert_eq!(
        view.board(board).unwrap().linked_canvases[0].id.as_str(),
        "abc"
    );
    rig.refused(From::User, "clawban_get_canvases", json!({}));
}
