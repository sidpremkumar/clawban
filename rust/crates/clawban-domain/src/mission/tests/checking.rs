//! From `MissionTests`: the closing checks.

use super::super::checks::{CheckKind, CheckState, MissionCheck, RunBy};
use super::super::phase::MissionAutonomy;
use super::super::step::MissionEvent;
use super::super::strings::checking;
use super::super::{Mission, MissionPhase};
use super::world::{To, World, has, numbered, report};
use crate::pr::PrState::Merged;

use CheckKind::{Bugs, Performance};
use RunBy::{Coordinator, Minion};

fn state(m: &Mission, kind: CheckKind) -> CheckState {
    m.check(kind).unwrap().state
}

fn all(m: &Mission, state: CheckState) -> bool {
    m.checks.len() == 2 && m.checks.iter().all(|c| c.state == state)
}

#[test]
fn entering_checks_asks_the_minion_once_and_marks_both_running() {
    let mut w = World::checking(true);
    assert_eq!(w.m.phase, MissionPhase::Checks);
    assert_eq!(
        w.sent_to(To::Captain).len(),
        1,
        "the mate hears the build merged"
    );
    let [text] = w.sent_to(To::Minion)[..] else {
        panic!("one request: {:?}", w.sent)
    };
    has(
        text,
        &[
            "clawban_check_result",
            "Performance sweep",
            "Bug sweep",
            "fresh eyes",
            "never open, merge or push",
        ],
    );
    has(text, &["S1 \"Stage 1\"", "PR #40", "D1 When back online"]);
    let kinds: Vec<_> = w.m.checks.iter().map(|c| c.kind).collect();
    assert_eq!(kinds, [Performance, Bugs]);
    assert!(all(&w.m, CheckState::Running));
    assert!(w.m.checks.iter().all(|c| c.by == Some(Minion)));
    assert!(w.m.check_requested_at.is_some());
    w.deliver();
    assert_eq!(w.sent.len(), 2, "a second poll sends nothing more");
}

#[test]
fn without_a_minion_the_mate_gets_the_request() {
    let mut w = World::checking(false);
    assert_eq!(w.sent_to(To::Captain).len(), 2);
    has(w.last(), &["no minion"]);
    assert!(all(&w.m, CheckState::Running));
    assert!(w.m.checks.iter().all(|c| c.by == Some(Coordinator)));
    w.deliver();
    assert_eq!(w.sent.len(), 2);
}

#[test]
fn a_failed_request_is_retried_once_without_duplicates() {
    let mut w = World::checking(true);
    let before = w.sent.len();
    // A mission whose request never went out.
    w.m.checks = MissionCheck::both();
    w.m.check_requested_at = None;
    w.failing = true;
    w.deliver();
    assert_eq!(w.sent.len(), before);
    assert_eq!(
        w.m.check_requested_at, None,
        "not marked sent, so it is tried again"
    );
    assert!(all(&w.m, CheckState::Pending));
    w.failing = false;
    w.deliver();
    w.deliver();
    assert_eq!(w.sent.len(), before + 1);
    assert_eq!(w.sent.last().unwrap().0, To::Minion);
    assert!(all(&w.m, CheckState::Running));
}

#[test]
fn recording_a_pass_and_a_fail() {
    let mut w = World::checking(true);
    w.sent.clear();
    w.report(Minion, "performance", "pass", "No regressions, 60 fps")
        .unwrap();
    assert_eq!(state(&w.m, Performance), CheckState::Passed);
    assert_eq!(w.m.check(Performance).unwrap().by, Some(Minion));
    assert_eq!(state(&w.m, Bugs), CheckState::Running);
    assert_eq!(w.m.phase, MissionPhase::Checks);
    assert_eq!(w.sent_to(To::Captain).len(), 1);

    let crash = "S2: TrailCache.swift force-unwraps";
    w.run(report(
        Minion,
        "bugs",
        "fail",
        "Crash on empty cache",
        &[crash],
    ))
    .unwrap();
    assert_eq!(state(&w.m, Bugs), CheckState::Failed);
    assert_eq!(w.m.check(Bugs).unwrap().findings, [crash]);
    assert_eq!(
        w.m.phase,
        MissionPhase::Checks,
        "a failure doesn't finish it"
    );
    assert!(w.m.any_check_failed() && w.m.can_finish_anyway() && !w.m.all_checks_passed());
    assert_eq!(w.sent.len(), 2);
    has(
        w.last(),
        &["FAIL", "S2: TrailCache.swift", "clawban_add_cards", "fix"],
    );
    assert!(!w.sent.iter().any(|(_, t)| t.contains("is done: both")));
}

#[test]
fn check_results_are_refused_when_they_say_nothing_or_come_at_the_wrong_time() {
    let mut w = World::checking(true);
    let refused = |w: &mut World, check, result, summary| {
        w.refused(report(Minion, check, result, summary, &[]))
    };
    has(
        &refused(&mut w, "security", "pass", "ok"),
        &["`check` must be performance or bugs."],
    );
    has(
        &refused(&mut w, "bugs", "maybe", "ok"),
        &["`result` must be pass or fail."],
    );
    has(
        &refused(&mut w, "bugs", "pass", "  "),
        &["Missing `summary`"],
    );
    has(
        &refused(&mut w, "bugs", "", "x"),
        &["`result` must be pass or fail."],
    );
    for phase in [MissionPhase::Build, MissionPhase::Done] {
        w.m.phase = phase;
        has(&refused(&mut w, "bugs", "pass", "ok"), &["isn't in Checks"]);
    }
}

#[test]
fn both_passed_finishes_the_mission_and_tells_the_mate_once() {
    let mut w = World::checking(true);
    w.report(Minion, "performance", "pass", "Fine").unwrap();
    w.report(Minion, "bugs", "pass", "Clean").unwrap();
    assert_eq!(w.m.phase, MissionPhase::Done);
    assert!(w.m.all_checks_passed());
    has(
        w.last(),
        &["is done: both", "Performance sweep PASS", "Bug sweep PASS"],
    );
    let said = w.sent.len();
    w.refused(report(Minion, "bugs", "pass", "Clean", &[]));
    w.deliver();
    assert_eq!(w.sent.len(), said, "a done mission is left alone");
}

#[test]
fn the_mate_runs_the_checks_itself_when_there_is_no_minion() {
    let mut w = World::checking(false);
    w.sent.clear();
    w.report(Coordinator, "performance", "pass", "Looks fine")
        .unwrap();
    assert_eq!(w.m.check(Performance).unwrap().by, Some(Coordinator));
    w.report(Coordinator, "bugs", "pass", "Looks fine").unwrap();
    assert_eq!(w.m.phase, MissionPhase::Done);
    has(&checking::done(&w.m), &["Tell the user"]);
    assert!(w.sent.is_empty(), "the mate reported it, so it isn't told");
}

#[test]
fn running_the_checks_again_resets_them_and_asks_once() {
    let mut w = World::checking(true);
    w.report(Minion, "performance", "pass", "Fine").unwrap();
    w.run(report(Minion, "bugs", "fail", "Broken", &["S1: x"]))
        .unwrap();
    w.sent.clear();
    // Reset first, whether or not the request gets through.
    w.step(MissionEvent::ChecksRerun).unwrap();
    assert!(all(&w.m, CheckState::Pending));
    assert!(w.m.checks.iter().all(|c| c.findings.is_empty()));
    assert_eq!(w.m.check_requested_at, None);
    has(
        &w.refused(MissionEvent::ChecksRerun),
        &["asked for already"],
    );
    has(
        &checking::rerun(&w.m, Minion),
        &["earlier results are cleared"],
    );
    w.deliver();
    w.deliver();
    assert_eq!(w.sent.len(), 1);
    assert_eq!(w.sent[0].0, To::Minion);
    assert!(all(&w.m, CheckState::Running));
    w.m.phase = MissionPhase::Done;
    w.refused(MissionEvent::ChecksRerun);
}

#[test]
fn finish_anyway_closes_the_mission_only_from_checks() {
    let mut w = World::checking(true);
    assert!(w.m.can_finish_anyway(), "even before the checks report");
    w.run(report(Minion, "bugs", "fail", "Broken", &["S3: y"]))
        .unwrap();
    w.run(MissionEvent::FinishedAnyway).unwrap();
    assert_eq!(w.m.phase, MissionPhase::Done);
    has(w.last(), &["Finish anyway", "S3: y"]);
    w.refused(MissionEvent::FinishedAnyway);
    w.refused(report(Minion, "performance", "pass", "Fine", &[]));
}

#[test]
fn a_result_recorded_while_the_request_was_sending_is_kept() {
    let mut w = World::approved(numbered(3), MissionAutonomy::RunToEnd, true);
    w.m.phase = MissionPhase::Checks;
    w.m.checks = MissionCheck::both();
    for i in 0..3 {
        w.pr(i, Merged);
    }
    w.meanwhile = Some(|m| m.checks[0].state = CheckState::Passed);
    w.deliver();
    assert_eq!(state(&w.m, Performance), CheckState::Passed);
    assert_eq!(state(&w.m, Bugs), CheckState::Running);
}

#[test]
fn old_saved_missions_without_checks_decode() {
    let json = r#"{"id":"6F9619FF-8B86-D011-B42D-00C04FC964FF","title":"Offline","goal":"g","phase":"checks"}"#;
    let mut m: Mission = serde_json::from_str(json).unwrap();
    assert_eq!(m.phase, MissionPhase::Checks);
    assert!(m.checks.is_empty());
    assert_eq!(m.check_requested_at, None);
    assert!(!m.all_checks_passed());
    assert!(m.can_finish_anyway());
    m.ensure_checks();
    let kinds: Vec<_> = m.checks.iter().map(|c| c.kind).collect();
    assert_eq!(kinds, [Performance, Bugs]);
    let back: Mission = serde_json::from_str(&serde_json::to_string(&m).unwrap()).unwrap();
    assert_eq!(back.checks.len(), 2);
}
