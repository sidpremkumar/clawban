use clawban_domain::card::Card;
use clawban_domain::ids::BoardId;
use clawban_engine::command::SettingsCommand;
use clawban_engine::ports::fakes::FakeLookups;

use super::*;
use crate::testing::thread;

fn only_card(rig: &Rig, board: BoardId) -> Card {
    let view = rig.engine.view();
    let cards: Vec<_> = view.cards_on(board).cloned().collect();
    let [card] = <[Card; 1]>::try_from(cards).unwrap();
    card
}

fn column(rig: &Rig, card: &Card) -> String {
    let view = rig.engine.view();
    let board = view.board(card.board_id).unwrap();
    let mut columns = board.columns.iter();
    columns
        .find(|c| c.id == card.column_id)
        .unwrap()
        .name
        .clone()
}

#[test]
fn an_issue_becomes_a_card_once() {
    let rig = Rig::new();
    let board = rig.board("Plan");
    *rig.window.shown.lock().unwrap() = Some(board);
    let url = "https://linear.app/example/issue/TRL-42/show-the-maps-age";
    let import = |args: Value| rig.call(From::User, "clawban_import_linear_issue", args);
    let answer = import(json!({"issue": url, "column": "review"}));
    assert!(
        answer
            .text
            .contains("Imported TRL-42 to \"Plan\" · In Review."),
        "{}",
        answer.text
    );
    assert!(answer.text.contains("It stays local"));
    assert_eq!(
        data(&answer.text[answer.text.find("\n\n").unwrap()..])["added"],
        true
    );
    let again = import(json!({"issue": "trl-42"}));
    assert!(
        again
            .text
            .contains("TRL-42 is already on \"Plan\"; nothing added."),
        "{}",
        again.text
    );
    only_card(&rig, board);
    for (args, why) in [
        (json!({}), "Missing `issue`."),
        (
            json!({"issue": "that one"}),
            "\"that one\" isn't a Linear issue identifier",
        ),
        (
            json!({"issue": "TRL-41", "column": "nowhere"}),
            "No column \"nowhere\"",
        ),
    ] {
        let answer = import(args);
        assert!(
            answer.is_error && below(&answer.text).starts_with(why),
            "{}",
            answer.text
        );
    }
    assert!(import(json!({"issue": "TRL-999"})).is_error);
}

#[test]
fn a_thread_becomes_a_card_the_user_keeps() {
    let rig = Rig::new();
    let board = rig.board("Plan");
    let link = "https://app.t3.codes/threads/mcp:demo-elevation";
    let import = json!({"thread": link, "board": "plan"});
    let answer = rig.ok(From::User, "clawban_import_t3_thread", import);
    let card = only_card(&rig, board);
    assert_eq!(card.title, "Draw the elevation chart");
    assert_eq!(column(&rig, &card), "In Progress");
    assert!(card.hands_off);
    let agent = card.agent.as_ref().unwrap();
    assert_eq!(agent.thread_id.as_str(), "demo-elevation");
    assert!(!agent.is_clawban_launched_t3());
    let t3 = card.t3.as_ref().unwrap();
    assert_eq!(
        (t3.project_id.as_str(), t3.base_branch.as_str()),
        ("demo", "main")
    );
    assert!(
        answer.contains(&format!("clawban://card/{}", card.id))
            && answer.contains("hands-off card"),
        "{answer}"
    );
    assert_eq!(data(&answer)["thread_id"], "demo-elevation");

    let unknown = json!({"thread": "def-2", "board": "plan", "column": "done"});
    let said = rig.refused(From::User, "clawban_import_t3_thread", unknown);
    assert!(
        said.starts_with("No T3 thread def-2 in any T3 Code project."),
        "{said}"
    );
}

#[test]
fn a_thread_on_a_card_or_a_captain_is_refused_before_t3_is_asked() {
    // Whoever asks T3 here hears that it isn't installed.
    let rig = Rig::beside(FakeLookups::default());
    let board = rig.board("Plan");
    rig.captain(board, thread("mate-1"));
    let card = rig.card(board, "Card", "");
    rig.agent(card, |_| {});
    let import = |args: Value| rig.refused(From::User, "clawban_import_t3_thread", args);
    let said = import(json!({"thread": "mcp:t3-card", "board": "plan"}));
    assert!(said.contains("is already on board \"Plan\""), "{said}");
    let said = import(json!({"thread": "mate-1", "board": "plan"}));
    assert!(
        said.contains("is the captain or minion of board \"Plan\""),
        "{said}"
    );
    assert!(import(json!({"board": "plan"})).starts_with("Missing `thread`."));
    only_card(&rig, board);
}

#[test]
fn a_thread_can_be_left_to_the_captain() {
    let rig = Rig::new();
    let board = rig.board("Misc");
    let import = json!({"thread": "demo-elevation", "board": "Misc", "hands_off": false});
    let answer = rig.ok(From::User, "clawban_import_t3_thread", import);
    assert!(
        answer.contains("managed by the board's captain"),
        "{answer}"
    );
    let card = only_card(&rig, board);
    assert!(!card.hands_off);
    let change = json!({"board": "Misc", "card": card.id.to_string(), "column": "In Review"});
    rig.ok(From::User, "clawban_update_card", change);
}

#[test]
fn a_rex_pane_becomes_a_card_when_rex_is_on() {
    let rig = Rig::new();
    let board = rig.board("Plan");
    let import = |args: Value| {
        let mut args = args;
        args["board"] = json!("Plan");
        rig.call(From::User, "clawban_import_rex_session", args)
    };
    let off = import(json!({"session_id": "session:de30"}));
    assert!(
        off.text.starts_with("Rex runtime is not enabled."),
        "{}",
        off.text
    );

    let mut rex = rig.engine.settings().rex.clone();
    rex.enabled = true;
    rig.run(SettingsCommand::Rex(Box::new(rex)));
    for (args, why) in [
        (json!({}), "Missing `session_id`"),
        (
            json!({"session_id": "session:0"}),
            "Couldn't inspect Rex session session:0",
        ),
        (
            json!({"session_id": "session:de30", "block_id": "block:9"}),
            "Block block:9 was not found",
        ),
        (
            json!({"session_id": "session:de30", "window_id": "window:9"}),
            "Window window:9 was not found",
        ),
        (
            json!({"session_id": "session:de30", "cli": "vim"}),
            "Unknown `cli` \"vim\".",
        ),
    ] {
        let answer = import(args);
        assert!(
            answer.is_error && below(&answer.text).starts_with(why),
            "{}",
            answer.text
        );
    }
    let answer = import(json!({"session_id": "session:de30"}));
    assert!(
        answer
            .text
            .contains("Imported Rex pane block:de30 to \"Plan\""),
        "{}",
        answer.text
    );
    let card = only_card(&rig, board);
    assert_eq!(card.title, "Map tiles");
    let pane = card.agent.unwrap().rex.unwrap();
    assert_eq!(
        (pane.block_id.as_str(), pane.pane_count),
        ("block:de30", Some(2))
    );
}

#[test]
fn a_thread_on_a_linear_board_gets_a_ticket_unless_told_not_to() {
    let rig = Rig::new();
    let new = json!({"name": "Eng", "kind": "linear", "linear_team": "TRL"});
    rig.ok(From::User, "clawban_create_board", new);
    let view = rig.engine.view();
    let board = view.boards().into_iter().find(|b| b.name == "Eng").unwrap();
    let (board, remembered) = (board.id, board.create_ticket_for_sessions);
    let thread = "demo-elevation";
    let import = |ticket: Value| {
        let mut args = json!({"thread": thread, "board": "Eng"});
        if !ticket.is_null() {
            args["create_linear_issue"] = ticket;
        }
        rig.call(From::User, "clawban_import_t3_thread", args)
    };
    assert!(import(json!("no")).is_error);

    let local = import(json!(false));
    assert!(local.text.contains("local-only"), "{}", local.text);
    let shown = data(&local.text);
    assert_eq!(shown["local_only"], true);
    assert!(shown["linear"].is_null());
    let card = only_card(&rig, board);
    assert!(card.local_only);

    rig.run(CardCommand::Delete(card.id));
    let synced = import(Value::Null);
    assert!(!synced.is_error, "{}", synced.text);
    assert_eq!(data(&synced.text)["linear"], "pending sync");
    let now = rig
        .engine
        .view()
        .board(board)
        .unwrap()
        .create_ticket_for_sessions;
    assert_eq!(
        now, remembered,
        "a tool doesn't change what the user chose last"
    );
}

#[test]
fn an_imported_issue_is_shown_and_found_by_its_name() {
    let rig = Rig::new();
    let board = rig.board("Home");
    let link = "https://linear.app/example/issue/trl-42/slug";
    let args = json!({"issue": link, "board": "Home", "column": "in progress"});
    let shown = data(&rig.ok(From::User, "clawban_import_linear_issue", args));
    assert_eq!(shown["added"], true);
    assert_eq!(shown["card"]["imported_from"]["identifier"], "TRL-42");
    assert_eq!(shown["card"]["column"], "In Progress");
    assert!(shown["card"]["linear"].is_null());
    let renamed = json!({"card": "trl-42", "title": "Found"});
    rig.ok(From::User, "clawban_update_card", renamed);
    assert_eq!(only_card(&rig, board).title, "Found");
}
