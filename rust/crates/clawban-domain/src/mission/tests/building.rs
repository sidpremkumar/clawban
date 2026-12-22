//! From `MissionTests`: the build, its checkpoints, Continue and what follows a merge.

use super::super::build::{self, StageStatus, current_stage};
use super::super::dag;
use super::super::decisions::QuestionDraft;
use super::super::notes::waiting_continues;
use super::super::phase::MissionAutonomy;
use super::super::step::MissionEvent;
use super::super::strings::{building, notes, planning};
use super::super::{MissionPhase, strings};
use super::world::{World, has, lacks, proof_of, question};
use crate::agent_runtime::RuntimeKind;
use crate::board::column::ColumnRole;
use crate::card::agent::AgentStatus;
use crate::pr::PrState::{Merged, Open};

use MissionAutonomy::{PauseEachStage, RunToEnd};

fn press(target: Option<&str>) -> MissionEvent {
    MissionEvent::ContinuePressed {
        target: target.map(str::to_owned),
    }
}

fn first_answered(w: &mut World, answer: &str) {
    let question = w.m.questions[0].id;
    let answer = answer.to_owned();
    w.run(MissionEvent::DecisionAnswered { question, answer })
        .unwrap();
}

#[test]
fn a_stages_status_follows_its_card() {
    use StageStatus::{Merged as IsMerged, NotStarted, PrOpen, Working};
    let mut w = World::building(PauseEachStage);
    assert_eq!(w.statuses(), [NotStarted, NotStarted, NotStarted]);
    w.pr_with(0, Open, AgentStatus::Running);
    w.agent(1, Some(AgentStatus::Running));
    assert_eq!(w.statuses(), [PrOpen, Working, NotStarted]);
    w.pr(0, Merged);
    assert_eq!(w.statuses()[0], IsMerged);
    w.move_to(2, ColumnRole::Done);
    assert_eq!(w.statuses()[2], IsMerged, "a card in Done counts as merged");
    assert_eq!(build::pull_request(Some(w.card(0))).unwrap().number, 40);
    assert_eq!(build::pull_request(Some(w.card(1))), None);
    assert_eq!(current_stage(&w.m, &w.site()), Some(1));
}

#[test]
fn the_checkpoint_is_sent_once_per_stage_and_pauses_the_mate() {
    let mut w = World::building(PauseEachStage);
    w.deliver();
    assert!(w.sent.is_empty(), "no pull request yet");
    w.pr(0, Open);
    w.deliver();
    w.deliver();
    assert_eq!(w.sent.len(), 1, "once per stage");
    has(
        w.last(),
        &[
            "S1",
            "PR #40",
            "STOP",
            "Continue",
            "No proof is recorded",
            "clawban_stage_proof",
            "Never merge",
        ],
    );
    assert!(w.m.stages[0].checkpoint_at.is_some());
    assert_eq!(w.m.stages[1].checkpoint_at, None);

    w.run(MissionEvent::ProofRecorded(proof_of(
        "S2",
        "Saw it, /tmp/s2.png",
    )))
    .unwrap();
    w.pr(1, Open);
    w.deliver();
    assert_eq!(w.sent.len(), 2);
    has(w.last(), &["S2", "proof is recorded"]);
    lacks(w.last(), &["No proof"]);
}

#[test]
fn the_checkpoint_waits_while_the_agent_runs_or_a_decision_is_pending() {
    let mut w = World::building(PauseEachStage);
    w.pr_with(0, Open, AgentStatus::Running);
    w.deliver();
    assert!(w.sent.is_empty(), "its agent is mid-run");
    w.pr(0, Open);
    w.m.questions = vec![question("Which format?")];
    w.deliver();
    assert!(w.sent.is_empty(), "a decision waits on the user");
    w.m.questions.clear();
    w.deliver();
    assert_eq!(w.sent.len(), 1);
}

#[test]
fn the_checkpoint_differs_by_autonomy() {
    let mut pause = World::building(PauseEachStage);
    let mut run = World::building(RunToEnd);
    for w in [&mut pause, &mut run] {
        w.pr(0, Open);
        w.deliver();
    }
    has(pause.last(), &["pause after each stage", "STOP"]);
    has(
        run.last(),
        &[
            "run to the end",
            "ready for them to merge",
            "don't start it yet",
        ],
    );
    lacks(run.last(), &["STOP"]);
}

#[test]
fn a_paused_stage_is_asked_as_a_continue_card_with_a_notification() {
    let mut w = World::building(PauseEachStage);
    let site_asks = |w: &World| {
        let missions = [w.m.clone()];
        notes::continues(&waiting_continues(&missions, &w.site()))
    };
    assert_eq!(w.ask(), None, "S1 has no pull request yet");
    w.pr(0, Open);
    let ask = w.ask().unwrap();
    assert_eq!((ask.stages.as_slice(), ask.is_unblocked), (&[1][..], false));

    w.deliver();
    w.deliver();
    let [(title, body)] = w.notified.as_slice() else {
        panic!("notified once, with the checkpoint: {:?}", w.notified)
    };
    has(title, &["Offline mode"]);
    has(body, &["S1", "Continue to S2"]);
    has(
        w.last(),
        &[
            "\"Continue to S2\" card",
            "never just tell them to go press Continue",
            "clawban_update_mission",
        ],
    );
    // Whichever mate the user writes to hears that the card waits.
    has(&site_asks(&w), &[notes::CONTINUES_MARKER, "Continue to S2"]);

    w.run(press(None)).unwrap();
    assert_eq!(w.ask(), None, "pressed: the card goes away");
    lacks(&site_asks(&w), &[notes::CONTINUES_MARKER]);

    let mut run = World::building(RunToEnd);
    run.pr(0, Open);
    run.deliver();
    assert_eq!(run.ask(), None, "run to the end never waits on Continue");
    assert!(run.notified.is_empty());
}

#[test]
fn the_mate_can_press_continue_when_the_user_says_to_go_on() {
    let mut w = World::building(PauseEachStage);
    let early = w.refused(press(Some("S2")));
    has(&early, &["has no stage waiting on Continue."]);
    w.pr(0, Merged);
    has(
        &w.refused(press(Some("S3"))),
        &["S2 \"Stage 2\", not \"S3\""],
    );
    w.run(press(Some("s2"))).unwrap();
    assert!(w.m.stages[1].continued_at.is_some());
    has(w.last(), &["start S2's agent now"]);
    w.refused(press(Some("S2")));
}

#[test]
fn continue_asks_the_mate_to_start_the_next_stage_after_the_merge() {
    let mut w = World::building(PauseEachStage);
    assert_eq!(w.continuable(), None, "S1 has no pull request yet");
    w.pr(0, Open);
    assert_eq!(
        w.continuable().unwrap().stages,
        [1],
        "offered once S1's is up"
    );
    w.deliver();

    w.run(press(None)).unwrap();
    let card = w.card(1).id.to_string();
    has(
        w.last(),
        &["S2", "only after S1", "waiting on that merge", &card],
    );
    assert!(w.m.stages[1].continued_at.is_some());
    w.refused(press(None));

    w.deliver();
    assert_eq!(w.sent.len(), 2, "not merged: nothing more to say");
    w.pr(0, Merged);
    w.deliver();
    w.deliver();
    assert_eq!(
        w.sent.len(),
        3,
        "the user already pressed Continue, so the mate hears it once"
    );
    has(w.last(), &["S1", "is merged", "Start S2"]);
    assert_eq!(
        w.continuable().unwrap().stages,
        [1],
        "S2 hasn't started yet"
    );

    let mut merged = World::building(PauseEachStage);
    merged.pr(0, Merged);
    merged.run(press(None)).unwrap();
    has(merged.last(), &["S1 is merged: start S2's agent now"]);
}

#[test]
fn a_pause_does_not_start_the_next_stage_on_its_own_after_a_merge() {
    let mut w = World::building(PauseEachStage);
    w.pr(0, Open);
    w.deliver();
    w.pr(0, Merged);
    w.deliver();
    assert_eq!(w.sent.len(), 1, "the user hasn't pressed Continue");
}

#[test]
fn run_to_end_starts_the_next_stage_only_after_the_merge_and_once() {
    let mut w = World::building(RunToEnd);
    w.pr(0, Open);
    w.deliver();
    assert_eq!(w.sent.len(), 1);
    lacks(w.last(), &["Start S2"]);
    w.pr(0, Merged);
    w.deliver();
    w.deliver();
    assert_eq!(w.sent.len(), 2, "one note when S1 merges");
    let card = w.card(1).id.to_string();
    has(
        w.last(),
        &["S1", "is merged", "Start S2", "clawban_start_agent", &card],
    );
    assert!(w.m.stages[0].merged_note_at.is_some());

    let mut at_once = World::building(RunToEnd);
    at_once.pr(0, Merged);
    at_once.deliver();
    at_once.deliver();
    assert_eq!(
        at_once.sent.len(),
        1,
        "merged before it was seen up: just the merge note"
    );
    has(at_once.last(), &["Start S2"]);
    assert!(at_once.m.stages[0].checkpoint_at.is_some());
}

#[test]
fn every_stage_merged_moves_to_checks_with_one_message() {
    let mut w = World::checking(false);
    w.deliver();
    assert_eq!(
        w.sent.len(),
        2,
        "the move to Checks, then one request for the checks"
    );
    assert_eq!(w.m.phase, MissionPhase::Checks);
    has(
        &w.sent[0].1,
        &[
            "moves to Checks",
            "performance sweep",
            "bug sweep",
            "checks, not PRs",
        ],
    );
}

#[test]
fn a_failed_send_is_retried_without_duplicates() {
    let mut w = World::building(RunToEnd);
    w.pr(0, Open);
    w.failing = true;
    w.deliver();
    assert!(w.sent.is_empty());
    assert_eq!(
        w.m.stages[0].checkpoint_at, None,
        "not marked sent, so it is tried again"
    );
    w.failing = false;
    w.deliver();
    w.deliver();
    assert_eq!(w.sent.len(), 1);
    assert!(w.m.stages[0].checkpoint_at.is_some());

    for i in 0..3 {
        w.pr(i, Merged);
    }
    w.failing = true;
    w.deliver();
    assert_eq!(w.m.phase, MissionPhase::Build);
    w.failing = false;
    w.deliver();
    w.deliver();
    assert_eq!(w.m.phase, MissionPhase::Checks);
    assert_eq!(
        w.sent.len(),
        3,
        "the checkpoint, the move to Checks, the request"
    );
}

#[test]
fn asking_is_allowed_in_build_and_the_stepper_shows_plan_while_it_waits() {
    let mut w = World::building(PauseEachStage);
    assert_eq!(w.m.shown_phase(), MissionPhase::Build);
    let ask = |question: &str| {
        MissionEvent::DecisionAsked(QuestionDraft {
            question: question.to_owned(),
            blocks: Some("S2".to_owned()),
            ..QuestionDraft::default()
        })
    };
    w.run(ask("The cache can't hold 50 trails: raise the cap?"))
        .unwrap();
    assert_eq!(
        w.m.phase,
        MissionPhase::Build,
        "the cards exist, so the phase stays"
    );
    assert_eq!(w.m.questions.len(), 1);
    assert!(w.m.is_replanning());
    assert_eq!(w.m.shown_phase(), MissionPhase::Planning);
    w.pr(0, Open);
    assert_eq!(w.continuable(), None, "no Continue while a decision waits");
    first_answered(&mut w, "Raise it");
    assert_eq!(w.m.shown_phase(), MissionPhase::Build);

    w.m.phase = MissionPhase::Checks;
    has(&w.refused(ask("Another?")), &["is in the Checks phase"]);
}

#[test]
fn a_stage_shows_its_status_pull_request_and_missing_proof() {
    let mut w = World::building(PauseEachStage);
    w.pr(0, Open);
    assert_eq!(w.statuses()[0].as_str(), "prOpen");
    assert_eq!(build::pull_request(Some(w.card(0))).unwrap().number, 40);
    assert_eq!(w.m.stages[0].shown_proof(), None);
    has(
        &building::proof_line(&w.m.stages[0], "S1", None),
        &["No proof is recorded"],
    );
    assert_eq!(w.statuses()[2].as_str(), "notStarted");
}

#[test]
fn an_unanswered_question_blocks_the_move_to_checks() {
    let mut w = World::building(RunToEnd);
    for i in 0..3 {
        w.pr(i, Merged);
    }
    w.m.questions = vec![question("Wait — keep the legacy route?")];
    assert!(w.m.is_replanning());
    w.deliver();
    assert_eq!(w.m.phase, MissionPhase::Build);
    assert!(w.sent.is_empty());
    first_answered(&mut w, "Drop legacy route");
    w.deliver();
    assert_eq!(w.m.phase, MissionPhase::Checks);
}

#[test]
fn a_note_is_checked_again_once_it_was_sent() {
    let mut w = World::building(RunToEnd);
    for i in 0..3 {
        w.pr(i, Merged);
    }
    w.meanwhile = Some(|m| m.questions.push(question("Hold on — check migration?")));
    w.deliver();
    assert_eq!(
        w.m.phase,
        MissionPhase::Build,
        "replanning began while it was being sent"
    );

    let mut gone = World::building(PauseEachStage);
    gone.pr(0, Open);
    gone.meanwhile = Some(|m| m.phase = MissionPhase::Cancelled);
    gone.deliver();
    assert_eq!(gone.m.phase, MissionPhase::Cancelled);
    assert_eq!(gone.m.stages[0].checkpoint_at, None);
    assert!(
        gone.notified.is_empty(),
        "no Continue for a cancelled mission"
    );
}

#[test]
fn prerequisites_and_the_start_gate() {
    let mut w = World::building(RunToEnd);
    assert!(dag::prerequisites(&w.m.stages, 0).is_empty());
    assert_eq!(dag::prerequisites(&w.m.stages, 1), [0]);
    assert_eq!(dag::prerequisites(&w.m.stages, 2), [0, 1]);

    assert_eq!(w.may_start(0, None), Ok(()));
    w.start_refusal(1);
    // An open pull request can't be bypassed by dragging its card to Done.
    w.pr(0, Open);
    w.move_to(0, ColumnRole::Done);
    has(&w.start_refusal(1), &["PR #40 is open"]);

    w.pr(0, Merged);
    assert_eq!(w.may_start(1, None), Ok(()));
    w.start_refusal(2);
    // A stage without a pull request is over when its card is in Done.
    w.move_to(1, ColumnRole::Done);
    assert_eq!(w.may_start(2, None), Ok(()));

    w.m.questions = vec![question("Change scope?")];
    has(&w.start_refusal(0), &["replanning"]);
}

#[test]
fn the_start_gate_holds_on_both_runtimes() {
    let mut w = World::building(RunToEnd);
    for runtime in [RuntimeKind::T3, RuntimeKind::Rex] {
        if runtime == RuntimeKind::Rex {
            let rex = r#"{"repoPath":"/tmp/rex-repo","repoTitle":"rex-repo"}"#;
            w.board.rex = Some(serde_json::from_str(rex).unwrap());
        }
        let card = w.card(1).id;
        let start = MissionEvent::StageStarting {
            card,
            worktree: None,
        };
        w.m.questions.clear();
        w.pr(0, Open);
        w.move_to(0, ColumnRole::Done);
        has(&w.refused(start.clone()), &["prerequisite"]);
        w.pr(0, Merged);
        w.m.questions = vec![question("Replan?")];
        has(&w.refused(start.clone()), &["replanning"]);
        w.m.questions.clear();
        w.started.clear();
        w.run(start).unwrap();
        assert_eq!(w.started, [card]);
    }
}

#[test]
fn the_stage_list_and_approval_include_wave_deps_and_scopes() {
    let w = World::building_dag(PauseEachStage);
    let list = planning::stage_list(&w.m);
    has(
        &list,
        &[
            "[W1] S1",
            "[W2] S2",
            "deps: S1",
            "Sources/Export/Writer.swift",
        ],
    );
    let approved = planning::approved(&w.m, &w.cards, w.max_parallel);
    has(&approved, &["[W2] S2", "Waves"]);
    assert_eq!(strings::tags(&[0, 2]), "S1, S3");
}
