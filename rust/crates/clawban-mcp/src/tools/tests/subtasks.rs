use clawban_domain::board::column::ColumnRole;
use clawban_domain::ids::{BoardId, CardId};
use clawban_engine::ports::fakes::FakeLookups;

use super::*;

/// A board that has a column for what was canceled as well.
fn board(rig: &Rig) -> BoardId {
    let board = rig.board("Subs");
    let view = rig.engine.view();
    let columns = view.board(board).unwrap().columns.iter();
    let mut columns: Vec<_> = columns
        .map(|c| (Some(c.id), c.name.clone(), c.role))
        .collect();
    columns.push((None, "Canceled".to_owned(), ColumnRole::Canceled));
    rig.run(BoardCommand::SetColumns { board, columns });
    board
}

/// A card for one of the sample's issues.
fn issue(rig: &Rig, identifier: &str) -> CardId {
    let args = json!({"issue": identifier, "board": "Subs"});
    let answer = rig.ok(From::User, "clawban_import_linear_issue", args);
    let id = data(&answer)["card"]["id"].as_str().unwrap().to_owned();
    id.parse().unwrap()
}

fn under(rig: &Rig, card: &str, parent: &str) -> Reply {
    let args = json!({"card": card, "parent": parent});
    rig.call(From::User, "clawban_update_card", args)
}

/// A card under TRL-41, in this column.
fn child(rig: &Rig, board: BoardId, title: &str, column: &str) -> CardId {
    let card = rig.card(board, title, "");
    assert!(!under(rig, title, "TRL-41").is_error);
    let to = json!({"card": title, "column": column});
    rig.ok(From::User, "clawban_update_card", to);
    card
}

#[test]
fn a_board_shows_whose_subtasks_are_whose() {
    let rig = Rig::new();
    let board = board(&rig);
    let parent = issue(&rig, "TRL-41");
    child(&rig, board, "Done kid", "done");
    child(&rig, board, "Todo kid", "to do");
    child(&rig, board, "Dropped", "canceled");
    let shown = data(&rig.ok(From::User, "clawban_get_board", json!({"board": "Subs"})));
    let all = cards(&shown);
    let with = |key: &str, is: &str| *all.iter().find(|c| c[key] == is).unwrap();

    let shown = with("id", &parent.to_string());
    let subtasks = &shown["subtasks"];
    assert_eq!(subtasks["summary"], "2 subtasks · 1 done");
    assert_eq!(subtasks["canceled"], 1);
    let children = subtasks["children"].as_array().unwrap();
    let mut columns: Vec<_> = children
        .iter()
        .map(|c| c["column"].as_str().unwrap())
        .collect();
    columns.sort_unstable();
    assert_eq!(columns, ["Canceled", "Done", "To Do"]);
    let note = subtasks["note"].as_str().unwrap();
    assert!(note.contains("Don't start an agent"), "{note}");
    assert!(shown["parent"].is_null());

    let kid = with("title", "Done kid");
    assert_eq!(kid["parent"]["identifier"], "TRL-41");
    assert_eq!(kid["parent"]["id"], parent.to_string());
    assert_eq!(kid["parent"]["on_board"], true);
    assert!(kid["subtasks"].is_null());
}

#[test]
fn a_parent_that_is_not_on_the_board_is_only_named() {
    let rig = Rig::new();
    let board = board(&rig);
    rig.card(board, "Child", "");
    let answer = under(&rig, "Child", "ENG-77");
    let parent = &data(&answer.text)["parent"];
    assert_eq!(parent, &json!({"on_board": false, "identifier": "ENG-77"}));
    // Only an identifier is kept by name, and a refused change leaves the parent as it was.
    assert!(under(&rig, "Child", "No such card").is_error);
    let same = under(&rig, "Child", "eng-77");
    assert!(same.text.contains("Nothing changed"), "{}", same.text);
}

#[test]
fn the_status_counts_subtasks_and_says_whose_they_are() {
    let rig = Rig::new();
    let board = board(&rig);
    rig.card(board, "Plain", "");
    let status = || {
        let board = json!({"board": "Subs"});
        rig.ok(From::User, "clawban_board_status", board)
    };
    assert!(!status().contains("Subtasks ("));

    issue(&rig, "TRL-41");
    let kid = child(&rig, board, "Kid one", "done");
    child(&rig, board, "Kid two", "done");
    let said = status();
    let line = "TRL-41 Download maps for a region [To Do] — 2 subtasks · all done";
    for part in ["Subtasks (", line, "move it to Done"] {
        assert!(said.contains(part), "{part}: {said}");
    }
    assert_eq!(said.matches(" subtasks · ").count(), 1, "{said}");

    rig.agent(kid, |_| {});
    let said = status();
    assert!(said.contains("Kid one (subtask of TRL-41)"), "{said}");
}

#[test]
fn only_a_parent_with_subtasks_here_refuses_an_agent() {
    let rig = Rig::live(FakeLookups {
        models: vec![],
        ..FakeLookups::sample()
    });
    let board = board(&rig);
    issue(&rig, "TRL-41");
    issue(&rig, "TRL-42");
    let start = |card: &str, parent_ok: bool| {
        let args = json!({"card": card, "project": "trailhead", "parent_ok": parent_ok});
        rig.call(From::User, "clawban_start_agent", args)
    };
    child(&rig, board, "Kid A", "to do");
    child(&rig, board, "Kid B", "to do");
    let refused = start("TRL-41", false);
    let why = "TRL-41 is a parent of \"Kid A\", \"Kid B\": start agents on the subtasks; pass `parent_ok: true`";
    assert!(
        refused.is_error && refused.text.contains(why),
        "{}",
        refused.text
    );
    // The parent anyway, a subtask, and a card that has none here.
    for (card, parent_ok) in [("TRL-41", true), ("Kid A", false), ("TRL-42", false)] {
        let started = start(card, parent_ok);
        assert!(!started.is_error, "{card}: {}", started.text);
    }
}

#[test]
fn a_parent_is_set_once_and_never_in_a_circle() {
    let rig = Rig::new();
    let board = board(&rig);
    let a = rig.card(board, "A", "");
    let b = rig.card(board, "B", "");
    let c = rig.card(board, "C", "");
    let set = under(&rig, "B", "A");
    assert_eq!(data(&set.text)["parent"]["id"], a.to_string());
    let same = under(&rig, "B", &a.to_string());
    assert!(same.text.contains("Nothing changed"), "{}", same.text);
    under(&rig, "C", "B");
    for (card, parent) in [("A", "C"), ("C", "C")] {
        let refused = under(&rig, card, parent);
        assert!(
            refused.is_error && refused.text.contains("under itself"),
            "{}",
            refused.text
        );
    }
    let parent = |card| rig.engine.view().card(card).unwrap().parent_card_id;
    assert_eq!((parent(a), parent(b), parent(c)), (None, Some(a), Some(b)));
    let cleared = under(&rig, "B", "");
    assert!(data(&cleared.text)["parent"].is_null());
    assert_eq!(parent(b), None);
}

#[test]
fn the_parent_of_a_synced_card_is_linears() {
    let rig = Rig::new();
    let new = json!({"name": "Subs", "kind": "linear", "linear_team": "TRL"});
    rig.ok(From::User, "clawban_create_board", new);
    let synced = issue(&rig, "TRL-41");
    let board = rig.engine.view().card(synced).unwrap().board_id;
    rig.card(board, "Local", "");
    let refused = under(&rig, "TRL-41", "Local");
    assert!(refused.is_error);
    let why = "its parent is the issue's parent in Linear";
    assert!(refused.text.contains(why), "{}", refused.text);
    assert_eq!(rig.engine.view().card(synced).unwrap().parent_card_id, None);
    let renamed = json!({"card": "TRL-41", "title": "Renamed"});
    rig.ok(From::User, "clawban_update_card", renamed);
}
