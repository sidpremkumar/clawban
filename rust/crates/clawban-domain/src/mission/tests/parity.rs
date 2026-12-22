//! The words are the Swift app's. `fixtures/extract.py` takes every string of its mission sources, and these tests
//! hold ours against them: labels one for one, and each piece of a message or refusal between two values,
//! both ways.

use std::collections::BTreeSet;

use super::super::acceptance::AcceptanceStatus;
use super::super::amendment::{AmendmentStatus, EscapeKind};
use super::super::build::StageStatus;
use super::super::checks::CheckKind;
use super::super::phase::{MissionAutonomy, MissionPhase};
use super::super::review::{MissionVerdict, ReviewLens};
use super::super::scoping::{ScopeLens, ScopeStatus};

const SWIFT_STRINGS: &str = include_str!("../fixtures/swift_strings.txt");
const SWIFT_LABELS: &str = include_str!("../fixtures/swift_labels.txt");

/// Swift's sentences that are not ours to say, under the reason for it.
const DEFERRED: &str = include_str!("../fixtures/deferred_strings.txt");

/// Refusals Swift has no words for, because its buttons are disabled or the call does nothing.
const NEW: &[&str] = &[
    " phase; this can't happen there.",
    "That question isn't waiting any more.",
    "That amendment isn't waiting any more.",
    " isn't there yet.",
    "\" has no such stage.",
    "There is no plan to approve.",
    "The review blocked this plan. It has to be revised first.",
    "The minion hasn't reviewed this plan yet.",
    "The board has no column to put the cards in.",
    "That card isn't a stage of \"",
    "\" that can start now.",
    // Asking for the closing checks again before the last request got through.
    "The closing checks of \"",
    "\" are being asked for already.",
];

/// The sources our words are in.
const OURS: [(&str, &str); 8] = [
    ("strings.rs", include_str!("../strings.rs")),
    ("briefs.rs", include_str!("../strings/briefs.rs")),
    ("building.rs", include_str!("../strings/building.rs")),
    ("checking.rs", include_str!("../strings/checking.rs")),
    ("mates.rs", include_str!("../strings/mates.rs")),
    ("notes.rs", include_str!("../strings/notes.rs")),
    ("planning.rs", include_str!("../strings/planning.rs")),
    ("refusals.rs", include_str!("../strings/refusals.rs")),
];

fn lines(fixture: &str) -> impl Iterator<Item = &str> {
    fixture.lines().filter(|l| !l.starts_with('#'))
}

/// The Swift texts, each split where a value goes.
fn swift() -> Vec<Vec<String>> {
    lines(SWIFT_STRINGS)
        .map(|line| {
            let (_, text) = line.split_once('\t').expect("a place and a text");
            unescaped(text).split("{}").map(str::to_owned).collect()
        })
        .collect()
}

fn unescaped(text: &str) -> String {
    text.replace("\\n", "\n").replace("\\\\", "\\")
}

/// Every string literal of a Rust source, each split where a value goes.
fn literals(source: &str) -> Vec<Vec<String>> {
    let mut out = Vec::new();
    let mut rest = source;
    while let Some(at) = rest.find(['"', '/', '\'']) {
        let tail = &rest[at..];
        if tail.starts_with("//") {
            rest = tail.split_once('\n').map_or("", |(_, after)| after);
        } else if let Some(after) = tail.strip_prefix("'\"'") {
            rest = after;
        } else if let Some(text) = tail.strip_prefix('"') {
            let (parts, after) = literal(text);
            out.push(parts);
            rest = after;
        } else {
            rest = &tail[1..];
        }
    }
    out
}

/// The pieces of the literal that `text` starts inside of, and what follows it.
fn literal(text: &str) -> (Vec<String>, &str) {
    let mut parts = vec![String::new()];
    let mut chars = text.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        let part = parts.last_mut().expect("never empty");
        match c {
            '"' => return (parts, &text[at + 1..]),
            '\\' => match chars.next().expect("something is escaped").1 {
                '\n' => while chars.next_if(|(_, c)| c.is_whitespace()).is_some() {},
                'n' => part.push('\n'),
                other => part.push(other),
            },
            '{' | '}' if chars.next_if(|(_, next)| *next == c).is_some() => part.push(c),
            '{' => {
                while chars.next().is_some_and(|(_, c)| c != '}') {}
                parts.push(String::new());
            }
            _ => part.push(c),
        }
    }
    panic!("a literal that never ends")
}

#[test]
fn every_label_is_swifts() {
    let mut ours = BTreeSet::new();
    let mut add = |name: &str, var: &str, raw: &str, label: &str| {
        ours.insert([name, var, raw, label].join("\t"));
    };
    macro_rules! labels {
        ($($name:literal $var:literal $kind:ident $label:ident;)+) => {
            $(for value in $kind::ALL { add($name, $var, value.as_str(), value.$label()); })+
        };
    }
    labels! {
        "MissionPhase" "label" MissionPhase label;
        "MissionAutonomy" "label" MissionAutonomy label;
        "StageStatus" "label" StageStatus label;
        "MissionVerdict" "label" MissionVerdict label;
        "MissionReviewLens" "label" ReviewLens label;
        "MissionReviewLens" "shortLabel" ReviewLens short_label;
        "MissionCheckKind" "label" CheckKind label;
        "MissionScopeLens" "label" ScopeLens label;
        "MissionScopeLens" "shortLabel" ScopeLens short_label;
        "MissionScopeStatus" "label" ScopeStatus label;
        "MissionAcceptanceStatus" "label" AcceptanceStatus label;
        "MissionAmendmentStatus" "label" AmendmentStatus label;
        "MissionEscapeKind" "label" EscapeKind label;
    }
    let swift: BTreeSet<String> = lines(SWIFT_LABELS).map(str::to_owned).collect();
    assert_eq!(ours, swift);
}

/// Whether `text` is in one of the pieces, or spans up to four of them end to end.
fn is_said(text: &str, pieces: &BTreeSet<String>) -> bool {
    pieces.iter().any(|p| p.contains(text))
        || splits(text).any(|(head, tail)| {
            pieces.iter().any(|p| p.ends_with(head)) && follows(tail, pieces, 3)
        })
}

/// Whether `text` starts at the start of a piece and goes on through at most `more` of them.
fn follows(text: &str, pieces: &BTreeSet<String>, more: usize) -> bool {
    pieces.iter().any(|p| p.starts_with(text))
        || more > 1
            && splits(text)
                .any(|(head, tail)| pieces.contains(head) && follows(tail, pieces, more - 1))
}

fn splits(text: &str) -> impl Iterator<Item = (&str, &str)> {
    text.char_indices().skip(1).map(|(at, _)| text.split_at(at))
}

#[test]
fn every_word_of_ours_is_swifts() {
    let swift: BTreeSet<String> = swift().into_iter().flatten().collect();
    let ours = OURS.iter().flat_map(|(_, source)| literals(source));
    let new: BTreeSet<String> = ours.flatten().filter(|p| !is_said(p, &swift)).collect();
    assert_eq!(new, NEW.iter().map(|s| (*s).to_owned()).collect());
}

#[test]
fn no_word_of_swifts_is_missing() {
    let ours = OURS.iter().flat_map(|(_, source)| literals(source));
    let ours: BTreeSet<String> = ours.flatten().collect();
    let is_sentence = |piece: &str| piece.len() > 12 && piece.contains(' ');
    let missing: BTreeSet<String> = swift()
        .into_iter()
        .flatten()
        .filter(|p| is_sentence(p) && !is_said(p, &ours))
        .collect();
    let deferred: BTreeSet<String> = lines(DEFERRED).map(unescaped).collect();
    assert_eq!(missing, deferred);
}
