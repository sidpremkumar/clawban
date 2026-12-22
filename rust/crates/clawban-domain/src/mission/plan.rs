//! The plan: its stages, submitting it for approval, approving it and sending it back.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use super::acceptance::{self, AcceptanceDraft};
use super::brief;
use super::digest;
use super::model::Mission;
use super::phase::MissionPhase;
use super::proof::StageProof;
use super::review::MissionVerdict;
use super::scoping::{self, ScopingDraft};
use super::site::Site;
use super::strings::refusals::{ApproveError, PlanError};
use super::text;
use super::validator;
pub use crate::board::mission_facts::stage_tag;
use crate::board::{Board, column::Column, column::ColumnRole};
use crate::card::Card;
use crate::ids::{CardId, InvalidId};
use crate::time::Timestamp;

/// Most stages in one plan. A bigger job is two missions.
pub const MAX_STAGES: usize = 12;
const SUMMARY_LIMIT: usize = 2000;
const MAX_DEFAULTS: usize = 30;

/// A stage of a plan. Its own id, so dependencies survive a stage being moved.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct StageId(CardId);

impl StageId {
    /// A new id from 16 random bytes.
    pub const fn random_from(bytes: [u8; 16]) -> Self {
        Self(CardId::random_from(bytes))
    }
}

impl fmt::Display for StageId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl FromStr for StageId {
    type Err = InvalidId;
    fn from_str(text: &str) -> Result<Self, InvalidId> {
        text.parse().map(Self)
    }
}

named_enum! {
    /// How big a stage is.
    pub enum StageSize {
        ExtraSmall = "XS",
        Small = "S",
        Medium = "M",
        Large = "L",
        ExtraLarge = "XL",
    }
}

/// One stage of a plan: one card, one pull request. Shown as S1, S2, … by position.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MissionStage {
    pub id: StageId,
    pub title: String,
    /// What the stage's agent gets as its card.
    pub brief: String,
    /// The card made for it when the user approved the plan.
    #[serde(rename = "cardID", default, skip_serializing_if = "Option::is_none")]
    pub card_id: Option<CardId>,
    /// What was shown working in the running app.
    #[serde(flatten)]
    pub proof: Option<StageProof>,
    /// When the coordinator was told its pull request is up.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checkpoint_at: Option<Timestamp>,
    /// When the user pressed Continue for it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub continued_at: Option<Timestamp>,
    /// When the coordinator was told it merged and what can start next.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merged_note_at: Option<Timestamp>,
    /// The stages it builds on. `None`, from before plans had dependencies, means every earlier stage; empty means
    /// none.
    #[serde(
        rename = "depStageIDs",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub deps: Option<Vec<StageId>>,
    /// The files it may write: globs relative to the repo, or `new: <path>`. `None` is unknown, so it never runs
    /// beside another stage.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub write_scopes: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<StageSize>,
}

impl MissionStage {
    /// A stage nothing more is known about.
    pub fn new(id: StageId, title: impl Into<String>, brief: impl Into<String>) -> Self {
        Self {
            id,
            title: title.into(),
            brief: brief.into(),
            card_id: None,
            proof: None,
            checkpoint_at: None,
            continued_at: None,
            merged_note_at: None,
            deps: None,
            write_scopes: None,
            size: None,
        }
    }

    /// The files it may write; empty when that isn't known.
    pub fn scopes(&self) -> &[String] {
        self.write_scopes.as_deref().unwrap_or(&[])
    }
}

/// A stage as the planner sent it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StageDraft {
    pub title: String,
    pub brief: String,
    /// Stage tags. When any stage of the plan has them, a stage without builds on nothing.
    pub deps: Option<Vec<String>>,
    pub write_scopes: Option<Vec<String>>,
    pub size: Option<String>,
}

/// A plan as the planner sent it. What is `None` stays as the mission has it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlanDraft {
    pub summary: String,
    pub stages: Vec<StageDraft>,
    pub agent_defaults: Option<Vec<String>>,
    pub scoping: Option<Vec<ScopingDraft>>,
    pub acceptance: Option<Vec<AcceptanceDraft>>,
}

/// What the coordinator assumed, tidied.
pub(super) fn agent_defaults(all: &[String]) -> Vec<String> {
    text::entries(all, MAX_DEFAULTS, usize::MAX)
}

impl Mission {
    /// Puts the plan up for approval, in place of the one before. The first problem found refuses it.
    pub(super) fn submit(&mut self, draft: &PlanDraft, site: &Site<'_>) -> Result<(), PlanError> {
        match self.phase {
            MissionPhase::Planning | MissionPhase::Approve => {}
            MissionPhase::Proposed => return Err(PlanError::NotStarted(self.title.clone())),
            _ => {
                return Err(PlanError::PastApproval {
                    title: self.title.clone(),
                    phase: self.phase,
                });
            }
        }
        if self.is_frozen() {
            return Err(PlanError::Frozen(self.title.clone()));
        }
        if !self.questions.is_empty() {
            return Err(PlanError::DecisionsWaiting(self.questions.len()));
        }
        let summary = draft.summary.trim();
        if summary.is_empty() {
            return Err(PlanError::NoSummary);
        }
        check_briefs(&draft.stages)?;
        let stages = validator::validate(&draft.stages, site.repo, |i| {
            StageId::random_from(site.bytes(i as u64))
        })?;
        let scoping = draft.scoping.as_deref().map(scoping::accept).transpose()?;
        let acceptance = match &draft.acceptance {
            Some(drafts) => Some(acceptance::accept(drafts, Some(stages.len()))?),
            None => {
                acceptance::recheck(&self.acceptance, stages.len())?;
                None
            }
        };

        self.plan = Some(text::first(summary, SUMMARY_LIMIT));
        self.plan_revision = Some(self.plan_revision.unwrap_or(0) + 1);
        self.stages = stages;
        if let Some(scoping) = scoping {
            self.scoping = scoping;
        }
        if let Some(acceptance) = acceptance {
            self.acceptance = acceptance;
        }
        if let Some(defaults) = &draft.agent_defaults {
            self.agent_defaults = agent_defaults(defaults);
        }
        self.phase = MissionPhase::Approve;
        self.clear_review();
        self.updated_at = site.now;
        Ok(())
    }

    fn clear_review(&mut self) {
        self.review = None;
        self.review_requested_at = None;
    }

    /// Back to Plan, keeping the stages to revise.
    pub(super) fn keep_planning(&mut self, now: Timestamp) {
        self.phase = MissionPhase::Planning;
        self.clear_review();
        self.updated_at = now;
    }

    /// The review of the current plan is in. A mission from before plans had revisions counts any review.
    pub fn is_reviewed(&self) -> bool {
        self.review
            .as_ref()
            .is_some_and(|r| self.plan_revision.is_none() || r.plan_revision == self.plan_revision)
    }

    fn is_blocked(&self) -> bool {
        self.review
            .as_ref()
            .is_some_and(|r| r.effective_verdict() == MissionVerdict::Blocked)
    }

    /// Whether the user may approve the plan. A board with a minion waits for its review unless the user goes ahead
    /// (`skip_review`); nobody goes ahead of a blocking one.
    pub fn check_approval(&self, has_minion: bool, skip_review: bool) -> Result<(), ApproveError> {
        if self.phase != MissionPhase::Approve || self.stages.is_empty() {
            return Err(ApproveError::NoPlan);
        }
        if self.is_blocked() {
            return Err(ApproveError::Blocked);
        }
        if has_minion && !skip_review && !self.is_reviewed() {
            return Err(ApproveError::ReviewPending);
        }
        Ok(())
    }

    /// The plan waits only on the minion's review, so the user is offered "Approve anyway".
    pub fn awaits_review(&self, has_minion: bool) -> bool {
        self.check_approval(has_minion, false) == Err(ApproveError::ReviewPending)
    }

    /// Freezes the plan and moves on to Build. Returns the new cards, one for each stage.
    pub(super) fn approve(
        &mut self,
        skip_review: bool,
        site: &Site<'_>,
    ) -> Result<Vec<Card>, ApproveError> {
        self.check_approval(site.board.minion.is_some(), skip_review)?;
        let column = first_column(site.board).ok_or(ApproveError::NoColumn)?;
        if self.stages.iter().any(|s| s.title.trim().is_empty()) {
            return Err(ApproveError::UntitledStage);
        }
        let bottom = site
            .cards
            .iter()
            .filter(|c| c.column_id == column.id && !c.pending_archive)
            .map(|c| c.sort_order)
            .max_by(f64::total_cmp)
            .map_or(0.0, |last| last + 1.0);
        let mut cards: Vec<Card> = Vec::with_capacity(self.stages.len());
        let mut order = bottom;
        for (i, stage) in self.stages.iter_mut().enumerate() {
            let mut card = Card::new(
                CardId::random_from(site.bytes(i as u64)),
                site.board.id,
                column.id,
                stage.title.trim(),
                site.now,
            );
            card.notes.clone_from(&stage.brief);
            card.sort_order = order;
            card.mission_id = Some(self.id);
            card.dirty = site.board.linear.is_some();
            order += 1.0;
            stage.card_id = Some(card.id);
            cards.push(card);
        }
        self.phase = MissionPhase::Build;
        self.original_plan_digest = Some(digest::original(self));
        self.effective_plan_digest = Some(digest::effective(self));
        self.frozen_at = Some(site.now);
        self.updated_at = site.now;
        Ok(cards)
    }
}

/// Where a mission's cards start: To do, else Backlog, else the first column shown.
fn first_column(board: &Board) -> Option<&Column> {
    board
        .column_for(ColumnRole::Todo)
        .or_else(|| board.column_for(ColumnRole::Backlog))
        .or_else(|| board.columns.iter().find(|c| !c.hidden))
}

/// Every stage has a title, a brief an agent can work from, and a Proof section in it.
fn check_briefs(stages: &[StageDraft]) -> Result<(), PlanError> {
    if stages.is_empty() {
        return Err(PlanError::NoStages);
    }
    if stages.len() > MAX_STAGES {
        return Err(PlanError::TooManyStages(stages.len()));
    }
    let (mut thin, mut unproven) = (Vec::new(), Vec::new());
    for (i, stage) in stages.iter().enumerate() {
        if stage.title.trim().is_empty() {
            return Err(PlanError::Untitled(stage_tag(i)));
        }
        if brief::is_thin(&stage.brief) {
            thin.push(stage_tag(i));
        } else if !brief::has_proof(&stage.brief) {
            unproven.push(stage_tag(i));
        }
    }
    if !thin.is_empty() {
        return Err(PlanError::ThinBriefs(thin));
    }
    if !unproven.is_empty() {
        return Err(PlanError::NoProofSection(unproven));
    }
    Ok(())
}
