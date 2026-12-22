//! From `MissionFiveLensReviewTests`: the five lenses, their verdict together, and waiting for the review.

use super::super::checks::RunBy;
use super::super::review::{
    LensDraft, LensVerdict, MAX_DISAGREEMENTS, MissionReview, MissionVerdict as V, ReviewDraft,
    ReviewLens as L,
};
use super::super::step::MissionEvent;
use super::super::strings::refusals::ApproveError;
use super::super::{Mission, MissionPhase};
use super::world::{NOW, To, World, dag_stages, has, plan, strings};

/// A review where each lens passes but the ones named.
fn reviewed(overall: V, except: &[(L, V)]) -> MissionReview {
    let verdict = |lens| {
        except
            .iter()
            .find(|(l, _)| *l == lens)
            .map_or(V::Pass, |(_, v)| *v)
    };
    let mut review = MissionReview::new(overall, "ok", RunBy::Minion, NOW);
    let lens = |lens: &L| LensVerdict {
        lens: *lens,
        verdict: verdict(*lens),
        summary: "ok".to_owned(),
        findings: vec![],
    };
    review.lenses = L::ALL.iter().map(lens).collect();
    review.plan_revision = Some(1);
    review
}

fn lens(name: &str, verdict: &str) -> LensDraft {
    LensDraft {
        lens: name.to_owned(),
        verdict: verdict.to_owned(),
        summary: "Looked at it.".to_owned(),
        findings: vec![],
    }
}

fn five(security: &str) -> Vec<LensDraft> {
    let verdict = |l: &L| if *l == L::Security { security } else { "pass" };
    L::ALL
        .iter()
        .map(|l| lens(l.as_str(), verdict(l)))
        .collect()
}

fn draft(revision: Option<i64>, verdict: &str, lenses: Vec<LensDraft>) -> ReviewDraft {
    ReviewDraft {
        lenses: Some(lenses),
        plan_revision: revision,
        ..ReviewDraft::flat(RunBy::Minion, verdict, "Overall.")
    }
}

/// A plan waiting for approval.
fn submitted(minion: bool) -> World {
    let mut w = World::planning(minion);
    submit(&mut w);
    w
}

fn submit(w: &mut World) {
    let event = MissionEvent::PlanSubmitted(plan(dag_stages()));
    w.run(event).unwrap();
}

fn review(w: &mut World, draft: ReviewDraft) {
    w.run(MissionEvent::ReviewRecorded(draft)).unwrap();
}

fn refused(w: &mut World, draft: ReviewDraft) -> String {
    w.refused(MissionEvent::ReviewRecorded(draft))
}

#[test]
fn the_verdict_is_the_worst_of_the_overall_one_and_the_lenses() {
    let every = |v| L::ALL.iter().map(|l| (*l, v)).collect::<Vec<_>>();
    for (overall, except, expected) in [
        (V::Blocked, vec![], V::Blocked),
        (V::Blocked, every(V::NeedsWork), V::Blocked),
        (V::Pass, vec![(L::Security, V::Blocked)], V::Blocked),
        (V::Pass, vec![(L::Design, V::NeedsWork)], V::NeedsWork),
        (V::NeedsWork, vec![], V::NeedsWork),
        (V::Pass, vec![], V::Pass),
    ] {
        assert_eq!(reviewed(overall, &except).effective_verdict(), expected);
    }
}

#[test]
fn a_blocked_lens_blocks_approval_and_the_mate_hears_it() {
    let mut w = submitted(true);
    let mut blocked = draft(Some(1), "pass", five("blocked"));
    blocked.disagreements =
        strings(&["Security vs Product: unauthenticated write vs frictionless UX"]);
    review(&mut w, blocked);
    let kept = w.m.review.clone().unwrap();
    assert_eq!(
        (kept.verdict, kept.effective_verdict()),
        (V::Pass, V::Blocked)
    );
    assert_eq!((kept.plan_revision, kept.lenses.len()), (Some(1), 5));
    assert_eq!(kept.disagreements.len(), 1);
    for skip_review in [false, true] {
        for minion in [false, true] {
            assert_eq!(
                w.m.check_approval(minion, skip_review),
                Err(ApproveError::Blocked)
            );
        }
        w.refused(MissionEvent::Approved { skip_review });
    }
    assert_eq!(w.sent.last().unwrap().0, To::Captain);
    has(
        w.last(),
        &[
            "BLOCKED",
            "Rolled up from PASS",
            "Security BLOCKED",
            "Disagreements:",
        ],
    );
}

#[test]
fn each_submission_is_a_new_revision_and_stale_reviews_are_rejected() {
    let mut w = submitted(true);
    assert_eq!(w.m.plan_revision, Some(1));
    has(
        w.last(),
        &["plan_revision 1", "`security`", "`disagreements`"],
    );
    submit(&mut w);
    assert_eq!(w.m.plan_revision, Some(2));
    assert_eq!(w.m.review, None);

    let stale = refused(&mut w, draft(Some(1), "pass", five("pass")));
    has(&stale, &["plan_revision 1", "plan_revision 2"]);
    review(&mut w, draft(Some(2), "pass", five("pass")));
    let kept = w.m.review.unwrap();
    assert_eq!(kept.plan_revision, Some(2));
    assert_eq!(kept.effective_verdict(), V::Pass);
    assert!(kept.is_five_lens());
}

#[test]
fn a_lens_review_needs_all_five_once_and_caps_disagreements() {
    let mut w = submitted(true);
    let four = || five("pass")[..4].to_vec();
    let and = |extra: LensDraft| {
        let mut all = four();
        all.push(extra);
        draft(Some(1), "pass", all)
    };
    has(
        &refused(&mut w, draft(Some(1), "pass", four())),
        &["missing: security"],
    );
    has(
        &refused(&mut w, and(lens("product", "pass"))),
        &["Duplicate"],
    );
    has(
        &refused(&mut w, and(lens("marketing", "pass"))),
        &["marketing"],
    );
    let mut silent = lens("security", "pass");
    silent.summary = "   ".to_owned();
    has(
        &refused(&mut w, and(silent)),
        &["missing a non-empty `summary`"],
    );

    let mut shuffled = five("needs_work");
    shuffled.reverse();
    let mut good = draft(Some(1), "needs_work", shuffled);
    good.disagreements = (1..=13)
        .map(|i| format!("Tension #{i}: Security vs DevEx"))
        .collect();
    review(&mut w, good);
    let kept = w.m.review.unwrap();
    let order: Vec<_> = kept.lenses.iter().map(|l| l.lens).collect();
    assert_eq!(order, L::ALL, "in the usual order");
    assert_eq!(kept.disagreements.len(), MAX_DISAGREEMENTS);
}

#[test]
fn approving_waits_for_the_minions_review_of_this_revision() {
    let mut w = submitted(true);
    let waits = |m: &Mission| {
        assert!(!m.is_reviewed());
        assert_eq!(
            m.check_approval(true, false),
            Err(ApproveError::ReviewPending)
        );
        assert_eq!(m.check_approval(true, true), Ok(()), "Approve anyway");
        assert!(m.awaits_review(true));
    };
    waits(&w.m);
    w.refused(MissionEvent::Approved { skip_review: false });

    w.m.plan_revision = Some(2);
    w.m.review = Some(reviewed(V::Pass, &[]));
    waits(&w.m);
    w.refused(MissionEvent::Approved { skip_review: false });

    let mut current = reviewed(V::NeedsWork, &[(L::Design, V::NeedsWork)]);
    current.plan_revision = Some(2);
    w.m.review = Some(current);
    assert!(w.m.is_reviewed() && !w.m.awaits_review(true));
    w.run(MissionEvent::Approved { skip_review: false })
        .unwrap();
    assert_eq!(w.m.phase, MissionPhase::Build);
    assert_eq!(w.cards.len(), 5);
}

#[test]
fn approve_anyway_works_while_the_review_is_pending() {
    let mut w = submitted(true);
    w.refused(MissionEvent::Approved { skip_review: false });
    w.run(MissionEvent::Approved { skip_review: true }).unwrap();
    assert_eq!(w.m.phase, MissionPhase::Build);
    assert_eq!(w.cards.len(), 5);
}

#[test]
fn without_a_minion_approval_needs_no_review_but_blocked_still_blocks() {
    let mut w = submitted(false);
    assert!(!w.m.awaits_review(false));
    assert_eq!(w.m.check_approval(false, false), Ok(()));
    let mut blocked = MissionReview::new(V::Blocked, "Wrong architecture", RunBy::Coordinator, NOW);
    blocked.plan_revision = Some(1);
    w.m.review = Some(blocked);
    for skip_review in [false, true] {
        w.refused(MissionEvent::Approved { skip_review });
    }
    w.m.review = None;
    w.run(MissionEvent::Approved { skip_review: false })
        .unwrap();
    assert_eq!(w.m.phase, MissionPhase::Build);
}

#[test]
fn a_review_from_before_the_lenses_decodes_and_can_still_be_recorded() {
    let review_json = r#"{"verdict":"needs_work","summary":"Missing error path","findings":["S1: handle timeout"],
        "by":"minion","at":"2023-11-14T22:13:20Z"}"#;
    let old: MissionReview = serde_json::from_str(review_json).unwrap();
    assert_eq!(
        (old.verdict, old.effective_verdict()),
        (V::NeedsWork, V::NeedsWork)
    );
    assert!(old.lenses.is_empty() && old.disagreements.is_empty());
    assert_eq!(old.plan_revision, None);
    assert!(!old.is_five_lens());
    let mission_json = format!(
        r#"{{"id":"6F9619FF-8B86-D011-B42D-00C04FC964FF","title":"Legacy Mission","goal":"Keep working","phase":"approve",
        "stages":[{{"id":"11111111-1111-1111-1111-111111111111","title":"S1","brief":"brief"}}],"review":{review_json}}}"#
    );
    let m: Mission = serde_json::from_str(&mission_json).unwrap();
    assert_eq!(m.plan_revision, None);
    assert!(m.is_reviewed());
    assert_eq!(m.check_approval(true, false), Ok(()));

    let mut w = submitted(true);
    review(
        &mut w,
        ReviewDraft::flat(RunBy::Minion, "pass", "Legacy flat pass"),
    );
    let kept = w.m.review.clone().unwrap();
    assert_eq!(kept.effective_verdict(), V::Pass);
    assert_eq!(
        kept.plan_revision,
        Some(1),
        "it is about the current revision"
    );
    assert_eq!(w.m.check_approval(true, false), Ok(()));
}

#[test]
fn a_lens_review_must_name_its_revision() {
    let mut w = submitted(true);
    submit(&mut w);
    let unnamed = refused(&mut w, draft(None, "pass", five("pass")));
    has(
        &unnamed,
        &["requires `plan_revision` (current plan_revision is 2)"],
    );
    let mut six = five("pass");
    six.push(lens("product", "pass"));
    has(
        &refused(&mut w, draft(Some(2), "pass", six)),
        &["At most 5 lenses", "(got 6)"],
    );
}

#[test]
fn a_lens_saved_twice_shows_once_and_the_worst_opens_first() {
    let json = r#"{"verdict": "pass", "summary": "Edited by hand", "findings": [], "by": "minion",
        "at": "2023-11-14T22:13:20Z", "planRevision": 1, "lenses": [
            {"lens": "product", "verdict": "pass", "summary": "Old product"},
            {"lens": "product", "verdict": "needs_work", "summary": "Latest product", "findings": ["Updated note"]},
            {"lens": "security", "verdict": "blocked", "summary": "Auth hole"}
        ]}"#;
    let saved: MissionReview = serde_json::from_str(json).unwrap();
    let [product, security] = saved.ordered_lenses()[..] else {
        panic!("two lenses")
    };
    assert_eq!(
        (product.lens, product.summary.as_str()),
        (L::Product, "Latest product")
    );
    assert_eq!(security.lens, L::Security);
    assert_eq!(saved.default_lens(), Some(L::Security));
}

#[test]
fn revisions_zero_and_one_are_accepted() {
    let mut w = submitted(true);
    for revision in [1, 0] {
        w.m.plan_revision = Some(revision);
        w.m.review = None;
        review(&mut w, draft(Some(revision.into()), "pass", five("pass")));
        let kept = w.m.review.clone().unwrap();
        assert_eq!(kept.plan_revision, Some(revision));
        assert!(kept.is_five_lens());
        assert_eq!(kept.effective_verdict(), V::Pass);
    }
}
