//! Changes to an approved plan. A coordinator can only propose one; the user approves or rejects it. Also escapes:
//! what a build turned up that the planning missed.

use serde::{Deserialize, Serialize};

use super::acceptance::{AcceptanceItem, AcceptanceStatus, TEXT_LIMIT, is_id, stage_tag as tag_of};
use super::digest;
use super::model::{Mission, long_ago};
use super::phase::MissionPhase;
use super::plan::{MAX_STAGES, StageId, stage_tag};
use super::site::Site;
use super::strings::refusals::{AmendmentError, EscapeError};
use super::text;
use crate::ids::CardId;
use crate::time::Timestamp;

/// Most amendments to one plan.
pub const MAX_AMENDMENTS: usize = 30;
/// Most criteria one amendment replaces.
pub const MAX_SUPERSEDED: usize = 20;
/// Most escapes kept for one mission.
pub const MAX_ESCAPES: usize = 50;
/// Most characters in a brief an amendment puts in place.
pub const BRIEF_LIMIT: usize = 16_000;
const REASON_LIMIT: usize = 1000;
const SUMMARY_LIMIT: usize = 500;
const ESCAPE_LIMIT: usize = 800;

named_enum! {
    /// Whether the user has decided on an amendment.
    pub enum AmendmentStatus {
        Pending = "pending",
        Approved = "approved",
        Rejected = "rejected",
    }
}

/// A criterion replaced by another.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AcceptanceSupersession {
    // In alphabetical order, as the plan digest needs them.
    pub id: String,
    pub proof_signal: String,
    #[serde(rename = "replacementID")]
    pub replacement_id: String,
    pub replacement_text: String,
    pub stage_tag: String,
}

/// A stage's brief replaced by another.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StageBriefUpdate {
    pub stage_tag: String,
    pub brief: String,
}

/// A change to the approved plan.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MissionAmendment {
    /// Counted from 1. Approved amendments apply in this order, whatever order they were approved in.
    pub seq: u32,
    pub reason: String,
    #[serde(default)]
    pub affected_stages: Vec<String>,
    pub summary: String,
    #[serde(
        rename = "supersedesAC",
        default,
        skip_serializing_if = "Vec::is_empty"
    )]
    pub supersedes: Vec<AcceptanceSupersession>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub updated_briefs: Vec<StageBriefUpdate>,
    #[serde(default = "waiting")]
    pub status: AmendmentStatus,
    #[serde(default = "long_ago")]
    pub proposed_at: Timestamp,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approved_at: Option<Timestamp>,
}

const fn waiting() -> AmendmentStatus {
    AmendmentStatus::Pending
}

impl MissionAmendment {
    /// The user approved it.
    pub fn is_approved(&self) -> bool {
        self.status == AmendmentStatus::Approved && self.approved_at.is_some()
    }
}

/// A replacement for a criterion as the coordinator sent it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SupersessionDraft {
    pub id: String,
    pub replacement_id: String,
    pub replacement_text: String,
    pub stage: String,
    pub proof_signal: String,
}

/// An amendment as the coordinator sent it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AmendmentDraft {
    pub reason: String,
    pub affected_stages: Vec<String>,
    pub summary: String,
    pub supersedes: Vec<SupersessionDraft>,
    /// Stage tag and brief.
    pub updated_briefs: Vec<(String, String)>,
}

named_enum! {
    /// What kind of planning missed it.
    pub enum EscapeKind {
        Scope = "scope",
        Design = "design",
        Plan = "plan",
    }
}

/// Something the planning missed, found during a stage's build.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MissionEscape {
    pub id: EscapeId,
    pub stage_tag: String,
    pub kind: EscapeKind,
    pub description: String,
    #[serde(default = "long_ago")]
    pub recorded_at: Timestamp,
}

/// An escape.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct EscapeId(StageId);

/// An escape as the coordinator sent it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EscapeDraft {
    pub stage: String,
    pub kind: String,
    pub description: String,
}

impl Mission {
    /// The amendments waiting for the user.
    pub fn pending_amendments(&self) -> impl Iterator<Item = &MissionAmendment> {
        self.amendments
            .iter()
            .filter(|a| a.status == AmendmentStatus::Pending)
    }

    /// The amendments the user approved, in the order they apply.
    pub fn approved_amendments(&self) -> Vec<&MissionAmendment> {
        let mut all: Vec<&MissionAmendment> =
            self.amendments.iter().filter(|a| a.is_approved()).collect();
        all.sort_by_key(|a| a.seq);
        all
    }

    /// The user approved a change to this stage.
    pub fn has_approved_amendment(&self, stage: usize) -> bool {
        let tag = stage_tag(stage);
        self.approved_amendments()
            .iter()
            .any(|a| a.affected_stages.iter().any(|s| text::same(s, &tag)))
    }

    /// Whether `card` may leave the mission: a stage's card stays once the plan is approved, until the user approves
    /// an amendment to that stage.
    pub fn check_detach(&self, card: CardId, card_title: &str) -> Result<(), AmendmentError> {
        let stage = self.stages.iter().position(|s| s.card_id == Some(card));
        match stage {
            Some(i) if self.is_frozen() && !self.has_approved_amendment(i) => {
                Err(AmendmentError::StageCard {
                    tag: stage_tag(i),
                    card: card_title.to_owned(),
                })
            }
            _ => Ok(()),
        }
    }

    /// Adds a proposed amendment for the user to decide on.
    pub(super) fn propose_amendment(
        &mut self,
        draft: &AmendmentDraft,
        now: Timestamp,
    ) -> Result<MissionAmendment, AmendmentError> {
        if !self.is_frozen() {
            return Err(AmendmentError::NotFrozen(self.title.clone()));
        }
        if self.phase != MissionPhase::Build {
            return Err(AmendmentError::NotBuilding {
                title: self.title.clone(),
                phase: self.phase,
            });
        }
        if self.amendments.len() >= MAX_AMENDMENTS {
            return Err(AmendmentError::TooMany(self.title.clone()));
        }
        let reason = draft.reason.trim();
        if reason.is_empty() {
            return Err(AmendmentError::NoReason);
        }
        let summary = draft.summary.trim();
        if summary.is_empty() {
            return Err(AmendmentError::NoSummary);
        }
        if draft.affected_stages.is_empty() {
            return Err(AmendmentError::NoStages);
        }
        if draft.affected_stages.len() > MAX_STAGES {
            return Err(AmendmentError::TooManyStages(draft.affected_stages.len()));
        }
        let count = Some(self.stages.len());
        let mut affected: Vec<String> = Vec::new();
        for raw in &draft.affected_stages {
            let tag = tag_of(raw, count)?;
            if !affected.contains(&tag) {
                affected.push(tag);
            }
        }
        let amendment = MissionAmendment {
            seq: self.amendments.iter().map(|a| a.seq).max().unwrap_or(0) + 1,
            reason: text::first(reason, REASON_LIMIT),
            affected_stages: affected,
            summary: text::first(summary, SUMMARY_LIMIT),
            supersedes: self.accept_supersessions(&draft.supersedes)?,
            updated_briefs: self.accept_briefs(&draft.updated_briefs)?,
            status: AmendmentStatus::Pending,
            proposed_at: now,
            approved_at: None,
        };
        self.amendments.push(amendment.clone());
        self.updated_at = now;
        Ok(amendment)
    }

    fn accept_supersessions(
        &self,
        drafts: &[SupersessionDraft],
    ) -> Result<Vec<AcceptanceSupersession>, AmendmentError> {
        if drafts.len() > MAX_SUPERSEDED {
            return Err(AmendmentError::TooManySuperseded(drafts.len()));
        }
        // The pending amendment that already has something to do with a criterion.
        let pending = |named: &dyn Fn(&AcceptanceSupersession) -> bool| {
            self.pending_amendments()
                .find(|a| a.supersedes.iter().any(named))
                .map(|a| a.seq)
        };
        let mut out: Vec<AcceptanceSupersession> = Vec::with_capacity(drafts.len());
        for draft in drafts {
            let old = draft.id.trim();
            let target = self
                .acceptance
                .iter()
                .find(|a| a.is(old))
                .ok_or_else(|| AmendmentError::UnknownCriterion(old.to_owned()))?;
            let id = target.id.clone();
            if target.status == AcceptanceStatus::Superseded {
                return Err(AmendmentError::AlreadySuperseded {
                    id,
                    by: target.superseded_by.clone(),
                });
            }
            if let Some(seq) = pending(&|s| text::same(&s.id, &id)) {
                return Err(AmendmentError::TargetPending { id, seq });
            }
            if out.iter().any(|s| s.id == id) {
                return Err(AmendmentError::RepeatedTarget(id));
            }
            let new = draft.replacement_id.trim().to_owned();
            if !is_id(&new) {
                return Err(AmendmentError::InvalidReplacement(new));
            }
            let taken = self.acceptance.iter().any(|a| a.is(&new))
                || out.iter().any(|s| text::same(&s.replacement_id, &new));
            if taken {
                return Err(AmendmentError::ReplacementTaken(new));
            }
            if let Some(seq) = pending(&|s| text::same(&s.replacement_id, &new)) {
                return Err(AmendmentError::ReplacementPending { id: new, seq });
            }
            let words = draft.replacement_text.trim();
            if words.is_empty() {
                return Err(AmendmentError::NoReplacementText(id));
            }
            let stage_tag = tag_of(&draft.stage, Some(self.stages.len()))?;
            let signal = draft.proof_signal.trim();
            if signal.is_empty() {
                return Err(AmendmentError::NoReplacementSignal(id));
            }
            out.push(AcceptanceSupersession {
                id,
                proof_signal: text::first(signal, TEXT_LIMIT),
                replacement_id: new,
                replacement_text: text::first(words, TEXT_LIMIT),
                stage_tag,
            });
        }
        Ok(out)
    }

    fn accept_briefs(
        &self,
        drafts: &[(String, String)],
    ) -> Result<Vec<StageBriefUpdate>, AmendmentError> {
        if drafts.len() > MAX_STAGES {
            return Err(AmendmentError::TooManyBriefs(drafts.len()));
        }
        let mut out: Vec<StageBriefUpdate> = Vec::with_capacity(drafts.len());
        for (stage, brief) in drafts {
            let tag = tag_of(stage, Some(self.stages.len()))?;
            if out.iter().any(|u| u.stage_tag == tag) {
                return Err(AmendmentError::RepeatedBrief(tag));
            }
            let brief = brief.trim();
            if brief.is_empty() {
                return Err(AmendmentError::EmptyBrief(tag));
            }
            let length = brief.chars().count();
            if length > BRIEF_LIMIT {
                return Err(AmendmentError::LongBrief { tag, length });
            }
            out.push(StageBriefUpdate {
                stage_tag: tag,
                brief: brief.to_owned(),
            });
        }
        Ok(out)
    }

    /// The user's answer to a pending amendment. Returns it, and the notes to put on each card whose brief it
    /// settles. `None` when no such amendment waits.
    pub(super) fn resolve_amendment(
        &mut self,
        seq: u32,
        approved: bool,
        now: Timestamp,
    ) -> Option<(MissionAmendment, Vec<(CardId, String)>)> {
        let index = self
            .amendments
            .iter()
            .position(|a| a.seq == seq && a.status == AmendmentStatus::Pending)?;
        self.updated_at = now;
        if !approved {
            self.amendments[index].status = AmendmentStatus::Rejected;
            return Some((self.amendments[index].clone(), Vec::new()));
        }
        self.amendments[index].status = AmendmentStatus::Approved;
        self.amendments[index].approved_at = Some(now);
        // All of them again, in order: approving #1 after #2 ends the same as #1 before #2.
        let applied: Vec<MissionAmendment> =
            self.approved_amendments().into_iter().cloned().collect();
        self.apply_supersessions(&applied);
        let notes = self.apply_briefs(&applied);
        self.effective_plan_digest = Some(digest::effective(self));
        Some((self.amendments[index].clone(), notes))
    }

    fn apply_supersessions(&mut self, approved: &[MissionAmendment]) {
        let all: Vec<&AcceptanceSupersession> =
            approved.iter().flat_map(|a| &a.supersedes).collect();
        if all.is_empty() {
            return;
        }
        // Replacements already there keep their evidence, but take their place in order again.
        let (mut kept, mut items): (Vec<AcceptanceItem>, Vec<AcceptanceItem>) =
            std::mem::take(&mut self.acceptance)
                .into_iter()
                .partition(|a| all.iter().any(|s| a.is(&s.replacement_id)));
        for s in all {
            if let Some(old) = items.iter_mut().find(|a| a.is(&s.id)) {
                old.status = AcceptanceStatus::Superseded;
                old.superseded_by = Some(s.replacement_id.clone());
            }
            if items.iter().any(|a| a.is(&s.replacement_id)) {
                continue;
            }
            let there = kept.iter().position(|a| a.is(&s.replacement_id));
            items.push(there.map_or_else(
                || {
                    AcceptanceItem::new(
                        s.replacement_id.clone(),
                        s.replacement_text.clone(),
                        s.stage_tag.to_uppercase(),
                        s.proof_signal.clone(),
                    )
                },
                |i| kept.remove(i),
            ));
        }
        self.acceptance = items;
    }

    fn apply_briefs(&mut self, approved: &[MissionAmendment]) -> Vec<(CardId, String)> {
        let mut notes = Vec::new();
        for (i, stage) in self.stages.iter_mut().enumerate() {
            let tag = stage_tag(i);
            let last = approved
                .iter()
                .flat_map(|a| &a.updated_briefs)
                .rfind(|u| text::same(&u.stage_tag, &tag));
            if let Some(update) = last {
                stage.brief.clone_from(&update.brief);
                notes.extend(stage.card_id.map(|card| (card, update.brief.clone())));
            }
        }
        notes
    }

    /// Adds what the build turned up. All of them, or none when one doesn't hold up.
    pub(super) fn record_escapes(
        &mut self,
        drafts: &[EscapeDraft],
        site: &Site<'_>,
    ) -> Result<(), EscapeError> {
        let there = self.escapes.len();
        if there + drafts.len() > MAX_ESCAPES {
            return Err(EscapeError::TooMany {
                there,
                added: drafts.len(),
            });
        }
        let count = Some(self.stages.len()).filter(|n| *n > 0);
        let mut added = Vec::with_capacity(drafts.len());
        for (n, draft) in (0_u64..).zip(drafts) {
            let stage_tag = tag_of(&draft.stage, count)?;
            let kind = EscapeKind::parse(draft.kind.trim()).ok_or(EscapeError::UnknownKind)?;
            let description = text::trimmed(&draft.description, ESCAPE_LIMIT);
            if description.is_empty() {
                return Err(EscapeError::NoDescription);
            }
            added.push(MissionEscape {
                id: EscapeId(StageId::random_from(site.bytes(n))),
                stage_tag,
                kind,
                description,
                recorded_at: site.now,
            });
        }
        self.escapes.extend(added);
        self.updated_at = site.now;
        Ok(())
    }
}
