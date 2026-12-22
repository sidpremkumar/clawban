//! The review of a submitted plan: a verdict for each of the five lenses, and what they add up to.

use serde::{Deserialize, Serialize};

use super::checks::RunBy;
use super::strings::refusals::ReviewError;
use super::text;
use crate::time::Timestamp;

/// Most disagreements between lenses kept with one review.
pub const MAX_DISAGREEMENTS: usize = 10;
/// Most findings kept for a whole review, and for one lens.
const MAX_FINDINGS: usize = 12;
const MAX_LENS_FINDINGS: usize = 10;
const LINE_LIMIT: usize = 400;

named_enum! {
    /// What a reviewer made of the plan, least severe first.
    pub enum MissionVerdict {
        Pass = "pass",
        NeedsWork = "needs_work",
        Blocked = "blocked",
    }
}

named_enum! {
    /// The five ways a plan is read before the user approves it.
    pub enum ReviewLens {
        Product = "product",
        Architecture = "architecture",
        Design = "design",
        DevEx = "devex",
        Security = "security",
    }
}

/// What one lens found.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct LensVerdict {
    pub lens: ReviewLens,
    pub verdict: MissionVerdict,
    pub summary: String,
    #[serde(default)]
    pub findings: Vec<String>,
}

/// The review of one revision of the plan, by a thread that didn't write it when the board has a minion.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MissionReview {
    /// The reviewer's overall verdict. What counts is [`Self::effective_verdict`].
    pub verdict: MissionVerdict,
    pub summary: String,
    #[serde(default)]
    pub findings: Vec<String>,
    pub by: RunBy,
    #[serde(default = "super::model::long_ago")]
    pub at: Timestamp,
    /// One verdict per lens; empty for a review from before the lenses.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lenses: Vec<LensVerdict>,
    /// Where the lenses pull against each other.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub disagreements: Vec<String>,
    /// The plan revision it was written against.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan_revision: Option<u32>,
}

impl MissionReview {
    /// A flat review with nothing but a verdict.
    pub fn new(
        verdict: MissionVerdict,
        summary: impl Into<String>,
        by: RunBy,
        at: Timestamp,
    ) -> Self {
        Self {
            verdict,
            summary: summary.into(),
            findings: Vec::new(),
            by,
            at,
            lenses: Vec::new(),
            disagreements: Vec::new(),
            plan_revision: None,
        }
    }

    /// The most severe verdict given, overall or by any lens.
    pub fn effective_verdict(&self) -> MissionVerdict {
        self.lenses
            .iter()
            .map(|l| l.verdict)
            .fold(self.verdict, MissionVerdict::max)
    }

    /// Every lens gave its verdict, once each.
    pub fn is_five_lens(&self) -> bool {
        self.lenses.len() == ReviewLens::ALL.len()
            && ReviewLens::ALL
                .iter()
                .all(|lens| self.lens(*lens).is_some())
    }

    /// The first verdict given for `lens`.
    pub fn lens(&self, lens: ReviewLens) -> Option<&LensVerdict> {
        self.lenses.iter().find(|l| l.lens == lens)
    }

    /// The verdicts in the lenses' order. Saved data may repeat a lens: its last verdict is shown.
    pub fn ordered_lenses(&self) -> Vec<&LensVerdict> {
        ReviewLens::ALL
            .iter()
            .filter_map(|lens| self.lenses.iter().rfind(|l| l.lens == *lens))
            .collect()
    }

    /// The lens to open first: the most severe one that didn't pass, the first of equals.
    pub fn default_lens(&self) -> Option<ReviewLens> {
        self.ordered_lenses()
            .into_iter()
            .filter(|l| l.verdict != MissionVerdict::Pass)
            .rev()
            .max_by_key(|l| l.verdict)
            .map(|l| l.lens)
    }
}

/// A lens verdict as the reviewer sent it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LensDraft {
    pub lens: String,
    pub verdict: String,
    pub summary: String,
    pub findings: Vec<String>,
}

/// A review as the reviewer sent it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReviewDraft {
    pub by: RunBy,
    pub verdict: String,
    pub summary: String,
    pub findings: Vec<String>,
    /// `None` for a flat review. Given, it must cover all five lenses and name the plan revision.
    pub lenses: Option<Vec<LensDraft>>,
    pub disagreements: Vec<String>,
    pub plan_revision: Option<i64>,
}

impl ReviewDraft {
    /// A flat review.
    pub fn flat(by: RunBy, verdict: &str, summary: &str) -> Self {
        Self {
            by,
            verdict: verdict.to_owned(),
            summary: summary.to_owned(),
            findings: Vec::new(),
            lenses: None,
            disagreements: Vec::new(),
            plan_revision: None,
        }
    }

    /// The review to keep, if the draft holds up and was written against the current `revision` of the plan.
    pub(super) fn accept(
        &self,
        title: &str,
        revision: Option<u32>,
        now: Timestamp,
    ) -> Result<MissionReview, ReviewError> {
        let verdict = MissionVerdict::parse(&self.verdict).ok_or(ReviewError::UnknownVerdict)?;
        let summary = self.summary.trim();
        if summary.is_empty() {
            return Err(ReviewError::NoSummary);
        }
        let current = revision.unwrap_or(0);
        match self.plan_revision {
            None if self.lenses.is_some() => return Err(ReviewError::NoRevision { current }),
            Some(given) if given != i64::from(current) => {
                return Err(ReviewError::Stale {
                    given,
                    title: title.to_owned(),
                    current,
                });
            }
            _ => {}
        }
        Ok(MissionReview {
            verdict,
            summary: text::first(summary, LINE_LIMIT),
            findings: text::entries(&self.findings, MAX_FINDINGS, LINE_LIMIT),
            by: self.by,
            at: now,
            lenses: self
                .lenses
                .as_deref()
                .map(accept_lenses)
                .transpose()?
                .unwrap_or_default(),
            disagreements: text::entries(&self.disagreements, MAX_DISAGREEMENTS, LINE_LIMIT),
            plan_revision: revision,
        })
    }
}

/// All five lenses, each once, in order.
fn accept_lenses(drafts: &[LensDraft]) -> Result<Vec<LensVerdict>, ReviewError> {
    if drafts.len() > ReviewLens::ALL.len() {
        return Err(ReviewError::TooManyLenses(drafts.len()));
    }
    let mut out: Vec<LensVerdict> = Vec::with_capacity(drafts.len());
    for draft in drafts {
        let name = draft.lens.trim().to_lowercase();
        let lens = ReviewLens::parse(&name).ok_or(ReviewError::UnknownLens(name))?;
        if out.iter().any(|l| l.lens == lens) {
            return Err(ReviewError::RepeatedLens(lens));
        }
        let verdict = MissionVerdict::parse(draft.verdict.trim())
            .ok_or(ReviewError::UnknownLensVerdict(lens))?;
        let summary = draft.summary.trim();
        if summary.is_empty() {
            return Err(ReviewError::NoLensSummary(lens));
        }
        out.push(LensVerdict {
            lens,
            verdict,
            summary: text::first(summary, LINE_LIMIT),
            findings: text::entries(&draft.findings, MAX_LENS_FINDINGS, LINE_LIMIT),
        });
    }
    let missing: Vec<ReviewLens> = ReviewLens::ALL
        .iter()
        .copied()
        .filter(|lens| !out.iter().any(|l| l.lens == *lens))
        .collect();
    if !missing.is_empty() {
        return Err(ReviewError::MissingLenses(missing));
    }
    out.sort_by_key(|l| l.lens);
    Ok(out)
}
