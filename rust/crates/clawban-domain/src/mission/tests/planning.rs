//! From `MissionTests`: asking, submitting a plan, its review, and approving it or sending it back.

use super::super::brief;
use super::super::checks::RunBy;
use super::super::dag;
use super::super::decisions::{MAX_OPTIONS, PENDING_LIMIT, QuestionDraft};
use super::super::model::{self, DetailsDraft};
use super::super::phase::MissionAutonomy;
use super::super::plan::{MAX_STAGES, StageDraft};
use super::super::review::{MissionReview, MissionVerdict, ReviewDraft};
use super::super::step::{Effect, MissionEvent};
use super::super::strings::{briefs, planning};
use super::super::{MissionError, MissionPhase};
use super::world::{
    GOOD_BRIEF, To, World, dag_draft, draft, has, lacks, numbered, plan, question, strings,
};
use crate::board::column::ColumnRole;
use crate::board::fixtures::project_board;

fn asking(question: &str) -> MissionEvent {
    MissionEvent::DecisionAsked(QuestionDraft {
        question: question.to_owned(),
        ..QuestionDraft::default()
    })
}

fn submit(w: &mut World, stages: Vec<StageDraft>) -> Result<(), MissionError> {
    w.run(MissionEvent::PlanSubmitted(plan(stages)))
}

#[test]
fn asking_needs_planning_and_is_capped() {
    let mut w = World::planning(false);
    w.m.phase = MissionPhase::Proposed;
    let early = w.refused(asking("Which edit wins?"));
    has(&early, &["hasn't started planning"]);

    w.m.phase = MissionPhase::Planning;
    let options = strings(&["Last write", "Ask", "Merge", "Other", "Fifth"]);
    w.run(MissionEvent::DecisionAsked(QuestionDraft {
        question: "Which edit wins?".to_owned(),
        options,
        blocks: Some("TRL-12".to_owned()),
        context: None,
    }))
    .unwrap();
    assert_eq!(w.m.questions[0].options.len(), MAX_OPTIONS);
    assert_eq!(w.m.questions[0].blocks.as_deref(), Some("TRL-12"));

    w.run(asking("which edit wins")).unwrap();
    assert_eq!(w.m.questions.len(), 1);
    assert_eq!(w.notified.len(), 1, "the user hears of it once");
    for i in 0..5 {
        let _ = w.run(asking(&format!("Q{i}")));
    }
    assert_eq!(w.m.questions.len(), PENDING_LIMIT);
}

#[test]
fn updating_sets_validates_and_clears_the_base_branch() {
    let mut w = World::planning(false);
    let to = |branch: &str| {
        MissionEvent::DetailsEdited(DetailsDraft {
            base_branch: Some(branch.to_owned()),
            ..DetailsDraft::default()
        })
    };
    assert_eq!(w.m.base_branch, None);
    w.run(to(" feat/offline-trails ")).unwrap();
    assert_eq!(w.m.base_branch.as_deref(), Some("feat/offline-trails"));
    for bad in ["--upload-pack=x", "a b", "feat/..x"] {
        has(&w.refused(to(bad)), &[bad, "isn't a valid branch name"]);
    }
    w.run(to("")).unwrap();
    assert_eq!(w.m.base_branch, None);
}

#[test]
fn updating_keeps_notes_and_defaults() {
    let mut w = World::planning(false);
    let decided = w.m.decisions.clone();
    w.run(MissionEvent::DetailsEdited(DetailsDraft {
        notes: Some("TRL-12 first".to_owned()),
        agent_defaults: Some(strings(&["50 trails", "Wi-Fi only"])),
        ..DetailsDraft::default()
    }))
    .unwrap();
    assert_eq!(w.m.notes.as_deref(), Some("TRL-12 first"));
    assert_eq!(w.m.agent_defaults, ["50 trails", "Wi-Fi only"]);
    assert_eq!(
        w.m.decisions, decided,
        "the mate can't write the user's decisions"
    );
}

#[test]
fn a_submitted_plan_waits_for_approval_and_the_minion_vets_it() {
    let mut w = World::planning(true);
    submit(&mut w, numbered(2)).unwrap();
    assert_eq!(w.m.phase, MissionPhase::Approve);
    let titles: Vec<_> = w.m.stages.iter().map(|s| s.title.as_str()).collect();
    assert_eq!(titles, ["Stage 1", "Stage 2"]);
    assert_eq!(w.m.agent_defaults, ["50 trails"]);
    assert!(w.m.review_requested_at.is_some());
    assert!(w.cards.is_empty(), "no cards before the user approves");
    let [(To::Minion, vet)] = w.sent.as_slice() else {
        panic!("one message, to the minion: {:?}", w.sent)
    };
    has(vet, &["S1 Stage 1", "D1 When back online"]);
}

#[test]
fn a_plan_is_refused_with_thin_briefs_waiting_questions_or_in_the_wrong_phase() {
    let mut w = World::planning(false);
    let thin = StageDraft {
        brief: "fix it".to_owned(),
        ..draft("Do it")
    };
    has(
        &w.refused(MissionEvent::PlanSubmitted(plan(vec![thin]))),
        &["too thin", "S1"],
    );
    w.m.questions = vec![question("Which edit wins?")];
    let waiting = w.refused(MissionEvent::PlanSubmitted(plan(numbered(2))));
    has(&waiting, &["1 decision(s) still wait"]);
    w.m.questions.clear();
    let many = w.refused(MissionEvent::PlanSubmitted(plan(numbered(MAX_STAGES + 1))));
    has(&many, &["At most 12 stages (got 13)"]);
    w.m.phase = MissionPhase::Build;
    let late = w.refused(MissionEvent::PlanSubmitted(plan(numbered(2))));
    has(&late, &["past approval"]);
}

#[test]
fn without_a_minion_the_mate_is_told_to_vet_the_plan() {
    let mut w = World::planning(false);
    submit(&mut w, numbered(2)).unwrap();
    has(
        &planning::submitted(&w.m, planning::Vetting::Nobody),
        &["vet it yourself"],
    );
    assert!(w.sent.is_empty());
    assert_eq!(w.m.review_requested_at, None);
}

#[test]
fn the_minion_records_a_verdict_the_mate_hears() {
    let mut w = World::planning(true);
    submit(&mut w, numbered(2)).unwrap();
    let mut review = ReviewDraft::flat(RunBy::Minion, "needs_work", "S2 lacks an error state.");
    review.findings = strings(&["S2: what shows offline with no cache?"]);
    w.run(MissionEvent::ReviewRecorded(review)).unwrap();
    let kept = w.m.review.clone().unwrap();
    assert_eq!(kept.verdict, MissionVerdict::NeedsWork);
    assert_eq!(kept.by, RunBy::Minion);
    assert_eq!(kept.findings, ["S2: what shows offline with no cache?"]);
    assert_eq!(w.sent.last().unwrap().0, To::Captain);
    has(w.last(), &["NEEDS WORK"]);
    let bad = ReviewDraft::flat(RunBy::Minion, "maybe", "?");
    has(
        &w.refused(MissionEvent::ReviewRecorded(bad)),
        &["verdict must be pass, needs_work or blocked."],
    );
}

#[test]
fn resubmitting_clears_the_old_verdict() {
    let mut w = World::planning(true);
    submit(&mut w, numbered(2)).unwrap();
    let blocked = MissionReview::new(MissionVerdict::Blocked, "wrong goal", RunBy::Minion, w.now);
    w.m.review = Some(blocked);
    w.refused(MissionEvent::Approved { skip_review: true });
    submit(&mut w, numbered(3)).unwrap();
    assert_eq!(w.m.review, None);
    assert_eq!(w.m.stages.len(), 3);
    assert_eq!(w.m.check_approval(false, false), Ok(()));
}

#[test]
fn approving_makes_one_linked_card_per_stage_and_starts_the_build() {
    let mut w = World::planning(false);
    submit(&mut w, numbered(3)).unwrap();
    let effects = w
        .step(MissionEvent::Approved { skip_review: false })
        .unwrap();
    let [
        Effect::CreateCards(cards),
        Effect::MakeLive,
        Effect::NotifyMate { text, .. },
    ] = effects.as_slice()
    else {
        panic!("{effects:?}")
    };
    assert_eq!(w.m.phase, MissionPhase::Build);
    let titles: Vec<_> = cards.iter().map(|c| c.title.as_str()).collect();
    assert_eq!(titles, ["Stage 1", "Stage 2", "Stage 3"]);
    let todo = w.board.column_for(ColumnRole::Todo).unwrap().id;
    assert!(
        cards.iter().all(|c| {
            c.mission_id == Some(w.m.id) && c.notes == GOOD_BRIEF && c.column_id == todo
        })
    );
    let linked: Vec<_> = w.m.stages.iter().filter_map(|s| s.card_id).collect();
    let made: Vec<_> = cards.iter().map(|c| c.id).collect();
    assert_eq!(linked, made, "each stage knows its card");
    assert_eq!(model::progress(w.m.id, cards, &w.board).total, 3);
    has(
        text,
        &[
            "S1 \"Stage 1\"",
            "S3 \"Stage 3\"",
            "start S1's agent",
            "Never merge",
        ],
    );
    w.refused(MissionEvent::Approved { skip_review: false });
}

#[test]
fn keep_planning_sends_it_back_without_cards() {
    let mut w = World::planning(true);
    submit(&mut w, numbered(2)).unwrap();
    let back = MissionEvent::SentBack {
        note: Some("Add an offline banner".to_owned()),
    };
    w.run(back.clone()).unwrap();
    assert_eq!(w.m.phase, MissionPhase::Planning);
    assert_eq!(w.m.review_requested_at, None);
    assert_eq!(
        w.m.stages.len(),
        2,
        "the mate revises its stages rather than starting over"
    );
    assert!(w.cards.is_empty());
    has(w.last(), &["Add an offline banner"]);
    w.refused(back);
}

#[test]
fn briefs_without_a_proof_section_are_refused() {
    let mut w = World::planning(false);
    let (without, _) = GOOD_BRIEF.split_once("**Proof**").unwrap();
    let no_proof = StageDraft {
        brief: without.to_owned(),
        ..draft("B")
    };
    let refusal = w.refused(MissionEvent::PlanSubmitted(plan(vec![
        draft("A"),
        no_proof,
    ])));
    has(&refusal, &["S2", "Proof"]);
    lacks(&refusal, &["S1,"]);
    let heading_only = format!("{without}**Proof** ");
    assert!(
        !brief::has_proof(&heading_only),
        "a heading with nothing under it isn't proof"
    );
    assert!(brief::has_proof(GOOD_BRIEF));
    assert!(brief::has_proof(
        "## Proof\nOpen the app and save a screenshot of the new page to /tmp/x.png\n\n## Verify\nrun tests"
    ));
}

#[test]
fn stage_agents_are_told_to_put_proof_in_the_pull_request() {
    has(briefs::PROOF_IN_PR, &["## Proof"]);
    has(&briefs::proof(), &[briefs::PROOF_IN_PR]);
}

#[test]
fn run_to_end_waits_for_the_merge_before_dependent_stages() {
    let w = World::building(MissionAutonomy::RunToEnd);
    let text = planning::approved(&w.m, &w.cards, w.max_parallel);
    has(&text, &["start S1's agent"]);
    assert!(text.contains("merge message") || text.contains("wait for Clawban's merge"));
    lacks(&text, &["as the one before it opens its PR"]);
}

#[test]
fn a_plans_graph_is_validated_and_gives_waves_deps_and_scopes() {
    let mut w = World::planning(false);
    let with_deps = |title, deps: &[&str]| StageDraft {
        deps: Some(strings(deps)),
        ..draft(title)
    };
    let cycle = vec![with_deps("A", &["S2"]), with_deps("B", &["S1"])];
    has(
        &w.refused(MissionEvent::PlanSubmitted(plan(cycle))),
        &["PKT-GRAPH-002", "S1 -> S2 -> S1"],
    );
    let overlap = vec![
        dag_draft("Root", &[], &["Sources/Root.swift"], "S"),
        dag_draft("A", &["S1"], &["Sources/Models/*.swift"], "S"),
        dag_draft("B", &["S1"], &["Sources/**/Missions.swift"], "S"),
    ];
    has(
        &w.refused(MissionEvent::PlanSubmitted(plan(overlap))),
        &["PKT-SCOPE-002"],
    );
    let good = vec![
        dag_draft("Root", &[], &["Sources/Root.swift"], "S"),
        dag_draft("A", &["S1"], &["Sources/A/*.swift"], "M"),
        dag_draft("B", &["S1"], &["Sources/B/*.swift"], "S"),
    ];
    submit(&mut w, good).unwrap();
    assert_eq!(dag::wave_numbers(&w.m.stages), [1, 2, 2]);
    assert_eq!(dag::dependency_tags(&w.m.stages, 1), ["S1"]);
    assert_eq!(dag::dependency_tags(&w.m.stages, 2), ["S1"]);
    assert_eq!(w.m.stages[1].scopes(), ["Sources/A/*.swift"]);
    assert_eq!(w.m.stages[1].size.map(|s| s.as_str()), Some("M"));
}

/// From `BoardMainCanvasTests`.
#[test]
fn asking_for_a_boards_canvas_names_the_one_to_reuse() {
    let mut board = project_board("Eng");
    let make = planning::board_canvas_request(board.with(&[]), false);
    assert!(make.starts_with("[Clawban]"));
    has(&make, &["favorite: true"]);
    lacks(&make, &["id: \""]);
    let canvas =
        r#"{"id":"status","title":"Status","version":1,"updatedAt":"2026-12-10T12:00:00Z"}"#;
    board.canvases = vec![serde_json::from_str(canvas).unwrap()];
    let refresh = planning::board_canvas_request(board.with(&[]), true);
    has(&refresh, &["id: \"status\"", "clawban_canvas_get"]);
    let again = planning::board_canvas_request(board.with(&[]), false);
    has(&again, &["id: \"status\""]);
}
