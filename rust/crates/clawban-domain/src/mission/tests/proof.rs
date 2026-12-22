//! From `MissionTests`: a stage's proof, recorded by the mate or taken from its pull request.

use super::super::MissionPhase;
use super::super::phase::MissionAutonomy;
use super::super::plan::MissionStage;
use super::super::proof::{ProofDraft, ProofSource, StageProof, captured};
use super::super::step::MissionEvent;
use super::super::strings::building;
use super::world::{NOW, World, has, lacks, proof_of, url};
use crate::ids::StageId;
use crate::pr::PrState::{Merged, Open};
use crate::time::Span;

const SHA1: &str = "abc1234567890abcdef1234567890abcdef12345";
const SHA2: &str = "def5678901234567890abcdef1234567890abcde";

fn building() -> World {
    World::building(MissionAutonomy::PauseEachStage)
}

fn text(w: &World, stage: usize) -> Option<&str> {
    w.m.stages[stage].shown_proof().map(|p| p.text.as_str())
}

fn recorded(w: &mut World, draft: ProofDraft) {
    w.run(MissionEvent::ProofRecorded(draft)).unwrap();
}

#[test]
fn a_stages_proof_is_recorded_only_in_build() {
    let mut w = building();
    let s2 = || {
        MissionEvent::ProofRecorded(proof_of(
            "S2",
            "  Opened the trail, pressed Export; GPX opened. /tmp/s2.png  ",
        ))
    };
    w.run(s2()).unwrap();
    assert_eq!(
        text(&w, 1),
        Some("Opened the trail, pressed Export; GPX opened. /tmp/s2.png")
    );
    assert_eq!(w.m.stages[1].shown_proof().unwrap().proved_at, Some(NOW));
    assert_eq!(text(&w, 0), None);

    let card = Some(w.card(0).id);
    recorded(
        &mut w,
        ProofDraft {
            card,
            proof: "Saw it work, /tmp/s1.png".to_owned(),
            ..ProofDraft::default()
        },
    );
    assert!(text(&w, 0).is_some());
    let no_such = w.refused(MissionEvent::ProofRecorded(proof_of("S9", "x")));
    has(&no_such, &["has no stage \"S9\"; its stages are S1 to S3."]);
    let which = ProofDraft {
        proof: "x".to_owned(),
        ..ProofDraft::default()
    };
    has(
        &w.refused(MissionEvent::ProofRecorded(which)),
        &["Which stage?"],
    );

    w.m.phase = MissionPhase::Planning;
    has(&w.refused(s2()), &["is in the Plan phase"]);
}

#[test]
fn proof_is_taken_from_the_pull_request_once_and_the_checkpoint_says_so() {
    let mut w = building();
    let said = "1. Opened Trail 4 and pressed Export.\n2. The GPX opened.\n![Result](https://example.com/s1.png)";
    w.read_pr(0, Some(said), None);
    w.pr(0, Open);
    w.deliver();
    let proof = w.m.stages[0].shown_proof().unwrap();
    assert_eq!(proof.text, said);
    assert_eq!(proof.source, ProofSource::PullRequest);
    assert_eq!(proof.source.as_str(), "pr");
    assert_eq!(proof.proved_at, Some(NOW));
    assert_eq!(text(&w, 1), None);

    assert_eq!(w.sent.len(), 1);
    has(w.last(), &["taken from the PR description"]);
    lacks(w.last(), &["No proof is recorded"]);
    assert_eq!(w.capture(), 0, "the same text again changes nothing");
    w.deliver();
    assert_eq!(w.sent.len(), 1);
}

#[test]
fn a_pull_request_without_a_proof_section_leaves_it_missing() {
    let mut w = building();
    w.read_pr(0, None, None);
    w.pr(0, Open);
    w.deliver();
    assert_eq!(text(&w, 0), None);
    has(w.last(), &["No proof is recorded"]);
}

#[test]
fn the_mates_proof_is_never_replaced() {
    let mut w = building();
    recorded(&mut w, proof_of("S1", "Captain saw it, /tmp/s1.png"));
    w.read_pr(0, Some("The agent's own words."), None);
    w.pr(0, Open);
    w.deliver();
    assert_eq!(text(&w, 0), Some("Captain saw it, /tmp/s1.png"));
    let source = w.m.stages[0].shown_proof().unwrap().source;
    assert_eq!(source, ProofSource::Coordinator);
    assert_eq!(source.as_str(), "mate");
    has(w.last(), &["proof is recorded"]);
    lacks(w.last(), &["taken from the PR"]);
    assert_eq!(w.capture(), 0);
}

#[test]
fn the_mate_can_replace_proof_taken_from_the_pull_request_and_it_then_stays() {
    let mut w = building();
    w.read_pr(0, Some("From the PR."), None);
    w.pr(0, Open);
    w.deliver();
    assert!(w.m.stages[0].proof_from_pr());
    recorded(&mut w, proof_of("S1", "Captain's own, /tmp/s1.png"));
    assert!(!w.m.stages[0].proof_from_pr());
    w.read_pr(0, Some("From the PR, edited."), None);
    assert_eq!(w.capture(), 0);
    assert_eq!(text(&w, 0), Some("Captain's own, /tmp/s1.png"));
}

#[test]
fn proof_from_the_pull_request_follows_edits_and_is_kept_when_the_section_goes() {
    let mut w = building();
    w.read_pr(0, Some("First take."), None);
    w.pr(0, Open);
    w.deliver();
    assert_eq!(text(&w, 0), Some("First take."));

    w.now = NOW + Span::seconds(500);
    w.read_pr(0, Some("Second take, with a video link."), None);
    w.deliver();
    let proof = w.m.stages[0].shown_proof().unwrap();
    assert_eq!(proof.text, "Second take, with a video link.");
    assert_eq!(proof.source, ProofSource::PullRequest);
    assert_eq!(proof.proved_at, Some(w.now));
    assert_eq!(w.sent.len(), 1, "an edit doesn't send the checkpoint again");

    for gone in [None, Some("")] {
        w.read_pr(0, gone, None);
        assert_eq!(w.capture(), 0);
        assert_eq!(text(&w, 0), Some("Second take, with a video link."));
        assert!(w.m.stages[0].proof_from_pr());
    }
}

#[test]
fn proof_is_only_taken_in_build() {
    let mut w = building();
    w.read_pr(0, Some("Saw it."), None);
    w.pr(0, Open);
    for phase in [MissionPhase::Planning, MissionPhase::Checks] {
        w.m.phase = phase;
        assert!(captured(&w.m, &w.site()).is_empty());
        assert_eq!(w.capture(), 0, "{phase:?}");
        assert_eq!(text(&w, 0), None);
    }
    w.m.phase = MissionPhase::Build;
    assert_eq!(w.capture(), 1);
    assert_eq!(text(&w, 0), Some("Saw it."));
}

#[test]
fn proof_goes_stale_only_when_an_open_pull_requests_head_moves() {
    let mut stage = MissionStage::new(StageId::random_from([1; 16]), "S1", "b");
    let stale = |s: &MissionStage, head| s.stale_diff(head);
    assert_eq!(stale(&stage, Some(SHA2)), None, "no proof");
    stage.proof = Some(StageProof {
        text: "Opened app and verified.".to_owned(),
        proved_at: None,
        source: ProofSource::Coordinator,
        head_sha: None,
        pr_url: None,
    });
    assert_eq!(stale(&stage, Some(SHA2)), None, "its commit isn't known");
    stage.proof.as_mut().unwrap().head_sha = Some(SHA1.to_owned());
    assert_eq!(
        stale(&stage, None),
        None,
        "the head isn't known, or it is merged or closed"
    );
    assert_eq!(stale(&stage, Some(SHA1)), None);
    assert_eq!(
        stale(&stage, Some("abc1234")),
        None,
        "the short form of the same commit"
    );
    let diff = stale(&stage, Some(SHA2));
    assert_eq!(diff.as_deref(), Some("abc1234 → def5678"));

    // Merged: the head no longer counts.
    let mut w = building();
    w.read_pr(0, Some("Saw it."), Some(SHA1));
    w.pr(0, Open);
    w.capture();
    w.read_pr(0, Some("Saw it."), Some(SHA2));
    let open_head = |w: &World| {
        super::super::proof::open_head(&w.m.stages[0], Some(w.card(0)), &w.site())
            .map(str::to_owned)
    };
    assert_eq!(open_head(&w).as_deref(), Some(SHA2));
    w.pr(0, Merged);
    assert_eq!(open_head(&w), None);
}

#[test]
fn taken_proof_is_pinned_to_its_commit_and_unchanged_text_never_moves_it() {
    let mut w = building();
    let first = "1. Opened app.\n2. Saw export.";
    let sha = |w: &World, i: usize| w.m.stages[i].proof_sha().map(str::to_owned);
    w.read_pr(0, Some(first), Some(SHA1));
    w.pr(0, Open);
    assert_eq!(w.capture(), 1);
    assert_eq!(sha(&w, 0).as_deref(), Some(SHA1));
    let from = w.m.stages[0].proof.as_ref().unwrap().pr_url.clone();
    assert_eq!(from, Some(url(0)));

    // A new commit without new proof: the old one stays pinned, and is stale.
    w.read_pr(0, Some(first), Some(SHA2));
    assert_eq!(w.capture(), 0);
    assert_eq!(sha(&w, 0).as_deref(), Some(SHA1));
    assert!(w.m.stages[0].stale_diff(Some(SHA2)).is_some());
    assert_eq!(
        w.continuable().unwrap().stages,
        [1],
        "stale proof doesn't block Continue"
    );

    w.read_pr(
        0,
        Some("1. Re-verified after fix.\n2. Saw export."),
        Some(SHA2),
    );
    assert_eq!(w.capture(), 1);
    assert_eq!(sha(&w, 0).as_deref(), Some(SHA2));
    assert_eq!(w.m.stages[0].stale_diff(Some(SHA2)), None);

    w.read_pr(1, Some("Verified S2."), None);
    w.pr(1, Open);
    assert_eq!(w.capture(), 1);
    assert_eq!(sha(&w, 1), None, "an unknown commit stays unknown");
    assert_eq!(w.m.stages[1].proof.as_ref().unwrap().pr_url, Some(url(1)));
    assert_eq!(w.m.stages[1].stale_diff(Some(SHA2)), None);
}

#[test]
fn recorded_proof_takes_the_given_commit_or_the_pull_requests() {
    let mut w = building();
    let cached = "111222333444555666777888999000aaabbbcccd";
    let given = "999888777666555444333222111000fffeeedddc";
    w.read_pr(0, None, Some(cached));
    w.pr(0, Open);
    recorded(&mut w, proof_of("S1", "Ran app, saw it work."));
    assert_eq!(w.m.stages[0].proof_sha(), Some(cached));
    assert_eq!(w.m.stages[0].proof.as_ref().unwrap().pr_url, Some(url(0)));
    let mut draft = proof_of("S1", "Re-ran on newer commit.");
    draft.head_sha = Some(given.to_owned());
    recorded(&mut w, draft);
    assert_eq!(w.m.stages[0].proof_sha(), Some(given));
}

#[test]
fn the_checkpoint_warns_of_stale_proof_on_an_open_pull_request_only() {
    let mut w = building();
    w.read_pr(0, Some("Verified on sha1."), Some(SHA1));
    w.pr(0, Open);
    assert_eq!(w.capture(), 1);
    w.read_pr(0, Some("Verified on sha1."), Some(SHA2));
    w.deliver();
    has(w.last(), &["Proof stale", "abc1234 → def5678"]);
    let merged = building::checkpoint(
        &w.m,
        0,
        &building::Checkpoint {
            pull: None,
            merged: true,
            next: None,
            statuses: &w.statuses(),
            open_head: None,
        },
    );
    lacks(&merged, &["Proof stale"]);
}
