use clawban_domain::agent_runtime::{RuntimeError, RuntimeKind};
use clawban_domain::ids::{BoardId, CardId};
use clawban_engine::command::SettingsCommand;
use clawban_engine::ports::fakes::{FakeLookups, Quiet};

use super::*;
use crate::testing::{in_rex, pane, thread};

/// T3 Code with two projects, whose models can't be read.
fn without_models() -> FakeLookups {
    FakeLookups {
        models: vec![],
        ..FakeLookups::sample()
    }
}

fn is_hands_off(said: &str) -> bool {
    said.contains("hands-off") && said.contains("user handles this card themselves")
}

/// A card with an agent that has finished in T3.
fn done(rig: &Rig) -> (BoardId, CardId) {
    let board = rig.board("Agents");
    let card = rig.card(board, "Ship it", "");
    rig.agent(card, |a| a.status = AgentStatus::Completed);
    (board, card)
}

#[test]
fn an_agent_starts_in_the_project_that_is_asked_for() {
    let rig = Rig::live(without_models());
    let board = rig.board("Trails");
    let card = rig.card(board, "Draw the map", "");
    let start = |args: Value| {
        let mut args = args;
        args["card"] = json!("Draw the map");
        rig.call(From::User, "clawban_start_agent", args)
    };
    let said = start(json!({})).text;
    assert!(said.contains("Pass `project`"), "{said}");
    let said = start(json!({"project": "nope"})).text;
    assert!(said.contains("No T3 Code project"), "{said}");
    let said = start(json!({"project": "trailhead", "provider": "codex"})).text;
    assert_eq!(said, "Pass `model` along with `provider`.");
    let said = start(json!({"project": "trailhead", "model": "big"})).text;
    assert!(said.contains("pass `provider`"), "{said}");
    let view = rig.engine.view();
    assert!(view.card(card).unwrap().t3.is_none(), "nothing was saved");
    assert!(rig.hands.starts.lock().unwrap().is_empty());

    let args = json!({"project": "trailhead", "provider": "codex", "model": "x", "instructions": "Use SVG."});
    let answer = start(args);
    assert!(!answer.is_error, "{}", answer.text);
    assert!(
        answer.text.contains("(thread new-1, model codex/x)"),
        "{}",
        answer.text
    );
    let view = rig.engine.view();
    let project = view.card(card).unwrap().t3.as_ref().unwrap();
    assert_eq!(project.project_id.as_str(), "demo");
    let started = rig.hands.starts.lock().unwrap().clone();
    let [started] = started.as_slice() else {
        panic!("one agent: {started:?}");
    };
    assert_eq!(started.card, Some(card));
    assert!(started.prompt.contains("Use SVG."), "{}", started.prompt);
    let place = format!("{:?}", started.start_in);
    assert!(
        place.contains("\"codex\"") && place.contains("\"x\""),
        "{place}"
    );

    let said = start(json!({})).text;
    assert!(said.contains("Don't start another"), "{said}");
}

#[test]
fn a_blank_model_is_none() {
    let rig = Rig::live(without_models());
    rig.card(rig.board("Trails"), "Draw the map", "");
    let args = json!({"card": "Draw the map", "project": "trailhead", "model": " "});
    let said = rig.ok(From::User, "clawban_start_agent", args);
    assert!(said.contains("(thread new-1)."), "{said}");
}

#[test]
fn a_parents_subtasks_get_the_agents() {
    let rig = Rig::live(without_models());
    let board = rig.board("Trails");
    rig.card(board, "Parent", "");
    rig.card(board, "Child", "");
    let parent = json!({"card": "Child", "parent": "Parent"});
    rig.ok(From::User, "clawban_update_card", parent);
    let start = |more: bool| {
        let args = json!({"card": "Parent", "project": "trailhead", "parent_ok": more});
        rig.call(From::User, "clawban_start_agent", args)
    };
    let refused = start(false);
    assert!(refused.is_error);
    assert!(
        refused
            .text
            .starts_with("\"Parent\" is a parent of \"Child\""),
        "{}",
        refused.text
    );
    let started = start(true);
    assert!(!started.is_error, "{}", started.text);
}

#[test]
fn an_agent_in_rex_starts_with_the_cli_that_is_asked_for() {
    let rig = Rig::live(FakeLookups::sample());
    rig.hands.runs_in_rex();
    let mut rex = rig.engine.settings().rex.clone();
    rex.enabled = true;
    let repo = json!([{"path": "/nowhere/trails", "title": "trails", "defaultBranch": "main", "usesClove": true}]);
    rex.local_repos = serde_json::from_value(repo).unwrap();
    rig.run(SettingsCommand::Rex(Box::new(rex)));
    let board = json!({"name": "Rex", "runtime": "rex", "repo": "/nowhere/trails"});
    rig.ok(From::User, "clawban_create_board", board);
    let cards = json!({"board": "Rex", "cards": [{"title": "One"}, {"title": "Two"}]});
    rig.ok(From::User, "clawban_add_cards", cards);
    let start = |card: &str, cli: Option<&str>| {
        let said = rig.ok(
            From::User,
            "clawban_start_agent",
            json!({"card": card, "cli": cli}),
        );
        assert!(said.starts_with("Started a Rex agent") || said.contains("\nStarted a Rex agent"));
        let started = rig.hands.starts.lock().unwrap().pop().unwrap();
        format!("{:?}", started.start_in)
    };
    assert!(start("One", Some("codex")).contains("Codex"));
    assert!(start("Two", None).contains("Claude"));
}

#[test]
fn an_agent_is_needed_to_talk_to_one() {
    let rig = Rig::new();
    rig.card(rig.board("Agents"), "No agent here", "");
    for tool in ["send_to_agent", "read_agent", "detach_agent"] {
        let args = json!({"card": "No agent here", "message": "hi"});
        let said = rig.refused(From::User, &format!("clawban_{tool}"), args);
        assert!(said.contains("has no agent"), "{tool}: {said}");
    }
}

#[test]
fn a_detached_agent_is_off_the_card_and_goes_on() {
    let rig = Rig::live(FakeLookups::default());
    let (_, card) = done(&rig);
    let said = rig.ok(
        From::User,
        "clawban_detach_agent",
        json!({"card": "Ship it"}),
    );
    assert!(said.contains("The session stays in T3 Code"), "{said}");
    assert_eq!(data(&said)["detached_thread_id"], "t3-card");
    assert!(rig.engine.view().card(card).unwrap().agent.is_none());
    assert!(rig.hands.take_sent().is_empty());
}

#[test]
fn a_dry_run_says_that_the_pane_wasnt_let_go_of() {
    let rig = Rig::dry_run(Quiet::default());
    let board = rig.board("Agents");
    for title in ["In T3", "In a pane"] {
        let card = rig.card(board, title, "");
        rig.agent(card, |a| {
            if title == "In a pane" {
                a.runtime = Some(RuntimeKind::Rex);
                a.rex = Some(pane("block:1"));
            }
        });
        let said = rig.ok(From::User, "clawban_detach_agent", json!({"card": title}));
        assert_eq!(
            said.contains("its pane wasn't let go of"),
            title == "In a pane",
            "{said}"
        );
        assert!(rig.engine.view().card(card).unwrap().agent.is_none());
    }
}

#[test]
fn a_thread_is_settled_once_its_agent_has_finished() {
    let rig = Rig::live(FakeLookups::default());
    let (_, card) = done(&rig);
    let settle = |on: bool| {
        let args = json!({"card": "Ship it", "settled": on});
        rig.call(From::User, "clawban_settle_thread", args)
    };
    let is_settled = || {
        let view = rig.engine.view();
        view.card(card).unwrap().agent.as_ref().unwrap().settled
    };
    let calls = || {
        let mut calls = rig.hands.take();
        calls.retain(|call| call.contains("settle"));
        calls
    };
    rig.agent(card, |_| {});
    let running = settle(true);
    assert!(running.is_error && running.text.contains("still running"));
    assert!(calls().is_empty());

    rig.agent(card, |a| a.status = AgentStatus::Completed);
    let settled = settle(true);
    assert!(!settled.is_error, "{}", settled.text);
    assert!(is_settled());
    assert!(!settle(false).is_error);
    assert!(!is_settled());
    assert_eq!(calls(), ["settle t3-card", "unsettle t3-card"]);

    let why = "No orchestration projection exists".to_owned();
    rig.hands.fail(RuntimeError::Failed(why.clone()));
    let failed = settle(true);
    assert!(
        failed.is_error && failed.text.contains(&why),
        "{}",
        failed.text
    );
    assert!(!is_settled(), "T3 refused");
}

#[test]
fn what_rex_cant_do_is_said_in_a_form_to_act_on() {
    let rig = Rig::live(FakeLookups::default());
    let card = rig.card(rig.board("Agents"), "In a pane", "");
    rig.agent(card, |a| {
        a.runtime = Some(RuntimeKind::Rex);
        a.rex = Some(pane("block:1"));
    });
    for (tool, args) in [
        (
            "clawban_send_to_agent",
            json!({"card": "In a pane", "message": "hi", "deliver": "now"}),
        ),
        (
            "clawban_settle_thread",
            json!({"card": "In a pane", "settled": false}),
        ),
    ] {
        let said = rig.refused(From::User, tool, args);
        assert_eq!(data(&said)["error"], "unsupported_on_rex", "{said}");
    }
    assert!(rig.hands.take_sent().is_empty());
}

#[test]
fn a_hands_off_cards_agent_is_the_users() {
    let rig = Rig::live(FakeLookups::default());
    let (board, card) = done(&rig);
    rig.captain(board, thread("captain"));
    rig.run(CardCommand::SetHandsOff(card, true));
    rig.hands.take();
    for tool in [
        "start_agent",
        "send_to_agent",
        "read_agent",
        "answer_agent",
        "detach_agent",
        "settle_thread",
    ] {
        let args = json!({"card": "Ship it", "message": "hi", "answers": {"a": "b"}});
        let said = rig.refused(From::T3("captain"), &format!("clawban_{tool}"), args);
        assert!(is_hands_off(&said), "{tool}: {said}");
    }
    assert!(rig.hands.take_sent().is_empty());
    assert!(rig.engine.view().card(card).unwrap().agent.is_some());
}

#[test]
fn nothing_starts_or_settles_in_a_dry_run() {
    let rig = Rig::dry_run(Quiet::default());
    let (board, card) = done(&rig);
    let fresh = rig.card(board, "Draw the map", "");
    let args = json!({"card": "Draw the map", "project": "trailhead"});
    let said = rig.ok(From::User, "clawban_start_agent", args);
    assert!(
        said.contains("This is a dry run: an agent would have been started"),
        "{said}"
    );
    assert!(rig.engine.view().card(fresh).unwrap().agent.is_none());

    let args = json!({"card": "Ship it"});
    let said = rig.ok(From::User, "clawban_settle_thread", args);
    assert!(said.contains("This is a dry run"), "{said}");
    assert_eq!(data(&said)["settled"], false);
    let view = rig.engine.view();
    assert!(!view.card(card).unwrap().agent.as_ref().unwrap().settled);
}

#[test]
fn a_thread_becomes_the_captain_by_asking() {
    let rig = Rig::new();
    let board = rig.board("M");
    let set = |from: From<'_>, args: Value| rig.call(from, "clawban_set_mate", args);
    let captain = || {
        let view = rig.engine.view();
        let captain = view.board(board).unwrap().captain.as_ref();
        captain.map(|c| c.thread.thread_id.to_string())
    };
    let nobody = set(From::User, json!({"board": "M"}));
    assert!(nobody.is_error && nobody.text.contains("Pass `thread_id`"));
    let own = set(From::T3("t-9"), json!({"board": "M"}));
    assert!(!own.is_error, "{}", own.text);
    assert_eq!(captain().as_deref(), Some("t-9"));
    assert!(!set(From::User, json!({"board": "M", "clear": true})).is_error);
    assert_eq!(captain(), None);
}

#[test]
fn a_captains_pane_is_let_go_of_with_its_seat() {
    let rig = Rig::live(FakeLookups::default());
    let board = rig.board("M");
    rig.captain(board, in_rex("block:1"));
    let clear = json!({"board": "M", "clear": true});
    rig.ok(From::User, "clawban_set_mate", clear);
    assert!(rig.hands.take().contains(&"retire rex:block:1".to_owned()));

    let rig = Rig::dry_run(Quiet::default());
    let board = rig.board("M");
    rig.captain(board, in_rex("block:1"));
    let said = rig.ok(
        From::User,
        "clawban_set_mate",
        json!({"board": "M", "clear": true}),
    );
    assert!(said.contains("its pane wasn't let go of"), "{said}");
    assert!(rig.engine.view().board(board).unwrap().captain.is_none());
}
