//! Acceptance criteria: the `AC-1`, `AC-2`, … chain agreed with the plan. After approval an item only ever turns
//! passing, with evidence, or superseded, by an amendment the user approved.

use serde::{Deserialize, Serialize};

use super::proof::{Sha, stale_diff};
use super::strings::refusals::{AcceptanceError, StageTagError};
use super::text;
use crate::time::Timestamp;

/// Most criteria in one mission.
pub const MAX_ITEMS: usize = 40;
pub(super) const TEXT_LIMIT: usize = 500;

named_enum! {
    /// Where a criterion stands.
    pub enum AcceptanceStatus {
        Failing = "failing",
        Passing = "passing",
        Superseded = "superseded",
    }
}

/// One acceptance criterion.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AcceptanceItem {
    /// `AC-` and a name, compared without regard to case.
    pub id: String,
    pub text: String,
    /// The stage that has to meet it: "S2".
    pub stage_tag: String,
    /// What to look for in the proof.
    pub proof_signal: String,
    #[serde(default = "failing")]
    pub status: AcceptanceStatus,
    /// The criterion that took its place.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub superseded_by: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub evidence: Option<String>,
    /// The commit the evidence was seen on.
    #[serde(
        rename = "proofHeadSHA",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub proof_head_sha: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verified_at: Option<Timestamp>,
}

const fn failing() -> AcceptanceStatus {
    AcceptanceStatus::Failing
}

impl AcceptanceItem {
    /// A criterion nothing has met yet.
    pub fn new(
        id: impl Into<String>,
        text: impl Into<String>,
        stage_tag: impl Into<String>,
        proof_signal: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            text: text.into(),
            stage_tag: stage_tag.into(),
            proof_signal: proof_signal.into(),
            status: AcceptanceStatus::Failing,
            superseded_by: None,
            evidence: None,
            proof_head_sha: None,
            verified_at: None,
        }
    }

    /// Whether it goes by `id`, whatever the case.
    pub fn is(&self, id: &str) -> bool {
        text::same(&self.id, id)
    }

    /// "abc1234 → def5678" when it passed on a pull request that is still open and has moved on since. The commit is
    /// the item's own, else its stage's; `open_head` is the pull request's head while it's open.
    pub fn stale_diff(&self, stage_sha: Option<&str>, open_head: Option<&str>) -> Option<String> {
        let own = self
            .proof_head_sha
            .as_deref()
            .filter(|s| !s.trim().is_empty());
        (self.status == AcceptanceStatus::Passing)
            .then(|| stale_diff(own.or(stage_sha), open_head))
            .flatten()
    }

    /// Marks it met.
    pub(super) fn pass(&mut self, evidence: &str, sha: &Sha, now: Timestamp) {
        self.status = AcceptanceStatus::Passing;
        self.evidence = Some(evidence.to_owned());
        self.proof_head_sha = Some(sha.as_str().to_owned());
        self.verified_at = Some(now);
    }
}

/// A criterion as the planner sent it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AcceptanceDraft {
    pub id: String,
    pub text: String,
    pub stage: String,
    pub proof_signal: String,
    /// Only `failing` is allowed, and is what `None` means.
    pub status: Option<String>,
}

/// `AC-` and a name of letters, digits, `.`, `_` and `-`, starting with a letter or digit.
pub fn is_id(id: &str) -> bool {
    id.strip_prefix("AC-").is_some_and(|name| {
        name.starts_with(|c: char| c.is_ascii_alphanumeric()) && name.chars().all(is_id_char)
    })
}

/// A character a criterion's name may hold.
pub(super) const fn is_id_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-')
}

/// "S2" from "s2". `stages` is how many there are; `None` before the plan has any.
pub(super) fn stage_tag(raw: &str, stages: Option<usize>) -> Result<String, StageTagError> {
    let tag = raw.trim().to_uppercase();
    let number = tag
        .strip_prefix('S')
        .filter(|n| !n.starts_with('0') && n.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|n| n.parse::<usize>().ok())
        .ok_or_else(|| StageTagError::Invalid(raw.to_owned()))?;
    match stages {
        Some(count) if number > count => Err(StageTagError::Unknown { tag, count }),
        _ => Ok(tag),
    }
}

/// The criteria to keep, all failing: valid and unique ids, some text, a stage of the plan, and a proof signal.
pub fn accept(
    drafts: &[AcceptanceDraft],
    stages: Option<usize>,
) -> Result<Vec<AcceptanceItem>, AcceptanceError> {
    if drafts.len() > MAX_ITEMS {
        return Err(AcceptanceError::TooMany(drafts.len()));
    }
    let mut out: Vec<AcceptanceItem> = Vec::with_capacity(drafts.len());
    for draft in drafts {
        let id = draft.id.trim();
        let item = checked(
            &out,
            id,
            draft.text.trim(),
            &draft.stage,
            draft.proof_signal.trim(),
            stages,
        )?;
        if let Some(status) = text::filled(draft.status.as_deref())
            && status != AcceptanceStatus::Failing.as_str()
        {
            return Err(AcceptanceError::NotFailing {
                id: id.to_owned(),
                status,
            });
        }
        out.push(item);
    }
    Ok(out)
}

/// Whether the criteria a mission already has fit a plan of `stages` stages about to be submitted.
pub(super) fn recheck(items: &[AcceptanceItem], stages: usize) -> Result<(), AcceptanceError> {
    for (i, item) in items.iter().enumerate() {
        checked(
            &items[..i],
            &item.id,
            item.text.trim(),
            &item.stage_tag,
            item.proof_signal.trim(),
            Some(stages),
        )?;
        if item.status != AcceptanceStatus::Failing {
            return Err(AcceptanceError::AlreadyJudged {
                id: item.id.clone(),
                status: item.status,
            });
        }
    }
    Ok(())
}

fn checked(
    earlier: &[AcceptanceItem],
    id: &str,
    words: &str,
    stage: &str,
    signal: &str,
    stages: Option<usize>,
) -> Result<AcceptanceItem, AcceptanceError> {
    if !is_id(id) {
        return Err(AcceptanceError::InvalidId(id.to_owned()));
    }
    if earlier.iter().any(|e| e.is(id)) {
        return Err(AcceptanceError::RepeatedId(id.to_owned()));
    }
    if words.is_empty() {
        return Err(AcceptanceError::NoText(id.to_owned()));
    }
    let tag = stage_tag(stage, stages)?;
    if signal.is_empty() {
        return Err(AcceptanceError::NoSignal(id.to_owned()));
    }
    Ok(AcceptanceItem::new(
        id,
        text::first(words, TEXT_LIMIT),
        tag,
        text::first(signal, TEXT_LIMIT),
    ))
}
