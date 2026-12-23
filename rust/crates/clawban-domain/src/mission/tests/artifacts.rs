//! From `MissionPlanningArtifactsTests`: scoping, acceptance criteria, plan digests, amendments and escapes.

use super::super::acceptance::{self, AcceptanceDraft, AcceptanceItem, AcceptanceStatus as Is};
use super::super::amendment::{
    self, AcceptanceSupersession, AmendmentDraft, AmendmentStatus, EscapeDraft, EscapeKind,
    MissionAmendment, StageBriefUpdate, SupersessionDraft,
};
use super::super::phase::MissionAutonomy;
use super::super::plan::{MAX_STAGES, MissionStage, PlanDraft, StageDraft, StageSize};
use super::super::proof::{
    self, PassingDraft, ProofDraft, ProofSource, StageProof, evidence, stale_acceptance,
};
use super::super::review::ReviewLens;
use super::super::scoping::{self, ScopeCoverage, ScopeLens, ScopeStatus, ScopingDraft};
use super::super::step::MissionEvent;
use super::super::{Mission, MissionPhase, digest};
use super::world::{
    GOOD_BRIEF, World, dag_draft, decision, has, mission, proof_of, question, strings,
};
use crate::board::fixtures::{self, unique};
use crate::coordinator::HandoffDigest;
use crate::ids::{StageId, ThreadId};
use crate::pr::PrState::{Merged, Open};
use crate::time::Timestamp;

const SHA1: &str = "aaaa1111bbbb2222cccc3333dddd4444eeee5555";
const SHA2: &str = "ffff9999eeee8888dddd7777cccc6666bbbb5555";

fn at(seconds: i64) -> Timestamp {
    Timestamp::from_unix(seconds)
}

fn criterion(id: &str, stage: &str) -> AcceptanceDraft {
    AcceptanceDraft {
        id: id.to_owned(),
        text: format!("Criterion {id}"),
        stage: stage.to_owned(),
        proof_signal: "Check it".to_owned(),
        status: None,
    }
}

fn scoped(lens: &str, status: &str) -> ScopingDraft {
    ScopingDraft {
        lens: lens.to_owned(),
        status: status.to_owned(),
        ..ScopingDraft::default()
    }
}

fn two_stages() -> Vec<StageDraft> {
    vec![
        dag_draft("GPX writer", &[], &["Sources/GPX.swift"], "S"),
        dag_draft("Export button", &["S1"], &["Sources/Button.swift"], "S"),
    ]
}

fn plan(stages: Vec<StageDraft>, acceptance: Vec<AcceptanceDraft>) -> PlanDraft {
    PlanDraft {
        summary: "Two-stage GPX export plan (D1).".to_owned(),
        stages,
        acceptance: Some(acceptance),
        ..PlanDraft::default()
    }
}

/// A mission in Build with this plan approved.
fn building(stages: Vec<StageDraft>, acceptance: Vec<AcceptanceDraft>) -> World {
    let mut w = World::planning(false);
    w.m.autonomy = MissionAutonomy::PauseEachStage;
    let submitted = MissionEvent::PlanSubmitted(plan(stages, acceptance));
    w.run(submitted).unwrap();
    w.run(MissionEvent::Approved { skip_review: false })
        .unwrap();
    w
}

fn supersede(id: &str, replacement: &str, stage: &str) -> SupersessionDraft {
    SupersessionDraft {
        id: id.to_owned(),
        replacement_id: replacement.to_owned(),
        replacement_text: format!("Replaces {id}"),
        stage: stage.to_owned(),
        proof_signal: "Check it again".to_owned(),
    }
}

fn amending(stages: &[&str]) -> AmendmentDraft {
    AmendmentDraft {
        reason: "The build shows it".to_owned(),
        affected_stages: strings(stages),
        summary: "A better plan".to_owned(),
        ..AmendmentDraft::default()
    }
}

fn resolved(seq: u32, approved: bool) -> MissionEvent {
    MissionEvent::AmendmentResolved { seq, approved }
}

fn states(m: &Mission) -> Vec<Is> {
    m.acceptance.iter().map(|a| a.status).collect()
}

#[test]
fn a_mission_from_before_planning_artifacts_decodes_without_loss() {
    let json = r#"{
        "id": "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa", "title": "Legacy Build Mission",
        "goal": "Ship trail export before S5", "phase": "build", "autonomy": "pause_each_stage",
        "decisions": [{"number": 1, "question": "Format?", "answer": "GPX", "answeredAt": "2026-12-19T10:00:00Z"}],
        "agentDefaults": ["Use UTF-8"], "questions": [], "plan": "Two linear stages.",
        "stages": [{
            "id": "bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb", "title": "GPX writer", "brief": "Write GPX.",
            "cardID": "55555555-5555-5555-5555-555555555555", "proof": "Verified in app.",
            "provedAt": "2026-12-19T11:00:00Z", "proofSource": "pr", "proofHeadSHA": "abc1234567890",
            "depStageIDs": [], "writeScopes": ["Sources/GPX.swift"], "size": "S"
        }],
        "createdAt": "2026-12-19T09:00:00Z", "updatedAt": "2026-12-19T12:00:00Z"
    }"#;
    let m: Mission = serde_json::from_str(json).unwrap();
    assert_eq!(m.title, "Legacy Build Mission");
    assert_eq!(m.decisions[0].answer, "GPX");
    assert_eq!(m.stages.len(), 1);
    assert_eq!(m.stages[0].proof_sha(), Some("abc1234567890"));
    assert!(m.stages[0].proof_from_pr());
    assert_eq!(m.stages[0].size, Some(StageSize::Small));
    assert!(m.scoping.is_empty() && m.acceptance.is_empty());
    assert!(m.amendments.is_empty() && m.escapes.is_empty());
    assert_eq!(
        (&m.original_plan_digest, &m.effective_plan_digest),
        (&None, &None)
    );
    assert_eq!(m.frozen_at, None);
    assert!(!m.is_frozen());
}

#[test]
fn planning_artifacts_survive_a_save() {
    let now = at(1_770_000_000);
    let covered = |lens, status| ScopeCoverage {
        lens,
        status,
        citations: strings(&["Sources/A.swift"]),
        limit_reason: Some("Shallow clone".to_owned()),
    };
    let mut m = mission("Roundtrip", "Verify it");
    m.scoping = vec![
        covered(ScopeLens::Code, ScopeStatus::Covered),
        covered(ScopeLens::ProductSurfaces, ScopeStatus::NothingFound),
        covered(ScopeLens::History, ScopeStatus::NotSearched),
    ];
    let mut passing = AcceptanceItem::new("AC-1", "Exports GPX", "S1", "Run export");
    passing.status = Is::Passing;
    passing.evidence = Some("Exported Trail 4".to_owned());
    passing.proof_head_sha = Some("abcdef1234567".to_owned());
    passing.verified_at = Some(now);
    let mut old = AcceptanceItem::new("AC-2", "Old rule", "S2", "Check button");
    old.status = Is::Superseded;
    old.superseded_by = Some("AC-2b".to_owned());
    m.acceptance = vec![passing, old];
    m.amendments = vec![MissionAmendment {
        supersedes: vec![superseding()],
        updated_briefs: vec![StageBriefUpdate {
            stage_tag: "S2".to_owned(),
            brief: "Updated brief".to_owned(),
        }],
        ..amendment(1, AmendmentStatus::Approved)
    }];
    m.original_plan_digest = Some("sha256:0000".to_owned());
    m.effective_plan_digest = Some("sha256:1111".to_owned());
    m.frozen_at = Some(now);

    let mut w = building(two_stages(), vec![]);
    let escape = EscapeDraft {
        stage: "S2".to_owned(),
        kind: "scope".to_owned(),
        description: "Missed Info.plist UTType".to_owned(),
    };
    w.run(MissionEvent::EscapesRecorded(vec![escape])).unwrap();
    assert_eq!(w.m.escapes[0].kind, EscapeKind::Scope);
    m.escapes = w.m.escapes;

    let json = serde_json::to_string(&m).unwrap();
    assert_eq!(serde_json::from_str::<Mission>(&json).unwrap(), m);
}

fn superseding() -> AcceptanceSupersession {
    AcceptanceSupersession {
        id: "AC-2".to_owned(),
        proof_signal: "Inspect UTType in save dialog".to_owned(),
        replacement_id: "AC-2b".to_owned(),
        replacement_text: "Button saves GPX with UTType".to_owned(),
        stage_tag: "S2".to_owned(),
    }
}

fn amendment(seq: u32, status: AmendmentStatus) -> MissionAmendment {
    MissionAmendment {
        seq,
        reason: "Need UTType".to_owned(),
        affected_stages: strings(&["S2"]),
        summary: "Supersede AC-2 with UTType check".to_owned(),
        supersedes: vec![],
        updated_briefs: vec![],
        status,
        proposed_at: at(1000),
        approved_at: (status == AmendmentStatus::Approved).then_some(at(2000)),
    }
}

#[test]
fn the_plan_digest_is_the_same_as_swifts_and_ignores_what_happens_in_the_build() {
    let stage = |title: &str, brief: &str, scope: &str, size| MissionStage {
        write_scopes: Some(strings(&[scope])),
        size: Some(size),
        ..MissionStage::new(StageId::random_from(unique()), title, brief)
    };
    let mut m = mission("Trail export", "Export GPX");
    m.decisions = vec![decision(1, "Which formats?", "GPX only.")];
    m.stages = vec![
        stage(
            "GPX writer",
            "Write GPX 1.1.",
            "Sources/GPX.swift",
            StageSize::Small,
        ),
        stage(
            "Export button",
            "Add Export button.",
            "Sources/Button.swift",
            StageSize::Medium,
        ),
    ];
    m.stages[0].deps = Some(vec![]);
    m.stages[1].deps = Some(vec![m.stages[0].id]);
    m.acceptance = vec![
        AcceptanceItem::new("AC-1", "Writes GPX 1.1", "S1", "Validate XML"),
        AcceptanceItem::new("AC-2", "Button saves file", "S2", "Click Export"),
    ];
    // Computed by the Swift app.
    let golden = "sha256:5136f08d2ddb95d77bba10c4168589c209344ae6174025df928a67cfad3e2e59";
    assert_eq!(digest::original(&m), golden);
    assert_eq!(digest::effective(&m), golden);
    assert_eq!(digest::short(golden), "5136f08d");

    let mut built = m.clone();
    built.id = fixtures::mission_id();
    built.notes = Some("Working notes changed".to_owned());
    built.decisions[0].answered_at = at(9_999_999);
    built.stages[0].id = StageId::random_from(unique());
    built.stages[1].deps = Some(vec![built.stages[0].id]);
    built.stages[0].card_id = Some(fixtures::card_id());
    built.stages[0].proof = Some(StageProof {
        text: "Ran app and saw GPX.".to_owned(),
        proved_at: Some(at(5_000_000)),
        source: ProofSource::PullRequest,
        head_sha: Some("deadbeef1234567".to_owned()),
        pr_url: Some("https://github.com/demo/repo/pull/41".to_owned()),
    });
    built.stages[0].checkpoint_at = Some(at(5_000_100));
    built.stages[0].continued_at = Some(at(5_000_200));
    built.stages[0].merged_note_at = Some(at(5_000_300));
    built.acceptance[0].status = Is::Passing;
    built.acceptance[0].evidence = Some("Observed 812 points".to_owned());
    built.amendments = vec![
        amendment(1, AmendmentStatus::Pending),
        amendment(2, AmendmentStatus::Rejected),
    ];
    assert_eq!(digest::original(&built), golden);
    assert_eq!(digest::effective(&built), golden);

    // An approved amendment changes the effective digest, applied to the criteria or not yet.
    let mut amended = m.clone();
    amended.amendments = vec![MissionAmendment {
        supersedes: vec![superseding()],
        ..amendment(1, AmendmentStatus::Approved)
    }];
    let effective = digest::effective(&amended);
    assert_ne!(effective, golden);
    amended.acceptance[1].status = Is::Superseded;
    amended.acceptance[1].superseded_by = Some("AC-2b".to_owned());
    amended.acceptance.push(AcceptanceItem::new(
        "AC-2b",
        "Button saves GPX with UTType",
        "S2",
        "Inspect UTType in save dialog",
    ));
    assert_eq!(digest::effective(&amended), effective);
}

#[test]
fn scoping_and_criteria_are_validated_and_approving_freezes_the_plan() {
    let mut w = World::planning(false);
    let refused = |w: &mut World, draft| w.refused(MissionEvent::PlanSubmitted(draft));
    let with = |acceptance| plan(two_stages(), acceptance);

    let twice = vec![criterion("AC-1", "S1"), criterion("AC-1", "S2")];
    has(&refused(&mut w, with(twice)), &["Duplicate"]);
    let mut passing = criterion("AC-1", "S1");
    passing.status = Some("passing".to_owned());
    has(&refused(&mut w, with(vec![passing])), &["failing"]);
    has(
        &refused(&mut w, with(vec![criterion("AC-1", "S9")])),
        &["S9"],
    );
    let mut silent = criterion("AC-1", "S1");
    silent.proof_signal = "   ".to_owned();
    has(&refused(&mut w, with(vec![silent])), &["proof_signal"]);
    let scoping = |draft| PlanDraft {
        scoping: Some(vec![draft]),
        ..with(vec![])
    };
    has(
        &refused(&mut w, scoping(scoped("history", "not_searched"))),
        &["limit_reason"],
    );
    has(
        &refused(&mut w, scoping(scoped("code", "covered"))),
        &["citation"],
    );

    let cited = |lens, citation| ScopingDraft {
        citations: strings(&[citation]),
        ..scoped(lens, "covered")
    };
    let mut unsearched = scoped("history", "not_searched");
    unsearched.limit_reason = Some("No prior GPX code".to_owned());
    let mut good = with(vec![criterion("AC-1", "S1"), criterion("AC-2", "S2")]);
    good.scoping = Some(vec![
        cited("code", "Sources/GPX.swift"),
        cited("product_surfaces", "Trail detail toolbar"),
        scoped("related_features", "nothing_found"),
        unsearched,
    ]);
    w.run(MissionEvent::PlanSubmitted(good)).unwrap();
    w.run(MissionEvent::Approved { skip_review: false })
        .unwrap();
    assert!(w.m.is_frozen());
    assert_eq!(w.m.original_plan_digest, w.m.effective_plan_digest);
    assert!(w.m.frozen_at.is_some());
    assert_eq!(w.m.scoping.len(), 4);
    assert_eq!(states(&w.m), [Is::Failing, Is::Failing]);
}

#[test]
fn a_frozen_plan_changes_only_through_amendments_the_user_resolves() {
    let mut w = building(
        two_stages(),
        vec![criterion("AC-1", "S1"), criterion("AC-2", "S2")],
    );
    let original = w.m.original_plan_digest.clone();
    let s2 = w.card(1).id;
    let tampered = MissionEvent::AcceptanceEdited(vec![criterion("AC-1", "S1")]);
    has(&w.refused(tampered), &["frozen"]);
    let detach = |w: &World| {
        w.m.check_detach(s2, "Export button")
            .map_err(|e| e.to_string())
    };
    has(
        &detach(&w).unwrap_err(),
        &["Cannot detach frozen stage card S2"],
    );

    let draft = || AmendmentDraft {
        supersedes: vec![supersede("AC-2", "AC-2b", "S2")],
        ..amending(&["S2"])
    };
    w.run(MissionEvent::AmendmentProposed(draft())).unwrap();
    assert_eq!(w.m.amendments[0].status, AmendmentStatus::Pending);
    assert_eq!(w.m.amendments[0].approved_at, None);
    assert_eq!(
        w.m.effective_plan_digest, original,
        "waiting changes nothing"
    );
    assert_eq!(w.m.acceptance.len(), 2);
    assert!(w.m.is_waiting_on_user());

    w.run(resolved(1, false)).unwrap();
    assert_eq!(w.m.amendments[0].status, AmendmentStatus::Rejected);
    assert_eq!(w.m.amendments[0].approved_at, None);
    assert_eq!(w.m.effective_plan_digest, original);
    assert_eq!(w.m.acceptance.len(), 2);
    has(&w.refused(resolved(1, true)), &["isn't waiting any more"]);

    w.run(MissionEvent::AmendmentProposed(draft())).unwrap();
    w.run(resolved(2, true)).unwrap();
    assert_eq!(w.m.amendments[1].status, AmendmentStatus::Approved);
    assert!(w.m.amendments[1].approved_at.is_some());
    assert_eq!(
        w.m.original_plan_digest, original,
        "the approved plan's digest never changes"
    );
    assert_ne!(w.m.effective_plan_digest, original);
    assert_eq!(w.m.effective_plan_digest, Some(digest::effective(&w.m)));
    assert_eq!(states(&w.m), [Is::Failing, Is::Superseded, Is::Failing]);
    assert_eq!(w.m.acceptance[1].superseded_by.as_deref(), Some("AC-2b"));
    assert_eq!(
        (&*w.m.acceptance[2].id, &*w.m.acceptance[2].stage_tag),
        ("AC-2b", "S2")
    );
    assert_eq!(detach(&w), Ok(()), "S2 has an approved amendment now");
}

#[test]
fn a_card_that_drifted_from_its_frozen_brief_cant_start_until_amended() {
    let mut w = building(two_stages(), vec![]);
    assert_eq!(w.may_start(0, None), Ok(()));
    let drifted = format!("{GOOD_BRIEF}\n- [ ] Sneak extra scope without amendment");
    w.cards[0].notes.clone_from(&drifted);
    has(
        &w.start_refusal(0),
        &["drifted from the approved frozen brief"],
    );

    let draft = AmendmentDraft {
        updated_briefs: vec![("S1".to_owned(), drifted.clone())],
        ..amending(&["S1"])
    };
    w.run(MissionEvent::AmendmentProposed(draft)).unwrap();
    w.start_refusal(0);
    w.run(resolved(1, true)).unwrap();
    assert_eq!(w.cards[0].notes, drifted);
    assert_eq!(w.may_start(0, None), Ok(()));
}

#[test]
fn a_criterion_passes_only_on_evidence_of_its_own() {
    let criteria = vec![
        criterion("AC-1", "S1"),
        criterion("AC-2", "S1"),
        criterion("AC-3", "S2"),
    ];
    let mut w = building(two_stages(), criteria);
    w.pr(0, Open);
    let proof = |text: &str, sha: Option<&str>, passing: Option<(&str, &str)>| {
        let passing = passing.map(|(id, evidence)| {
            vec![PassingDraft {
                id: id.to_owned(),
                evidence: Some(evidence.to_owned()),
                head_sha: None,
            }]
        });
        MissionEvent::ProofRecorded(ProofDraft {
            head_sha: sha.map(str::to_owned),
            passing,
            ..proof_of("S1", text)
        })
    };
    let generic = "Opened app and verified GPX export works great for AC-1 and AC-2.";
    w.run(proof(generic, Some(SHA1), None)).unwrap();
    assert_eq!(states(&w.m), [Is::Failing; 3]);
    let no_sha = w.refused(proof("Verified AC-1.", None, Some(("AC-1", "812 points"))));
    has(&no_sha, &["head_sha"]);
    let other = w.refused(proof("Verified.", Some(SHA1), Some(("AC-3", "Clicked"))));
    has(&other, &["belongs to S2"]);

    let seen = "Validated Trail 4 output against GPX 1.1 schema";
    w.run(proof(
        "Verified GPX writer.",
        Some(SHA1),
        Some(("AC-1", seen)),
    ))
    .unwrap();
    assert_eq!(states(&w.m), [Is::Passing, Is::Failing, Is::Failing]);
    assert_eq!(w.m.acceptance[0].evidence.as_deref(), Some(seen));
    assert_eq!(w.m.acceptance[0].proof_head_sha.as_deref(), Some(SHA1));
    assert!(w.m.acceptance[0].verified_at.is_some());

    // A pull request's checked lines count; unchecked ones don't.
    let matched = "Confirmed 812 elevation points matched source trail";
    let body = format!("1. Ran app on Trail 4.\n- [x] AC-2: {matched}\n- [ ] AC-3: Not tested yet");
    let [found] = evidence(&body).try_into().unwrap();
    let proof::Evidence { id, evidence } = found;
    assert_eq!((id.as_str(), evidence.as_str()), ("AC-2", matched));
    w.m.stages[0].proof = None;
    w.read_pr(0, Some(&body), Some(SHA2));
    assert_eq!(w.capture(), 1);
    assert_eq!(states(&w.m), [Is::Passing, Is::Passing, Is::Failing]);
    assert_eq!(w.m.acceptance[1].evidence.as_deref(), Some(matched));
    assert_eq!(w.m.acceptance[1].proof_head_sha.as_deref(), Some(SHA2));
}

#[test]
fn the_handoff_digest_survives_a_save() {
    let mut m = mission("Digest persistence", "Survive restart");
    m.handoff_digest = Some(HandoffDigest {
        session_id: ThreadId::from("rex-session-42"),
        written_at: at(1_770_123_456),
        path_or_canvas_id: "mission-notes:demo".to_owned(),
    });
    let json = serde_json::to_string(&m).unwrap();
    let back: Mission = serde_json::from_str(&json).unwrap();
    assert_eq!(back.handoff_digest, m.handoff_digest);
}

#[test]
fn a_plan_that_comes_after_approval_or_a_question_is_refused() {
    let mut w = building(two_stages(), vec![]);
    let late = || MissionEvent::PlanSubmitted(plan(two_stages(), vec![]));
    has(&w.refused(late()), &["past approval"]);
    assert_eq!(w.m.stages[0].card_id, Some(w.cards[0].id));

    let mut asked = World::planning(false);
    asked.m.questions = vec![question("Late blocking question?")];
    has(&asked.refused(late()), &["still wait on the user"]);
    assert_eq!(asked.m.phase, MissionPhase::Planning);
}

#[test]
fn scoping_and_criteria_cant_be_edited_in_approve() {
    let mut w = World::planning(false);
    let mut draft = plan(two_stages(), vec![criterion("AC-1", "S1")]);
    draft.scoping = Some(vec![scoped("code", "nothing_found")]);
    w.run(MissionEvent::PlanSubmitted(draft)).unwrap();
    assert_eq!(w.m.phase, MissionPhase::Approve);
    assert_eq!(w.m.plan_revision, Some(1));
    let scoping = MissionEvent::ScopingEdited(vec![scoped("history", "nothing_found")]);
    has(&w.refused(scoping), &["during Plan"]);
    let criteria = MissionEvent::AcceptanceEdited(vec![criterion("AC-1", "S1")]);
    has(&w.refused(criteria), &["during Plan"]);
}

#[test]
fn amendments_cant_collide_and_apply_in_their_own_order() {
    let mut w = building(
        two_stages(),
        vec![criterion("AC-1", "S1"), criterion("AC-2", "S2")],
    );
    let brief = |v: u8| format!("{GOOD_BRIEF}\n<!-- brief-v{v} -->");
    let propose = |supersedes, stages: &[&str], brief: Option<String>| {
        let updated_briefs = brief.map(|b| ("S1".to_owned(), b)).into_iter().collect();
        MissionEvent::AmendmentProposed(AmendmentDraft {
            supersedes: vec![supersedes],
            updated_briefs,
            ..amending(stages)
        })
    };
    w.run(propose(
        supersede("AC-1", "AC-1b", "S1"),
        &["S1"],
        Some(brief(1)),
    ))
    .unwrap();
    let same_target = propose(supersede("AC-1", "AC-1c", "S1"), &["S1"], None);
    has(&w.refused(same_target), &["Amendment #1"]);
    let same_name = propose(supersede("AC-2", "AC-1b", "S2"), &["S2"], None);
    has(&w.refused(same_name), &["Amendment #1"]);
    w.run(propose(
        supersede("AC-2", "AC-2b", "S2"),
        &["S1", "S2"],
        Some(brief(2)),
    ))
    .unwrap();

    let mut both = w.m.clone();
    for a in &mut both.amendments {
        a.status = AmendmentStatus::Approved;
        a.approved_at = Some(w.now);
    }
    let expected = Some(digest::effective(&both));

    // The second first: the later one's brief still wins.
    for seq in [2, 1] {
        w.run(resolved(seq, true)).unwrap();
        assert_eq!(w.m.stages[0].brief, brief(2));
        assert_eq!(w.cards[0].notes, brief(2));
    }
    let ids: Vec<_> = w.m.acceptance.iter().map(|a| a.id.as_str()).collect();
    assert_eq!(ids, ["AC-1", "AC-2", "AC-1b", "AC-2b"]);
    assert_eq!(w.m.effective_plan_digest, expected);
    assert_eq!(w.m.effective_plan_digest, Some(digest::effective(&w.m)));
}

#[test]
fn a_moved_head_makes_passing_criteria_stale_while_the_pull_request_is_open() {
    let mut w = building(
        two_stages(),
        vec![criterion("AC-1", "S1"), criterion("AC-2", "S1")],
    );
    w.pr(0, Open);
    let mut draft = proof_of("S1", "Verified AC-1 at sha1.");
    draft.head_sha = Some(SHA1.to_owned());
    draft.passing = Some(vec![PassingDraft {
        id: "AC-1".to_owned(),
        evidence: Some("XML schema passed".to_owned()),
        head_sha: None,
    }]);
    w.run(MissionEvent::ProofRecorded(draft)).unwrap();
    w.read_pr(0, None, Some(SHA1));
    assert!(stale_acceptance(&w.m, &w.site()).is_empty());
    w.read_pr(0, None, Some(SHA2));
    let stale = stale_acceptance(&w.m, &w.site());
    assert_eq!(stale.len(), 1);
    assert_eq!(stale["AC-1"], "aaaa111 → ffff999");
    w.pr(0, Merged);
    assert!(stale_acceptance(&w.m, &w.site()).is_empty());
}

#[test]
fn amendments_are_only_proposed_in_build() {
    let mut w = building(two_stages(), vec![]);
    for phase in [
        MissionPhase::Checks,
        MissionPhase::Done,
        MissionPhase::Cancelled,
    ] {
        w.m.phase = phase;
        let late = w.refused(MissionEvent::AmendmentProposed(amending(&["S1"])));
        has(&late, &["Build"]);
        assert!(!w.m.is_waiting_on_user());
    }
}

#[test]
fn a_lens_saved_twice_counts_once_and_the_last_wins() {
    let json = r#"[
        {"lens": "code", "status": "nothing_found", "citations": []},
        {"lens": "code", "status": "covered", "citations": ["Sources/A.swift"]},
        {"lens": "history", "status": "not_searched", "citations": [], "limitReason": "New module"}
    ]"#;
    let saved: Vec<ScopeCoverage> = serde_json::from_str(json).unwrap();
    let [code, history] = scoping::by_lens(&saved)[..] else {
        panic!("two lenses")
    };
    assert_eq!(
        (code.lens, code.status),
        (ScopeLens::Code, ScopeStatus::Covered)
    );
    assert_eq!(code.citations, ["Sources/A.swift"]);
    assert_eq!(history.status, ScopeStatus::NotSearched);
    assert_eq!(ReviewLens::ALL.len(), 5);
}

#[test]
fn lists_and_briefs_have_limits() {
    let mut w = World::planning(false);
    let many = (1..=acceptance::MAX_ITEMS + 1).map(|i| criterion(&format!("AC-{i}"), "S1"));
    let criteria = MissionEvent::AcceptanceEdited(many.collect());
    has(&w.refused(criteria), &["At most 40"]);

    let mut w = building(two_stages(), vec![criterion("AC-1", "S1")]);
    let briefs = |briefs: Vec<String>| {
        MissionEvent::AmendmentProposed(AmendmentDraft {
            updated_briefs: briefs.into_iter().map(|b| ("S1".to_owned(), b)).collect(),
            ..amending(&["S1"])
        })
    };
    let huge = w.refused(briefs(vec!["x".repeat(amendment::BRIEF_LIMIT + 1)]));
    has(&huge, &["exceeds 16000 characters (got 16001)"]);
    let many = w.refused(briefs(vec!["Short brief".to_owned(); MAX_STAGES + 1]));
    has(&many, &["At most 12"]);

    let escapes = |count: usize| {
        MissionEvent::EscapesRecorded(vec![
            EscapeDraft {
                stage: "S1".to_owned(),
                kind: "scope".to_owned(),
                description: "Missed".to_owned(),
            };
            count
        ])
    };
    w.refused(escapes(amendment::MAX_ESCAPES + 1));
    w.run(escapes(amendment::MAX_ESCAPES)).unwrap();
    has(
        &w.refused(escapes(1)),
        &["currently 50, attempted to add 1"],
    );

    let seqs = 1..=u32::try_from(amendment::MAX_AMENDMENTS).unwrap();
    w.m.amendments = seqs
        .map(|seq| amendment(seq, AmendmentStatus::Rejected))
        .collect();
    has(
        &w.refused(MissionEvent::AmendmentProposed(amending(&["S1"]))),
        &["already has 30 amendments"],
    );
}
