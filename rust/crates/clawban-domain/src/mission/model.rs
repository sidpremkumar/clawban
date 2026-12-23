//! The mission itself: what is saved, and what can be read off it.

use serde::{Deserialize, Serialize};

use super::acceptance::AcceptanceItem;
use super::amendment::{MissionAmendment, MissionEscape};
use super::build;
use super::checks::{CheckKind, CheckState, MissionCheck};
use super::decisions::{MissionDecision, MissionQuestion};
use super::linear::MissionLinear;
use super::phase::{MissionAutonomy, MissionPhase};
use super::plan::MissionStage;
use super::review::MissionReview;
use super::scoping::ScopeCoverage;
use super::site::Site;
use super::strings::refusals::ProposeError;
use super::text;
use crate::board::mission_facts::{ContinueAsk, MissionAsk, MissionFacts};
use crate::board::{Board, column::ColumnRole};
use crate::card::Card;
use crate::coordinator::{HandoffDigest, MissionMate};
use crate::ids::{CanvasId, ColumnId, MissionId};
use crate::time::Timestamp;

/// Most missions a board keeps open at once.
pub const OPEN_LIMIT: usize = 8;
const TITLE_WORDS: usize = 6;
const TITLE_LIMIT: usize = 40;

/// A goal on one board: planned with the user, then built as cards.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Mission {
    pub id: MissionId,
    pub title: String,
    pub goal: String,
    #[serde(default = "proposed")]
    pub phase: MissionPhase,
    #[serde(default = "pausing")]
    pub autonomy: MissionAutonomy,
    /// A Linear milestone or project it follows, by name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub milestone: Option<String>,
    #[serde(default)]
    pub decisions: Vec<MissionDecision>,
    /// What the coordinator had to assume, until the user decides it.
    #[serde(default)]
    pub agent_defaults: Vec<String>,
    /// The decisions it waits on, first asked first.
    #[serde(default)]
    pub questions: Vec<MissionQuestion>,
    /// The coordinator's working notes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    /// The submitted plan in a few lines. Its stages become the cards.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan: Option<String>,
    /// Counts the plans submitted. `None` for a mission from before they were counted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan_revision: Option<u32>,
    #[serde(default)]
    pub stages: Vec<MissionStage>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review: Option<MissionReview>,
    /// When the minion was asked to review this plan.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review_requested_at: Option<Timestamp>,
    /// The closing checks, once it has reached them.
    #[serde(default)]
    pub checks: Vec<MissionCheck>,
    /// When the checks were asked for. `None` until the request got through, so a failed one is tried again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check_requested_at: Option<Timestamp>,
    /// The branch its cards' worktrees start from; `None` uses the board's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_branch: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub linear: Option<MissionLinear>,
    /// The user wants it mirrored to a Linear milestone.
    #[serde(default)]
    pub sync_to_linear: bool,
    /// Why syncing stopped by itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub linear_note: Option<String>,
    #[serde(rename = "canvasID", default, skip_serializing_if = "Option::is_none")]
    pub canvas_id: Option<CanvasId>,
    /// The thread that owns it. `None` until one starts; the captain looks after it until then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mate: Option<MissionMate>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scoping: Vec<ScopeCoverage>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub acceptance: Vec<AcceptanceItem>,
    /// The digest of the plan the user approved. Never changes once set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original_plan_digest: Option<String>,
    /// The same with the approved amendments applied.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effective_plan_digest: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frozen_at: Option<Timestamp>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub amendments: Vec<MissionAmendment>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub escapes: Vec<MissionEscape>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub handoff_digest: Option<HandoffDigest>,
    #[serde(default = "long_ago")]
    pub created_at: Timestamp,
    #[serde(default = "long_ago")]
    pub updated_at: Timestamp,
}

const fn proposed() -> MissionPhase {
    MissionPhase::Proposed
}

const fn pausing() -> MissionAutonomy {
    MissionAutonomy::PauseEachStage
}

/// The time given to something saved without one, by a build that didn't write it yet.
pub(super) const fn long_ago() -> Timestamp {
    Timestamp::from_unix(0)
}

/// A mission as a coordinator proposes it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MissionDraft {
    pub goal: String,
    pub title: Option<String>,
    pub autonomy: Option<MissionAutonomy>,
    pub milestone: Option<String>,
}

/// What came of proposing a mission.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Proposal<'m> {
    New(Box<Mission>),
    /// An open mission has this goal already.
    AlreadyThere(&'m Mission),
}

impl MissionDraft {
    /// The mission to add to a board that has `missions`. Nothing starts until the user says so.
    pub fn propose<'m>(
        &self,
        missions: &'m [Mission],
        board_name: &str,
        id: MissionId,
        now: Timestamp,
    ) -> Result<Proposal<'m>, ProposeError> {
        let goal = self.goal.trim();
        if goal.is_empty() {
            return Err(ProposeError::NoGoal);
        }
        let key = search_key(goal);
        let mut open = missions.iter().filter(|m| m.phase.is_open());
        if let Some(same) = open.clone().find(|m| search_key(&m.goal) == key) {
            return Ok(Proposal::AlreadyThere(same));
        }
        if open.by_ref().count() >= OPEN_LIMIT {
            return Err(ProposeError::TooMany(board_name.to_owned()));
        }
        let title = text::filled(self.title.as_deref()).unwrap_or_else(|| title_from(goal));
        let mut mission = Mission::new(id, title, goal, now);
        mission.autonomy = self.autonomy.unwrap_or(MissionAutonomy::PauseEachStage);
        mission.milestone = text::filled(self.milestone.as_deref());
        Ok(Proposal::New(Box::new(mission)))
    }
}

/// Changes to a mission's own words. What is `None` stays.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DetailsDraft {
    /// Blank leaves it as it is.
    pub title: Option<String>,
    /// Blank leaves it as it is.
    pub goal: Option<String>,
    /// Blank clears them.
    pub notes: Option<String>,
    pub agent_defaults: Option<Vec<String>>,
    /// Blank goes back to the board's.
    pub base_branch: Option<String>,
}

impl Mission {
    /// A proposed mission.
    pub fn new(
        id: MissionId,
        title: impl Into<String>,
        goal: impl Into<String>,
        now: Timestamp,
    ) -> Self {
        Self {
            id,
            title: title.into(),
            goal: goal.into(),
            phase: MissionPhase::Proposed,
            autonomy: MissionAutonomy::PauseEachStage,
            milestone: None,
            decisions: Vec::new(),
            agent_defaults: Vec::new(),
            questions: Vec::new(),
            notes: None,
            plan: None,
            plan_revision: None,
            stages: Vec::new(),
            review: None,
            review_requested_at: None,
            checks: Vec::new(),
            check_requested_at: None,
            base_branch: None,
            linear: None,
            sync_to_linear: false,
            linear_note: None,
            canvas_id: None,
            mate: None,
            scoping: Vec::new(),
            acceptance: Vec::new(),
            original_plan_digest: None,
            effective_plan_digest: None,
            frozen_at: None,
            amendments: Vec::new(),
            escapes: Vec::new(),
            handoff_digest: None,
            created_at: now,
            updated_at: now,
        }
    }

    /// The user approved the plan, so it only changes by amendment.
    pub fn is_frozen(&self) -> bool {
        self.original_plan_digest.is_some()
    }

    /// It can't go on without the user.
    pub fn is_waiting_on_user(&self) -> bool {
        matches!(self.phase, MissionPhase::Proposed | MissionPhase::Approve)
            || !self.questions.is_empty()
            || self.pending_amendments().next().is_some()
    }

    /// The build turned up something the plan didn't settle, and the user hasn't answered yet. It stays in Build: the
    /// cards already exist.
    pub fn is_replanning(&self) -> bool {
        self.phase == MissionPhase::Build && !self.questions.is_empty()
    }

    /// The step to highlight: Plan while it's replanning.
    pub fn shown_phase(&self) -> MissionPhase {
        if self.is_replanning() {
            MissionPhase::Planning
        } else {
            self.phase
        }
    }

    /// Its own mate, unless that has been settled.
    pub fn live_mate(&self) -> Option<&MissionMate> {
        self.mate.as_ref().filter(|m| !m.settled)
    }

    /// The closing check of this kind, once it has reached them.
    pub fn check(&self, kind: CheckKind) -> Option<&MissionCheck> {
        self.checks.iter().find(|c| c.kind == kind)
    }

    /// Both closing checks passed.
    pub fn all_checks_passed(&self) -> bool {
        !self.checks.is_empty()
            && self.checks.iter().all(|c| c.state == CheckState::Passed)
            && CheckKind::ALL.iter().all(|k| self.check(*k).is_some())
    }

    /// A closing check failed.
    pub fn any_check_failed(&self) -> bool {
        self.checks.iter().any(|c| c.state == CheckState::Failed)
    }

    /// The user may close it without waiting for every check to pass.
    pub fn can_finish_anyway(&self) -> bool {
        let unfinished = || {
            CheckKind::ALL
                .iter()
                .any(|k| !self.check(*k).is_some_and(MissionCheck::has_reported))
        };
        self.phase == MissionPhase::Checks && (self.any_check_failed() || unfinished())
    }

    /// Adds whichever closing check it lacks, in order: one that reached Checks in an older build may have none.
    pub(super) fn ensure_checks(&mut self) {
        for kind in CheckKind::ALL {
            if self.check(*kind).is_none() {
                self.checks.push(MissionCheck::new(*kind));
            }
        }
        self.checks.sort_by_key(|c| c.kind);
    }

    /// Changes its title, goal, notes, assumptions or branch.
    pub(super) fn edit(
        &mut self,
        draft: &DetailsDraft,
        now: Timestamp,
    ) -> Result<(), super::strings::refusals::DetailsError> {
        const NOTES_LIMIT: usize = 4000;
        let branch = draft.base_branch.as_deref().map(str::trim);
        if let Some(branch) = branch
            && !branch.is_empty()
            && !is_branch_name(branch)
        {
            return Err(super::strings::refusals::DetailsError::InvalidBranch(
                branch.to_owned(),
            ));
        }
        if let Some(goal) = text::filled(draft.goal.as_deref()) {
            self.goal = goal;
        }
        if let Some(title) = text::filled(draft.title.as_deref()) {
            self.title = title;
        }
        if let Some(notes) = &draft.notes {
            self.notes = text::filled(Some(notes)).map(|n| text::first(&n, NOTES_LIMIT));
        }
        if let Some(defaults) = &draft.agent_defaults {
            self.agent_defaults = super::plan::agent_defaults(defaults);
        }
        if let Some(branch) = branch {
            self.base_branch = text::filled(Some(branch));
        }
        self.updated_at = now;
        Ok(())
    }

    /// The mission as its board's rules see it.
    pub fn facts(&self, site: &Site<'_>) -> MissionFacts {
        let continue_ask = build::continue_ask(self, site).map(|wave| ContinueAsk {
            wave: wave.number,
            stages: wave.stages,
        });
        MissionFacts {
            questions: self
                .questions
                .iter()
                .map(|q| MissionAsk {
                    id: q.id,
                    question: q.question.clone(),
                    asked_at: q.asked_at,
                })
                .collect(),
            has_pending_amendment: self.pending_amendments().next().is_some(),
            continue_ask,
            stage_cards: self.stages.iter().map(|s| s.card_id).collect(),
            mate: self.mate.clone(),
            canvas_id: self.canvas_id.clone(),
            base_branch: self.base_branch.clone(),
            ..MissionFacts::new(
                self.id,
                self.title.clone(),
                self.goal.clone(),
                self.phase.standing(),
            )
        }
    }
}

/// Text with only its letters and digits, in lowercase: how titles, goals and questions are compared.
pub(super) fn search_key(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect()
}

/// A short name from a goal: its first words.
pub fn title_from(goal: &str) -> String {
    let words: Vec<&str> = goal.split_whitespace().take(TITLE_WORDS).collect();
    let words = words.join(" ");
    if words.chars().count() > TITLE_LIMIT {
        format!("{}…", text::first(&words, TITLE_LIMIT))
    } else {
        words
    }
}

/// The mission `name` stands for: its id, its title, or part of its title or goal, if only one fits. Without a name,
/// the live one, else the only open one.
pub fn find<'m>(
    name: Option<&str>,
    missions: &'m [Mission],
    live: Option<MissionId>,
) -> Option<&'m Mission> {
    fn only<'m>(mut fits: impl Iterator<Item = &'m Mission>) -> Option<&'m Mission> {
        fits.next().filter(|_| fits.next().is_none())
    }
    let open = || missions.iter().filter(|m| m.phase.is_open());
    let Some(name) = text::filled(name) else {
        return open().find(|m| Some(m.id) == live).or_else(|| only(open()));
    };
    if let Ok(id) = name.parse::<MissionId>()
        && let Some(mission) = missions.iter().find(|m| m.id == id)
    {
        return Some(mission);
    }
    let key = search_key(&name);
    only(missions.iter().filter(|m| search_key(&m.title) == key)).or_else(|| {
        only(
            missions.iter().filter(|m| {
                search_key(&m.title).contains(&key) || search_key(&m.goal).contains(&key)
            }),
        )
    })
}

/// How many of a mission's cards are done.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    pub done: usize,
    pub total: usize,
}

/// Whether `column` is a Done column. A cancelled card isn't done.
pub(super) fn is_done_column(board: &Board, column: ColumnId) -> bool {
    board
        .columns
        .iter()
        .any(|c| c.id == column && c.role == ColumnRole::Done)
}

/// How far a mission's cards have got.
pub fn progress(mission: MissionId, cards: &[Card], board: &Board) -> Progress {
    let own = cards
        .iter()
        .filter(|c| c.mission_id == Some(mission) && !c.pending_archive);
    own.fold(Progress::default(), |p, card| Progress {
        done: p.done + usize::from(is_done_column(board, card.column_id)),
        total: p.total + 1,
    })
}

/// The cards a board shows: only `mission`'s when it is narrowed to one.
pub fn filter(cards: &[Card], mission: Option<MissionId>) -> Vec<&Card> {
    cards
        .iter()
        .filter(|c| mission.is_none() || c.mission_id == mission)
        .collect()
}

/// The mission a board may be narrowed to: `id`, while it is open and the user has started it.
pub fn board_filter(id: Option<MissionId>, missions: &[Mission]) -> Option<&Mission> {
    missions
        .iter()
        .find(|m| Some(m.id) == id && m.phase.is_started())
}

/// Whether git and the shell take `name` as a branch name without surprises.
pub fn is_branch_name(name: &str) -> bool {
    const LIMIT: usize = 120;
    name.len() <= LIMIT
        && name.starts_with(|c: char| c.is_ascii_alphanumeric())
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._/-".contains(&b))
        && !name.contains("..")
        && name
            .split('/')
            .all(|part| !part.is_empty() && !part.starts_with('.') && !part.ends_with(".lock"))
        && !name.ends_with('.')
}
