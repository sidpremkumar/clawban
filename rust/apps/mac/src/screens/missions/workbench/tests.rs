//! The workbench in the whole app, on the demo's boards. `MissionWorkbenchTests.swift` has its maths in `claw`.

use clawban_domain::mission::phase::MissionPhase;
use clawban_engine::command::{CardCommand, UiCommand};
use rune::Key;

use super::rail::ASKS;
use crate::screens::bridge::tests::{has, settle, tab_reaches_everything};
use crate::screens::captain::subject;
use crate::screens::missions::scenes::{self, PLANNED, PLANNING, in_yard, open};
use crate::screens::missions::tests::{At, NONE, focused, mission, press, rig, was_withheld};
use crate::shell::route::Route;
use crate::shell::state::AppState;
use crate::testing::Rig;

fn bench(set: impl FnOnce(&mut AppState) -> Option<At>) -> (Rig, At) {
    let (mut rig, at) = rig(|app| in_yard(app, set));
    settle(&mut rig);
    assert_eq!(rig.app().main_route(), Some(Route::Yard));
    (rig, at)
}

fn planning() -> (Rig, At) {
    bench(|app| open(app, Some(PLANNING)))
}

fn types(rig: &mut Rig, key: &str) {
    rig.key(Key::Text(key.into()), NONE);
}

/// What the bay says.
fn bay(rig: &Rig) -> String {
    let elements = rig.rt.elements();
    let bay = elements
        .into_iter()
        .find(|e| e.key.as_deref() == Some("mate-bay"));
    bay.and_then(|bay| bay.label).unwrap()
}

/// Lets this many seconds go by.
fn wait(rig: &mut Rig, seconds: f32) {
    for _ in 0..(seconds * 30.0) as u32 {
        rig.rt.frame(1.0 / 30.0);
    }
}

#[test]
fn tab_reaches_every_control() {
    let of = |name: &str| name.starts_with("missions/workbench");
    let mut seen = 0;
    for (name, scene) in scenes::ALL.iter().filter(|(name, _)| of(name)) {
        let mut rig = Rig::new();
        rig.update(|app, _| scene(app));
        settle(&mut rig);
        let visited = tab_reaches_everything(&mut rig);
        for key in ["mission-actions", "yard-close", "workbench-chat"] {
            assert!(visited.iter().any(|at| at == key), "{name}: {key}");
        }
        seen += 1;
    }
    assert_eq!(seen, 6);
}

/// The panel remembers the card whose agent's chat was open, also once that agent is gone.
#[test]
fn an_agent_that_is_gone_leaves_the_workbench_as_it_was() {
    let (mut rig, (board, id)) = planning();
    let is_bench = |rig: &Rig| rig.rt.find("blueprint").is_some();
    assert!(is_bench(&rig));
    let view = rig.app().view().unwrap();
    let can_chat = |c: &&clawban_domain::card::Card| c.agent.as_ref().is_some_and(|a| a.can_chat());
    let card = view.cards_on(board).find(can_chat).unwrap().id;
    drop(view);
    rig.update(|app, tx| {
        app.apply(UiCommand::OpenAgentChat(card), tx);
    });
    settle(&mut rig);
    assert!(!is_bench(&rig));
    rig.update(|app, tx| {
        app.apply(CardCommand::SetAgent(card, None), tx);
    });
    settle(&mut rig);
    let panel = subject::panel(rig.app(), board);
    assert_eq!((panel.agent_card, panel.mission), (Some(card), Some(id)));
    assert!(is_bench(&rig), "the workbench doesn't come back");
}

#[test]
fn it_lays_out_with_its_blueprint_and_what_it_asks() {
    let (rig, _) = planning();
    let elements = rig.rt.elements();
    let rect = |key: &str| {
        let found = elements.iter().find(|e| e.key.as_deref() == Some(key));
        found.unwrap_or_else(|| panic!("no {key}")).rect
    };
    let (left, right) = (rect("blueprint"), rect(ASKS));
    assert!(left[2] > 300.0 && left[3] > 300.0);
    let room = rect(super::BENCH)[2];
    assert!((right[2] - super::rail_width(super::RAIL, room)).abs() < 1.0);
    assert!(left[0] + left[2] <= right[0]);
    for words in ["Phase: Plan", "Offline mode", "2 assumed"] {
        assert!(has(&rig, words), "{words}");
    }
}

#[test]
fn a_number_key_answers_and_the_next_question_is_asked() {
    let (mut rig, at) = bench(scenes::queued);
    assert_eq!(focused(&rig).as_deref(), Some(ASKS));
    // There are three answers, and other keys are no answers.
    types(&mut rig, "4");
    types(&mut rig, "x");
    assert_eq!(mission(&rig, at).questions.len(), 3);

    types(&mut rig, "2");
    let now = mission(&rig, at);
    assert_eq!(now.questions.len(), 2);
    let locked = now.decisions.last().unwrap();
    assert_eq!(locked.number, 2);
    assert!(locked.answer.starts_with("Last write wins"));
    was_withheld(&mut rig, "what you decided for “Offline mode”");

    types(&mut rig, "1");
    let now = mission(&rig, at);
    assert_eq!(
        now.decisions.last().unwrap().question,
        "What happens to a map that is too old?"
    );
}

#[test]
fn a_question_further_back_can_go_first() {
    let (mut rig, at) = bench(scenes::queued);
    let last = mission(&rig, at).questions[2].clone();
    press(&mut rig, &format!("queued-{}", last.id));
    types(&mut rig, "2");
    let now = mission(&rig, at);
    assert_eq!(now.decisions.last().unwrap().question, last.question);
    assert_eq!(now.questions.len(), 2);
}

#[test]
fn numbers_typed_in_the_chat_answer_nothing() {
    let (mut rig, at) = planning();
    press(&mut rig, "workbench-chat");
    settle(&mut rig);
    rig.update(|_, tx| tx.focus("composer", true));
    types(&mut rig, "1");
    assert_eq!(mission(&rig, at).questions.len(), 1);
}

#[test]
fn the_chat_is_folded_while_something_is_asked() {
    let (mut rig, _) = planning();
    assert!(rig.rt.find("composer").is_none());
    press(&mut rig, "workbench-chat");
    settle(&mut rig);
    assert!(rig.rt.find("composer").is_some());
    press(&mut rig, "workbench-chat");
    settle(&mut rig);
    assert!(rig.rt.find("composer").is_none());

    let (rig, _) = bench(scenes::caught_up);
    assert!(rig.rt.find("composer").is_some());
    assert!(has(&rig, "All caught up on decisions"));
}

#[test]
fn the_claw_takes_an_answer_to_the_mate() {
    let (mut rig, _) = planning();
    assert_eq!(bay(&rig), "Mate · D2");
    assert!(rig.rt.find("claw").is_none());
    types(&mut rig, "1");
    assert_eq!(bay(&rig), "Catching D2…");
    assert!(rig.rt.find("claw").is_some());
    wait(&mut rig, 3.0);
    assert_eq!(bay(&rig), "Sent D2 to mate");
    wait(&mut rig, 5.0);
    assert_eq!(bay(&rig), "Mate · ready");
    assert!(rig.rt.find("claw").is_none());
}

#[test]
fn an_approved_plan_is_carried_too() {
    let (mut rig, at) = bench(|app| open(app, Some(PLANNED)));
    assert_eq!(bay(&rig), "Mate · approve");
    press(&mut rig, "approve");
    assert_eq!(mission(&rig, at).phase, MissionPhase::Build);
    assert_eq!(bay(&rig), "Catching Approve…");
    wait(&mut rig, 3.0);
    assert_eq!(bay(&rig), "Plan approved · sent to mate");
    was_withheld(&mut rig, "“Trail sharing” is approved");
}

#[test]
fn another_mission_starts_afresh() {
    let (mut rig, (board, _)) = bench(scenes::queued);
    types(&mut rig, "1");
    let view = rig.app().view().unwrap();
    let mut all = view.missions_on(board).iter();
    let other = all.find(|m| m.title == PLANNED).unwrap().id;
    rig.update(|app, tx| app.switch_mission(board, Some(other), tx));
    settle(&mut rig);
    assert_eq!(bay(&rig), "Mate · approve");
    assert_eq!(focused(&rig).as_deref(), Some(ASKS));
    assert!(has(&rig, "Workbench: Trail sharing"));
}

#[test]
fn both_ways_back_to_the_board() {
    let (mut rig, _) = planning();
    press(&mut rig, "yard-close");
    assert_eq!(rig.app().main_route(), Some(Route::Board));
    let (mut rig, _) = planning();
    rig.key(Key::Escape, NONE);
    assert_eq!(rig.app().main_route(), Some(Route::Board));
}

#[test]
fn the_right_side_stays_between_its_widths() {
    for (wanted, room, width) in [
        (410.0, 1000.0, 410.0),
        (900.0, 2000.0, 560.0),
        (900.0, 1000.0, 480.0),
        (100.0, 1000.0, 330.0),
        (410.0, 400.0, 330.0),
    ] {
        assert_eq!(super::rail_width(wanted, room), width, "{wanted} in {room}");
    }
}
