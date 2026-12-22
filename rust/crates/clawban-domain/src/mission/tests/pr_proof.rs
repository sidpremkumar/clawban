//! From `PRProofTests`: which section of a pull request's description is its proof.

use super::super::proof::{SECTION_LIMIT, section};
use crate::color::HexColor;
use crate::pr::PrDetails;
use crate::pr::labels::Label;

fn proof(body: &str) -> Option<String> {
    section(Some(body))
}

#[track_caller]
fn is(body: &str, expected: &str) {
    assert_eq!(proof(body).as_deref(), Some(expected), "{body:?}");
}

#[test]
fn every_heading_level_counts() {
    for n in 1..=6 {
        let heading = "#".repeat(n);
        is(
            &format!("## Summary\nThe change.\n\n{heading} Proof\nSaw it work."),
            "Saw it work.",
        );
    }
    assert_eq!(
        proof("####### Proof\nSaw it work."),
        None,
        "seven #s isn't a heading"
    );
    assert_eq!(
        proof("##Proof\nSaw it work."),
        None,
        "no space after the #s"
    );
    assert_eq!(
        proof("    ## Proof\nSaw it work."),
        None,
        "four spaces in is code"
    );
    is("   ## Proof\nSaw it.", "Saw it.");
}

#[test]
fn heading_names_are_case_insensitive_and_bare() {
    for title in [
        "## PROOF",
        "## proof of work",
        "### Verification:",
        "## **Screenshots**",
        "## Verified ##",
        "## `Proof`",
    ] {
        is(&format!("{title}\nA"), "A");
    }
    assert_eq!(
        proof("## Proofreading\nA"),
        None,
        "only the whole title counts"
    );
    assert_eq!(proof("## Test plan\nRan the tests."), None);
}

#[test]
fn no_section_or_no_body() {
    assert_eq!(section(None), None);
    assert_eq!(proof(""), None);
    assert_eq!(
        proof("Just a description.\n\n## Summary\nThe change. Proof: none."),
        None
    );
}

#[test]
fn an_empty_section_is_no_proof() {
    assert_eq!(proof("## Proof\n\n## Notes\nSomething else."), None);
    assert_eq!(proof("## Proof\n   \n"), None);
    let hint = "## Proof\n<!-- Steps, what you saw, screenshots -->\n";
    assert_eq!(proof(hint), None, "a template's hint alone isn't proof");
    is("## Proof\n\n## Verification\nSaw it.", "Saw it.");
}

#[test]
fn the_first_section_wins() {
    is("## Proof\nFirst.\n## Verification\nSecond.", "First.");
}

#[test]
fn a_section_ends_at_a_same_or_higher_heading_and_keeps_lower_ones() {
    is(
        "## Proof\nA\n### Details\nB\n## Notes\nC",
        "A\n### Details\nB",
    );
    is("### Proof\nA\n# Title\nC", "A");
    is("## Proof\nA\n## Notes\nC", "A");
    is("# Summary\nx\n## Proof\nA\n\n- step\n", "A\n\n- step");
}

#[test]
fn a_heading_inside_a_code_fence_is_ignored() {
    is(
        "## Summary\n```\n## Proof\nnot this\n```\n## Proof\nreal",
        "real",
    );
    is(
        "## Proof\n```sh\n# run it\nmake run\n```\nSaw it.\n## Notes\nx",
        "```sh\n# run it\nmake run\n```\nSaw it.",
    );
    // Only the same fence closes it.
    is(
        "## Proof\n~~~\n## Notes\n```\nstill code\n~~~\nSaw it.\n## Notes\nx",
        "~~~\n## Notes\n```\nstill code\n~~~\nSaw it.",
    );
}

#[test]
fn html_comments_are_stripped() {
    is(
        "## Proof\n<!-- Describe the steps -->\n1. Opened Trail 4.",
        "1. Opened Trail 4.",
    );
    is(
        "## Proof\n<!--\nmulti\nline\n-->\nSaw it.\n<!-- ## Notes -->\nAnd more.",
        "Saw it.\n\nAnd more.",
    );
}

#[test]
fn links_are_kept_as_written() {
    let steps = "1. Pressed Export.\n![Result](https://github.com/demo/trailhead/assets/x.png)\nVideo: \
                 https://example.com/v.mp4";
    is(&format!("## Proof\n{steps}"), steps);
}

#[test]
fn windows_line_endings() {
    is(
        "## Summary\r\nx\r\n## Proof\r\nstep 1\r\nstep 2\r\n## Notes\r\ny",
        "step 1\nstep 2",
    );
    is("## Proof\rold mac\r## Notes\rz", "old mac");
}

#[test]
fn long_proof_is_capped() {
    let kept = proof(&format!("## Proof\n{}", "a".repeat(2000))).unwrap();
    assert_eq!(kept, format!("{}…", "a".repeat(SECTION_LIMIT)));
    let exact = "b".repeat(SECTION_LIMIT);
    is(&format!("## Proof\n{exact}"), &exact);
}

#[test]
fn details_decode_with_and_without_proof_text() {
    let mut read = PrDetails::open(
        41,
        "https://github.com/demo/trailhead/pull/41",
        "GPX writer",
    );
    let without = serde_json::to_string(&read).unwrap();
    assert!(!without.contains("proofText") && !without.contains("headSHA"));
    let old: PrDetails = serde_json::from_str(&without).unwrap();
    assert_eq!(
        (old.number, &old.proof_text, &old.head_sha),
        (41, &None, &None)
    );
    assert!(!without.contains("labels") && old.labels.is_empty());
    read.proof_text = Some("Saw it.".to_owned());
    read.labels = vec![Label {
        name: "bug".to_owned(),
        color: HexColor::parse("d73a4a"),
        description: String::new(),
    }];
    let json = serde_json::to_string(&read).unwrap();
    assert_eq!(serde_json::from_str::<PrDetails>(&json).unwrap(), read);
}

#[test]
fn the_head_commit_survives_a_save() {
    let mut read = PrDetails::open(42, "https://github.com/demo/trailhead/pull/42", "Export");
    read.head_sha = Some("def5678901234567890abcdef1234567890abcde".to_owned());
    let json = serde_json::to_string(&read).unwrap();
    let back: PrDetails = serde_json::from_str(&json).unwrap();
    assert_eq!(back.head_sha, read.head_sha);
}
