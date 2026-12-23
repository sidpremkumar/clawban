//! From `MissionMateRoutingTests`: starting, handing over and settling a mission's mate, and who gets its messages.

use super::super::mates::{
    MateBrief, MateStart, SETTLE_AFTER, captain_hears_switch, coordinator, is_ready_to_settle,
    needs_handoff, will_hand_off,
};
use super::super::phase::MissionAutonomy;
use super::super::step::{Effect, MissionEvent};
use super::super::strings::planning;
use super::super::{Mission, MissionPhase};
use super::world::{To, World, has, mission_in, numbered};
use crate::agent_runtime::RuntimeKind;
use crate::board::column::ColumnRole;
use crate::board::completion::CompletionPlan;
use crate::board::fixtures;
use crate::card::Card;
use crate::card::agent::AgentStatus;
use crate::coordinator::MissionMate;
use crate::coordinator::report::{events_thread, talker_thread};
use crate::ids::ThreadId;
use crate::pr::PrState::{Merged, Open};
use crate::time::Span;

use MissionPhase::{Build, Cancelled, Checks, Done, Planning, Proposed};

fn mate(thread: &str) -> MissionMate {
    MissionMate::new(thread, fixtures::T0)
}

fn settled(thread: &str) -> MissionMate {
    MissionMate {
        settled: true,
        ..mate(thread)
    }
}

fn rex(thread: &str) -> MissionMate {
    let mut mate = mate(thread);
    mate.thread.runtime = Some(RuntimeKind::Rex);
    mate
}

fn mission(phase: MissionPhase, mate: Option<MissionMate>) -> Mission {
    let mut m = mission_in(phase, "Offline mode");
    m.mate = mate;
    m
}

/// Two stages in Build, looked after by this mate.
fn building(mate: Option<MissionMate>, autonomy: MissionAutonomy, minion: bool) -> World {
    let mut w = World::approved(numbered(2), autonomy, minion);
    w.m.mate = mate;
    w
}

/// Who the messages of a build whose every stage merges go to.
fn merged(mate: Option<MissionMate>, minion: bool) -> Vec<To> {
    let mut w = building(mate, MissionAutonomy::RunToEnd, minion);
    w.pr(0, Merged);
    w.pr(1, Merged);
    w.deliver();
    assert_eq!(w.m.phase, Checks);
    has(w.last(), &["clawban_check_result"]);
    w.sent.iter().map(|(to, _)| *to).collect()
}

/// Who the first stage's checkpoint goes to.
fn checkpoint(mate: Option<MissionMate>) -> Vec<To> {
    let mut w = building(mate, MissionAutonomy::PauseEachStage, false);
    w.pr(0, Open);
    w.deliver();
    has(w.last(), &["S1"]);
    w.sent.iter().map(|(to, _)| *to).collect()
}

fn failed(brief: MateBrief) -> MissionEvent {
    MissionEvent::MateFailed {
        brief,
        reason: "T3 is down".to_owned(),
    }
}

const START: MissionEvent = MissionEvent::PlanningStarted {
    autonomy: MissionAutonomy::RunToEnd,
};

#[test]
fn build_notes_go_to_the_missions_mate() {
    assert_eq!(checkpoint(Some(mate("mm-1"))), [To::Mate]);
}

#[test]
fn a_mission_from_before_mission_mates_keeps_its_notes_with_the_captain() {
    assert_eq!(checkpoint(None), [To::Captain]);
}

#[test]
fn a_settled_mate_falls_back_to_the_captain() {
    assert_eq!(checkpoint(Some(settled("mm-1"))), [To::Captain]);
}

#[test]
fn checks_go_to_the_missions_mate_without_a_minion() {
    let mut w = building(Some(mate("mm-1")), MissionAutonomy::RunToEnd, false);
    w.pr(0, Merged);
    w.pr(1, Merged);
    let effects = w.step(MissionEvent::BuildPolled).unwrap();
    assert!(matches!(effects[..], [Effect::NotifyMate { .. }]));
    let to = coordinator(&w.m, &w.board).unwrap();
    assert_eq!(to.thread_id.as_str(), "mm-1");
    assert_eq!(
        merged(Some(mate("mm-1")), false).len(),
        2,
        "merged, then the request"
    );
}

#[test]
fn checks_still_go_to_the_minion_when_there_is_one() {
    assert_eq!(merged(Some(mate("mm-1")), true), [To::Mate, To::Minion]);
}

#[test]
fn checks_of_a_mission_without_a_mate_go_to_the_captain() {
    assert_eq!(merged(None, false), [To::Captain, To::Captain]);
}

#[test]
fn a_rex_mission_mate_gets_its_notes_too() {
    assert_eq!(checkpoint(Some(rex("rex-mm"))), [To::Mate]);
}

#[test]
fn an_event_on_a_stages_card_reaches_the_missions_mate() {
    let mut w = building(Some(mate("mm-1")), MissionAutonomy::PauseEachStage, true);
    w.pr(0, Open);
    let mut loose = fixtures::card_in(&w.board, ColumnRole::Todo, "Loose");
    loose.agent = Some(fixtures::agent("t-9", AgentStatus::Completed));
    let threads = |w: &World, card: &Card| {
        let all = [w.m.facts(&w.site())];
        let on = w.board.with(&all);
        let name = |t: Option<&ThreadId>| t.unwrap().as_str().to_owned();
        (name(events_thread(card, on)), name(talker_thread(card, on)))
    };
    let pair = |a: &str, b: &str| (a.to_owned(), b.to_owned());
    assert_eq!(threads(&w, w.card(0)), pair("mm-1", "mm-1"));
    assert_eq!(
        threads(&w, &loose),
        pair("minion-1", "mate-1"),
        "not a stage's card"
    );
    w.m.phase = Done;
    assert_eq!(threads(&w, w.card(0)), pair("minion-1", "mate-1"));
}

#[test]
fn starting_a_mate_asks_for_one_and_a_second_is_ignored() {
    let mut w = World::planning(false);
    w.m.phase = Proposed;
    w.run(START).unwrap();
    assert_eq!(w.mates_wanted, [MateBrief::Planning]);
    assert!(
        !will_hand_off(&w.m, MateStart::InFlight, w.now),
        "one start, however many taps"
    );
    for thread in ["mm-new-1", "mm-new-2"] {
        let brief = MateBrief::Planning;
        let mate = mate(thread);
        w.run(MissionEvent::MateStarted { mate, brief }).unwrap();
    }
    assert_eq!(
        w.m.live_mate().unwrap().thread.thread_id.as_str(),
        "mm-new-1"
    );
}

#[test]
fn a_failed_start_keeps_the_captain_and_tells_the_user() {
    let mut w = World::planning(false);
    w.run(failed(MateBrief::Handoff)).unwrap();
    assert_eq!(w.m.mate, None);
    let to = coordinator(&w.m, &w.board).unwrap();
    assert_eq!(to.thread_id.as_str(), "mate-1");
    let [inbox] = w.inbox.as_slice() else {
        panic!("one note: {:?}", w.inbox)
    };
    has(
        inbox,
        &[
            "Couldn't start a mate for mission \"Offline mode\"",
            "T3 is down",
        ],
    );
}

#[test]
fn a_closed_mission_gets_no_mate() {
    let mut w = World::planning(false);
    w.m.phase = Done;
    let brief = MateBrief::Handoff;
    let mate = mate("late");
    w.run(MissionEvent::MateStarted { mate, brief }).unwrap();
    assert_eq!(w.m.mate, None);
    assert!(!needs_handoff(&w.m));
}

#[test]
fn only_started_missions_without_a_mate_are_handed_off() {
    for phase in [Planning, Build, Checks] {
        assert!(needs_handoff(&mission(phase, None)), "{phase:?}");
    }
    assert!(
        needs_handoff(&mission(Build, Some(settled("old")))),
        "a settled mate is no mate"
    );
    for phase in [Proposed, Done, Cancelled] {
        assert!(!needs_handoff(&mission(phase, None)), "{phase:?}");
    }
    assert!(!needs_handoff(&mission(Build, Some(mate("mm")))));
}

#[test]
fn a_handoff_respects_the_retry_delay() {
    let mut m = mission(Build, None);
    let failed = MateStart::FailedAt(fixtures::T0);
    let after = |m: &Mission, span| will_hand_off(m, failed, fixtures::T0 + span);
    assert!(!after(&m, Span::seconds(60)), "not again so soon");
    assert!(after(&m, Span::seconds(301)));
    m.mate = Some(mate("mm-new"));
    assert!(!after(&m, Span::seconds(301)), "it has its mate now");
}

#[test]
fn no_handoff_for_proposals_or_finished_missions() {
    for phase in [Proposed, Done, Cancelled] {
        assert!(!will_hand_off(
            &mission(phase, None),
            MateStart::NotTried,
            fixtures::T0
        ));
    }
    let own = mission(Build, Some(mate("mm")));
    assert!(!will_hand_off(&own, MateStart::NotTried, fixtures::T0));
}

#[test]
fn starting_planning_starts_the_missions_mate_and_tells_both() {
    let mut w = World::planning(false);
    w.m.phase = Proposed;
    w.run(START).unwrap();
    assert_eq!(w.m.phase, Planning);
    assert_eq!(w.m.autonomy, MissionAutonomy::RunToEnd);
    assert!(w.sent.is_empty(), "nothing is said until the mate is there");
    w.run(MissionEvent::MateStarted {
        mate: mate("mm-new-1"),
        brief: MateBrief::Planning,
    })
    .unwrap();
    let note = "[Clawban] Mission \"Offline mode\" started planning with its own mate.";
    assert_eq!(
        w.sent,
        [
            (To::Mate, planning::started(&w.m)),
            (To::Captain, note.to_owned())
        ]
    );
    assert_eq!(w.posted, ["Mission started; it has its own mate."]);
}

#[test]
fn starting_planning_falls_back_to_the_captain_without_the_note() {
    let mut w = World::planning(false);
    w.m.phase = Proposed;
    w.run(START).unwrap();
    w.run(failed(MateBrief::Planning)).unwrap();
    assert_eq!(w.m.phase, Planning);
    assert_eq!(w.sent, [(To::Captain, planning::started(&w.m))]);
    assert!(w.posted.is_empty());
}

#[test]
fn planning_only_starts_from_a_proposal() {
    let mut w = World::planning(false);
    has(&w.refused(START), &["is in the Plan phase"]);
}

#[test]
fn a_finished_missions_mate_settles_after_a_while_and_once() {
    let mut w = World::planning(false);
    w.m.mate = Some(mate("mm-1"));
    w.m.phase = Done;
    w.m.updated_at = w.now;
    assert!(
        !is_ready_to_settle(&w.m, w.now + Span::seconds(100)),
        "too soon"
    );
    let later = w.now + SETTLE_AFTER + Span::seconds(1);
    assert!(is_ready_to_settle(&w.m, later));
    w.run(MissionEvent::MateSettled).unwrap();
    assert_eq!(w.m.live_mate(), None);
    let to = coordinator(&w.m, &w.board).unwrap();
    assert_eq!(to.thread_id.as_str(), "mate-1");
    assert!(!is_ready_to_settle(&w.m, later), "once");
}

#[test]
fn an_open_missions_mate_is_never_settled() {
    let mut w = World::planning(false);
    w.m.mate = Some(mate("mm-1"));
    assert!(!is_ready_to_settle(&w.m, w.now + Span::seconds(100_000)));
    w.run(MissionEvent::MateSettled).unwrap();
    assert!(w.m.live_mate().is_some());
}

#[test]
fn the_captain_hears_of_a_switch_only_while_it_runs_the_mission() {
    let mut board = fixtures::personal_board("B");
    assert!(
        !captain_hears_switch(&mission(Build, None), &board),
        "nobody to tell"
    );
    board.captain = fixtures::captain("mate-1");
    assert!(captain_hears_switch(&mission(Build, None), &board));
    assert!(!captain_hears_switch(
        &mission(Planning, Some(mate("mm-1"))),
        &board
    ));
    assert!(captain_hears_switch(
        &mission(Build, Some(settled("mm-2"))),
        &board
    ));
}

#[test]
fn completing_a_board_settles_its_open_missions_mates() {
    let mut w = World::planning(true);
    let missions = [
        mission(Build, Some(mate("mm-open"))),
        mission(Planning, Some(mate("mm-later"))),
        mission(Planning, Some(rex("mm-rex"))),
        mission(Done, Some(mate("mm-done"))),
        mission(Build, Some(settled("mm-settled"))),
    ];
    let facts: Vec<_> = missions.iter().map(|m| m.facts(&w.site())).collect();
    let plan = CompletionPlan::new(w.board.with(&facts), &[]);
    let names = |all: &[ThreadId]| all.iter().map(|t| t.to_string()).collect::<Vec<_>>();
    assert_eq!(names(&plan.coordinator_threads), ["mate-1", "minion-1"]);
    assert_eq!(names(&plan.mission_mate_threads), ["mm-open", "mm-later"]);
    has(
        &plan.message(RuntimeKind::T3),
        &["Settles 4 T3 threads (the captain and minion and 2 missions' mates)"],
    );
    // One that finished meanwhile isn't there to bring back.
    w.m = missions[1].clone();
    w.m.phase = Done;
    let after = [facts[0].clone(), w.m.facts(&w.site())];
    let plan = CompletionPlan::new(w.board.with(&after), &[]);
    assert_eq!(names(&plan.mission_mate_threads), ["mm-open"]);
}

#[test]
fn one_missions_mate_in_the_completion_message() {
    let plan = CompletionPlan {
        coordinator_threads: vec![ThreadId::from("m")],
        mission_mate_threads: vec![ThreadId::from("mm")],
        ..CompletionPlan::default()
    };
    has(
        &plan.message(RuntimeKind::T3),
        &["Settles 2 T3 threads (the captain and 1 mission's mate)"],
    );
}

const LEGACY: &str = r#"{"id":"6F9619FF-8B86-D011-B42D-00C04FC964FF","title":"Offline mode","goal":"Saved trails work offline",
    "phase":"build","autonomy":"pause_each_stage","agentDefaults":[],"questions":[],"checks":[],"syncToLinear":false,
    "decisions":[{"number":1,"question":"Cache size?","answer":"50 MB","answeredAt":"2026-11-02T10:00:00Z"}],
    "stages":[{"id":"7F9619FF-8B86-D011-B42D-00C04FC964FF","title":"Stage 1","brief":"b"}],
    "createdAt":"2026-11-01T09:00:00Z","updatedAt":"2026-11-02T10:00:00Z"}"#;

#[test]
fn a_hand_written_older_mission_decodes_without_a_mate() {
    let m: Mission = serde_json::from_str(LEGACY).unwrap();
    assert_eq!(m.phase, Build);
    assert_eq!(m.autonomy, MissionAutonomy::PauseEachStage);
    assert_eq!(m.decisions[0].answer, "50 MB");
    assert_eq!(m.stages[0].title, "Stage 1");
    assert_eq!(m.mate, None);
    assert!(needs_handoff(&m));
    let bare = r#"{"id":"6F9619FF-8B86-D011-B42D-00C04FC964FF","title":"t","goal":"g"}"#;
    let bare: Mission = serde_json::from_str(bare).unwrap();
    assert_eq!((bare.phase, bare.mate), (Proposed, None));
}

#[test]
fn an_older_mission_in_build_routes_to_the_captain_until_it_has_a_mate() {
    let mut w = World::planning(false);
    w.m = serde_json::from_str(LEGACY).unwrap();
    let mut card = fixtures::card_with(&w.board, "Stage 1", AgentStatus::Completed);
    card.mission_id = Some(w.m.id);
    let all = [w.m.facts(&w.site())];
    let on = w.board.with(&all);
    assert!(on.mission_mate_for(&card).is_none());
    let captain = ThreadId::from("mate-1");
    assert_eq!(talker_thread(&card, on), Some(&captain));
    assert_eq!(events_thread(&card, on), Some(&captain));
    assert!(CompletionPlan::new(on, &[]).mission_mate_threads.is_empty());
    let to = |w: &World| coordinator(&w.m, &w.board).unwrap().thread_id.clone();
    assert_eq!(to(&w), captain);
    assert!(will_hand_off(&w.m, MateStart::NotTried, w.now));
    assert!(captain_hears_switch(&w.m, &w.board));
    w.run(MissionEvent::MateStarted {
        mate: mate("mm-new-1"),
        brief: MateBrief::Handoff,
    })
    .unwrap();
    assert_eq!(to(&w), ThreadId::from("mm-new-1"));
}
