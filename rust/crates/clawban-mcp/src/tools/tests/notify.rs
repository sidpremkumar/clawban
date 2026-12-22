use clawban_engine::ports::fakes::{FakeLookups, Quiet};
use clawban_engine::ports::{Notification, Target};

use super::*;
use crate::testing::thread;

/// What the tool posted, without what Clawban says by itself.
fn posted(rig: &Rig) -> Vec<Notification> {
    let mut all = rig.notifier.posted();
    all.retain(|n| n.id.starts_with("mate-"));
    all
}

/// The last one, and what the caller hears.
fn notify(rig: &Rig, from: From<'_>, args: Value) -> (Notification, String) {
    let said = rig.ok(from, "clawban_notify_user", args);
    (posted(rig).pop().unwrap(), said)
}

#[test]
fn a_captains_question_opens_its_chat() {
    let rig = Rig::dry_run(Quiet::default());
    let board = rig.board("Plans");
    rig.captain(board, thread("captain"));
    let ask = json!({"message": "Ship the migration first?"});
    let (question, said) = notify(&rig, From::T3("captain"), ask);
    assert_eq!(question.title, "Captain has a question");
    assert_eq!(question.body, "Ship the migration first?");
    assert_eq!(question.target, Some(Target::Board(board)));
    assert!(question.sound);
    assert!(said.contains("AskUserQuestion"), "{said}");

    let update = json!({"message": "Two PRs merged.", "kind": "update"});
    let (update, said) = notify(&rig, From::T3("captain"), update);
    assert!(!update.sound);
    assert!(!said.contains("AskUserQuestion"), "{said}");
}

#[test]
fn a_notification_says_something_of_a_known_kind() {
    let rig = Rig::live(FakeLookups::default());
    for args in [
        json!({"message": "  "}),
        json!({}),
        json!({"message": "hi", "kind": "shout"}),
    ] {
        rig.refused(From::User, "clawban_notify_user", args);
    }
    assert!(posted(&rig).is_empty());
}

#[test]
fn a_mission_mates_question_opens_the_missions_chat() {
    let rig = Rig::live(FakeLookups::default());
    let board = rig.board("Trails");
    let mission = rig.mission(board, "Offline maps");
    rig.captain(board, thread("captain"));
    rig.mate(board, mission, thread("mission-mate"));
    let ask = json!({"message": "Snapshot or stream?"});
    let (question, _) = notify(&rig, From::T3("mission-mate"), ask);
    assert_eq!(question.target, Some(Target::Mission(mission)));
    assert_eq!(question.title, "Mission mate has a question");
}

#[test]
fn a_question_about_a_card_opens_the_chat_and_an_update_the_card() {
    let rig = Rig::live(FakeLookups::default());
    let board = rig.board("Trails");
    rig.captain(board, thread("captain"));
    let card = rig.card(board, "Fix it", "");
    let captain = From::T3("captain");
    let (question, _) = notify(
        &rig,
        captain,
        json!({"message": "Retry?", "card": "Fix it"}),
    );
    assert_eq!(question.target, Some(Target::Board(board)));
    assert_eq!(question.body, "Fix it — Retry?");
    assert_eq!(question.card, Some(card), "it still points at the card");
    let update = json!({"message": "Merged.", "card": "Fix it", "kind": "update"});
    let (update, _) = notify(&rig, captain, update);
    assert_eq!(update.target, Some(Target::Card(card)));
}

#[test]
fn a_minion_tells_the_captain_and_not_the_user() {
    let rig = Rig::live(FakeLookups::default());
    let board = rig.board("Trails");
    rig.captain(board, thread("captain"));
    rig.minion(board, thread("minion"));
    let done = json!({"message": "Done"});
    let said = rig.refused(From::T3("minion"), "clawban_notify_user", done.clone());
    assert!(said.contains("clawban_tell_mate"), "{said}");
    assert!(posted(&rig).is_empty());
    notify(&rig, From::T3("captain"), done);
}
