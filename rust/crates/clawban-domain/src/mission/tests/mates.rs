//! From `MissionMateTests`: the mission's own mate, the message board, and who hears about a mission.

use super::super::checks::RunBy;
use super::super::phase::MissionAutonomy;
use super::super::plan::{MissionStage, StageId};
use super::super::review::ReviewDraft;
use super::super::step::MissionEvent;
use super::super::{Mission, MissionPhase, mates};
use super::world::{To, World, has, mission_in, report};
use crate::board::mission_facts::MissionFacts;
use crate::board::{Board, fixtures};
use crate::coordinator::updates::{self, Role};
use crate::coordinator::{CrewMember, CrewMessage, MissionMate};
use crate::ids::{MessageId, ThreadId};

fn with_mate(title: &str, thread: &str) -> Mission {
    let mut m = mission_in(MissionPhase::Planning, title);
    m.mate = Some(MissionMate::new(thread, fixtures::T0));
    m
}

/// A board with a captain and a minion, and two open missions with a mate each.
fn crew() -> (Board, Vec<Mission>) {
    let mut board = fixtures::personal_board("Trailhead");
    board.captain = fixtures::captain("mate-1");
    board.minion = fixtures::minion("minion-1");
    let missions = vec![
        with_mate("Offline mode", "mm-offline"),
        with_mate("Search overhaul", "mm-search"),
    ];
    (board, missions)
}

fn facts(missions: &[Mission]) -> Vec<MissionFacts> {
    let w = World::planning(false);
    missions.iter().map(|m| m.facts(&w.site())).collect()
}

fn thread(id: &str) -> ThreadId {
    ThreadId::from(id)
}

fn note(to: CrewMember, text: &str) -> CrewMessage {
    CrewMessage {
        id: MessageId::random_from(fixtures::unique()),
        from: CrewMember::MissionMate("Offline mode".to_owned()),
        mission_id: None,
        to: Some(to),
        text: text.to_owned(),
        created_at: fixtures::T0,
    }
}

#[test]
fn old_data_without_mates_or_messages_decodes() {
    let json = r#"{"id":"6F9619FF-8B86-D011-B42D-00C04FC964FF","title":"Offline","goal":"g"}"#;
    let m: Mission = serde_json::from_str(json).unwrap();
    assert_eq!(m.mate, None);
    let board = fixtures::personal_board("B");
    let json = serde_json::to_string(&board).unwrap();
    assert!(
        !json.contains("Messages"),
        "nothing is written until there is a message"
    );
    let back: Board = serde_json::from_str(&json).unwrap();
    assert!(back.crew_messages.is_empty());
}

#[test]
fn a_missions_mate_and_the_messages_survive_a_save() {
    let (mut board, missions) = crew();
    board.post(note(CrewMember::Captain, "Plan is up"));
    let json = serde_json::to_string(&missions).unwrap();
    assert_eq!(
        serde_json::from_str::<Vec<Mission>>(&json).unwrap(),
        missions
    );
    let back: Board = serde_json::from_str(&serde_json::to_string(&board).unwrap()).unwrap();
    assert_eq!(back.crew_messages, board.crew_messages);
}

#[test]
fn the_message_board_keeps_the_newest() {
    let mut board = fixtures::personal_board("B");
    for i in 0..CrewMessage::KEEP + 5 {
        board.post(note(CrewMember::Captain, &format!("n{i}")));
    }
    assert_eq!(board.crew_messages.len(), CrewMessage::KEEP);
    assert_eq!(board.crew_messages[0].text, "n5");
    let last = format!("n{}", CrewMessage::KEEP + 4);
    assert_eq!(board.crew_messages.last().unwrap().text, last);
}

#[test]
fn mission_mates_are_coordinators_while_the_mission_is_open() {
    let (board, mut missions) = crew();
    let all = facts(&missions);
    let on = board.with(&all);
    let threads: Vec<_> = on.coordinator_threads().map(ThreadId::as_str).collect();
    assert_eq!(threads, ["mate-1", "minion-1", "mm-offline", "mm-search"]);
    assert!(on.is_coordinator(&thread("mm-offline")));
    let of = |id: &str| on.mission_with_mate(&thread(id)).map(|m| m.title.as_str());
    assert_eq!(of("mm-search"), Some("Search overhaul"));
    assert_eq!(of("mate-1"), None);
    missions[0].phase = MissionPhase::Done;
    let all = facts(&missions);
    let on = board.with(&all);
    assert!(!on.is_coordinator(&thread("mm-offline")));
    assert!(on.mission_with_mate(&thread("mm-offline")).is_none());
}

#[test]
fn instruction_updates_know_a_mission_mates_role() {
    let (board, missions) = crew();
    let all = facts(&missions);
    let role = |id: &str| updates::role(&thread(id), board.with(&all));
    assert_eq!(role("mm-offline"), Some(Role::MissionMate(missions[0].id)));
    assert_eq!(role("mm-search"), Some(Role::MissionMate(missions[1].id)));
    assert_eq!(role("mate-1"), Some(Role::CaptainWithMinion));
    let mate = Role::MissionMate(missions[0].id);
    assert!(updates::pending(Some(updates::CURRENT_VERSION), mate).is_empty());
    let version_20 = |role| {
        let pending = updates::pending(Some(18), role).into_iter();
        pending.filter(|e| e.version == 20).count()
    };
    assert_eq!(
        (version_20(Role::Captain), version_20(Role::Minion)),
        (1, 0)
    );
    let all = updates::pending(None, Role::Captain);
    let about_mates = all.iter().find(|e| e.version == 20).unwrap().text();
    has(
        about_mates,
        &["clawban_post_to_board", "clawban_tell_mission_mate"],
    );
}

#[test]
fn a_mate_that_started_is_the_missions_until_it_is_settled() {
    let mut w = World::planning(false);
    let started = |thread: &str| MissionEvent::MateStarted {
        mate: MissionMate::new(thread, fixtures::T0),
        brief: mates::MateBrief::Handoff,
    };
    w.run(started("mm-new-1")).unwrap();
    assert_eq!(
        w.m.live_mate().unwrap().thread.thread_id.as_str(),
        "mm-new-1"
    );
    assert!(
        w.sent.is_empty() && w.posted.is_empty(),
        "the new mate briefed itself"
    );
    w.run(started("mm-new-2")).unwrap();
    assert_eq!(
        w.m.live_mate().unwrap().thread.thread_id.as_str(),
        "mm-new-1"
    );
}

#[test]
fn review_and_check_messages_reach_the_missions_mate() {
    let mut w = World::planning(true);
    w.m.mate = Some(MissionMate::new("mm-offline", fixtures::T0));
    w.m.phase = MissionPhase::Approve;
    let id = StageId::random_from(fixtures::unique());
    w.m.stages = vec![MissionStage::new(id, "Cache", "brief")];
    let review = ReviewDraft::flat(RunBy::Minion, "pass", "Looks right");
    w.run(MissionEvent::ReviewRecorded(review)).unwrap();
    assert_eq!(
        w.sent.last().unwrap().0,
        To::Mate,
        "not the board's captain"
    );

    w.m.phase = MissionPhase::Checks;
    let slow = report(RunBy::Minion, "performance", "fail", "Slow", &["S1 slow"]);
    w.run(slow).unwrap();
    assert_eq!(w.sent.last().unwrap().0, To::Mate);
    has(w.last(), &["FAIL"]);
}

#[test]
fn a_mission_without_a_mate_still_reports_to_the_captain() {
    let mut w = World::planning(true);
    w.m.autonomy = MissionAutonomy::PauseEachStage;
    w.m.phase = MissionPhase::Approve;
    let review = ReviewDraft::flat(RunBy::Minion, "pass", "ok");
    w.run(MissionEvent::ReviewRecorded(review)).unwrap();
    assert_eq!(w.sent.last().unwrap().0, To::Captain);
    let coordinator = mates::coordinator(&w.m, &w.board).unwrap();
    assert_eq!(coordinator.thread_id.as_str(), "mate-1");
}

#[test]
fn posts_are_truncated() {
    let (board, missions) = crew();
    let to = mates::recipients(&board, &missions).remove(0);
    let text = "x".repeat(5000);
    let id = MessageId::random_from([1; 16]);
    let post = to.message(&text, id, fixtures::T0).unwrap();
    assert_eq!(post.text.chars().count(), CrewMessage::TEXT_LIMIT);
}
