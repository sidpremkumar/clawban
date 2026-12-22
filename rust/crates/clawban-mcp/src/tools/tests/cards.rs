use clawban_domain::card::Priority;
use clawban_domain::ids::{BoardId, CardId};
use clawban_engine::command::BoardCommand;

use clawban_domain::board::column::ColumnRole;

use super::*;

#[test]
fn cards_are_added_all_or_none() {
    let rig = Rig::new();
    let board = rig.board("MCP Plan");
    let answer = rig.ok(
        From::User,
        "clawban_add_cards",
        json!({"board": "mcp plan", "cards": [
            {"title": "Design schema", "notes": "Tables and indexes", "priority": "high"},
            {"title": "Write API", "column": "in progress", "labels": ["blocked"], "due_date": "2020-01-02"},
        ]}),
    );
    assert!(
        answer.starts_with("Added 2 card(s) to \"MCP Plan\"."),
        "{answer}"
    );
    assert!(answer.contains("too thin to hand to an agent: \"Design schema\", \"Write API\"."));
    let shown = data(&rig.ok(
        From::User,
        "clawban_get_board",
        json!({"board": board.to_string()}),
    ));
    let all = cards(&shown);
    let named = |title: &str| *all.iter().find(|c| c["title"] == title).unwrap();
    let (schema, api) = (named("Design schema"), named("Write API"));
    assert_eq!(
        (&schema["priority"], &schema["column"]),
        (&json!("high"), &json!("To Do"))
    );
    assert_eq!(
        (&api["labels"], &api["column"]),
        (&json!(["blocked"]), &json!("In Progress"))
    );
    assert_eq!(api["due_date"], "2020-01-02");

    let many = vec![json!({"title": "x"}); 51];
    for (cards, why) in [
        (
            json!([{"title": "ok"}, {"title": "x", "priority": "huge"}]),
            "Card 2 (\"x\"): Unknown priority \"huge\".",
        ),
        (
            json!([{"title": "ok"}, {"title": " "}]),
            "Card 2 has no title.",
        ),
        (
            json!([{"title": "x", "column": "nowhere"}]),
            "Card 1 (\"x\"): No column",
        ),
        (
            json!([{"title": "x", "due_date": "2020-02-30"}]),
            "Card 1 (\"x\"): due_date \"2020-02-30\" isn't",
        ),
        (json!([]), "`cards` must be a non-empty array"),
        (json!(many), "At most 50 cards per call (got 51)."),
    ] {
        let said = rig.refused(
            From::User,
            "clawban_add_cards",
            json!({"board": "MCP Plan", "cards": cards}),
        );
        assert!(said.starts_with(why), "{said}");
    }
    assert_eq!(rig.engine.view().cards_on(board).count(), 2);
}

#[test]
fn a_whole_brief_is_not_called_thin() {
    let rig = Rig::new();
    rig.board("Plan");
    let notes = format!(
        "Goal: {}\nDone when:\n- [ ] it works",
        "all of it ".repeat(30)
    );
    let answer = rig.ok(
        From::User,
        "clawban_add_cards",
        json!({"board": "Plan", "cards": [{"title": "Whole", "notes": notes}]}),
    );
    assert!(!answer.contains("too thin"), "{answer}");
}

/// A card for Linear's issue TRL-41.
fn issue_card(rig: &Rig, board: BoardId) -> CardId {
    let import = json!({"issue": "trl-41", "board": board.to_string()});
    rig.ok(From::User, "clawban_import_linear_issue", import);
    let view = rig.engine.view();
    let mut cards = view.cards_on(board);
    cards.find(|c| c.linear_issue().is_some()).unwrap().id
}

#[test]
fn a_card_is_changed_by_its_issues_name() {
    let rig = Rig::new();
    let board = rig.board("Lookup");
    let card = issue_card(&rig, board);
    let change = json!({"card": "trl-41", "column": "review", "priority": 1});
    let answer = rig.ok(From::User, "clawban_update_card", change);
    assert!(answer.contains("priority, column → In Review."), "{answer}");
    let view = rig.engine.view();
    let now = view.card(card).unwrap();
    assert_eq!(now.priority, Priority::Urgent);
    let review = view.board(board).unwrap().column_for(ColumnRole::Review);
    assert_eq!(now.column_id, review.unwrap().id);
    for wrong in [json!(true), json!(5), json!("huge")] {
        let change = json!({"card": "trl-41", "priority": wrong});
        rig.refused(From::User, "clawban_update_card", change);
    }
    let nothing = rig.ok(
        From::User,
        "clawban_update_card",
        json!({"card": "trl-41", "title": now.title}),
    );
    assert!(nothing.contains("\nNothing changed on \""), "{nothing}");
}

#[test]
fn an_agents_move_leaves_auto_move_alone_and_goes_to_the_top() {
    let rig = Rig::new();
    let board = rig.board("Work");
    let (old, card) = (rig.card(board, "Old", ""), rig.card(board, "CI speed", ""));
    rig.agent(card, |a| a.status = AgentStatus::Completed);
    let update = |id: CardId, args: Value| {
        let mut args = args;
        args["card"] = json!(id.to_string());
        data(&rig.ok(From::User, "clawban_update_card", args))
    };
    let own = || rig.engine.view().card(card).unwrap().moves_with_agent;
    update(old, json!({"column": "In Review"}));
    update(card, json!({"column": "Done"}));
    let moved = update(card, json!({"column": "In Review"}));
    assert_eq!((moved["auto_move"].clone(), own()), (json!(true), true));
    let view = rig.engine.view();
    let review = view.board(board).unwrap().column_for(ColumnRole::Review);
    let review = review.unwrap().id;
    let titles = view.cards_on(board).filter(|c| c.column_id == review);
    let mut titles: Vec<_> = titles.map(|c| (c.sort_order, c.title.as_str())).collect();
    titles.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    assert_eq!(
        titles.iter().map(|t| t.1).collect::<Vec<_>>(),
        ["CI speed", "Old"]
    );

    let off = update(card, json!({"auto_move": false}));
    assert_eq!((off["auto_move"].clone(), own()), (json!(false), false));
    update(card, json!({"auto_move": true}));
    assert!(own());
}

#[test]
fn an_issue_on_two_boards_means_the_card_on_the_live_one() {
    let rig = Rig::new();
    let (old, today) = (rig.board("Due Fri"), rig.board("Due Wed"));
    let new_card = issue_card(&rig, today);
    let old_card = issue_card(&rig, old);
    rig.run(BoardCommand::SetCompleted(old, true));
    let open = |args: Value| rig.ok(From::User, "clawban_open", args);
    assert!(open(json!({"card": "TRL-41"})).contains(&new_card.to_string()));
    let on_old = open(json!({"card": "TRL-41", "board": "Due Fri"}));
    assert!(
        on_old.contains(&old_card.to_string()),
        "a named board still wins"
    );
}

#[test]
fn a_hands_off_card_is_left_alone() {
    let rig = Rig::new();
    let board = rig.board("Hands");
    let card = rig.card(board, "Mine", "");
    rig.agent(card, |a| {
        a.pull_requests = vec![PullRequestRef {
            number: 7,
            url: "https://github.com/acme/trails/pull/7".into(),
            state: None,
            repository: None,
        }];
    });
    rig.captain(board, crate::testing::thread("captain"));
    rig.run(CardCommand::SetHandsOff(card, true));
    for (tool, args) in [
        (
            "clawban_update_card",
            json!({"card": "Mine", "title": "Changed"}),
        ),
        ("clawban_watch_pr", json!({"pr": "acme/trails#7"})),
    ] {
        let said = rig.refused(From::T3("captain"), tool, args);
        assert!(
            said.contains("hands-off") && said.contains("user handles this card themselves"),
            "{said}"
        );
    }
    let view = rig.engine.view();
    assert_eq!(view.card(card).unwrap().title, "Mine");
    assert!(view.board(board).unwrap().watched_prs.is_empty());
    let can_set = |tool: &&crate::tools::Entry| tool.schema.contains("\"hands_off\"");
    let setters: Vec<_> = ALL.iter().filter(can_set).map(|t| t.name).collect();
    assert_eq!(setters, ["clawban_import_t3_thread"]);
}

#[test]
fn a_parent_is_set_by_title_or_kept_by_name_and_cleared() {
    let rig = Rig::new();
    let board = rig.board("Trips");
    let (parent, child) = (rig.card(board, "Parent", ""), rig.card(board, "Child", ""));
    let set = |to: &str| {
        rig.ok(
            From::User,
            "clawban_update_card",
            json!({"card": "Child", "parent": to}),
        )
    };
    let now = || {
        let view = rig.engine.view();
        let card = view.card(child).unwrap();
        (card.parent_card_id, card.parent_identifier.clone())
    };
    set("parent");
    assert_eq!(now(), (Some(parent), None));
    set("abc-9");
    assert_eq!(now(), (None, Some("ABC-9".to_owned())));
    set("https://linear.app/example/issue/abc_d-10/a-title");
    assert_eq!(now(), (None, Some("ABC_D-10".to_owned())));
    set("");
    assert_eq!(now(), (None, None));
    let own = json!({"card": "Child", "parent": "Child"});
    rig.refused(From::User, "clawban_update_card", own);
}
