//! What board rules need to know about missions.
//!
//! Missions have their own module; boards, the Bridge, the yard and the inbox only ask these few things of one. The
//! owner of the missions builds a [`MissionFacts`] for each, in board order, and passes them in through
//! [`super::BoardContext`].

use crate::coordinator::MissionMate;
use crate::ids::{CanvasId, CardId, MissionId, QuestionId};
use crate::time::Timestamp;

/// How far along a mission is, as far as a board cares.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MissionStanding {
    /// Suggested; the user hasn't started it.
    Proposed,
    Planning,
    /// The plan waits for the user's approval.
    AwaitingApproval,
    /// Being built or checked.
    Underway,
    /// Done or cancelled.
    Closed,
}

/// A decision the mission waits on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissionAsk {
    pub id: QuestionId,
    pub question: String,
    pub asked_at: Timestamp,
}

/// A paused mission's next wave of stages, waiting for the user's Continue.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContinueAsk {
    /// Counted from 1.
    pub wave: usize,
    /// The stages it would start, as indices into [`MissionFacts::stage_cards`].
    pub stages: Vec<usize>,
}

/// One mission, as its board sees it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissionFacts {
    pub id: MissionId,
    pub title: String,
    pub goal: String,
    pub standing: MissionStanding,
    /// The decisions it waits on, first asked first.
    pub questions: Vec<MissionAsk>,
    /// A change to the approved plan waits for the user.
    pub has_pending_amendment: bool,
    pub continue_ask: Option<ContinueAsk>,
    /// The card of each stage, in order; `None` until the stage has one.
    pub stage_cards: Vec<Option<CardId>>,
    pub mate: Option<MissionMate>,
    pub canvas_id: Option<CanvasId>,
    /// The branch its cards' worktrees start from, instead of the board's.
    pub base_branch: Option<String>,
}

impl MissionFacts {
    /// A mission with nothing waiting and no cards.
    pub fn new(
        id: MissionId,
        title: impl Into<String>,
        goal: impl Into<String>,
        standing: MissionStanding,
    ) -> Self {
        Self {
            id,
            title: title.into(),
            goal: goal.into(),
            standing,
            questions: Vec::new(),
            has_pending_amendment: false,
            continue_ask: None,
            stage_cards: Vec::new(),
            mate: None,
            canvas_id: None,
            base_branch: None,
        }
    }

    /// Neither done nor cancelled.
    pub fn is_open(&self) -> bool {
        self.standing != MissionStanding::Closed
    }

    /// Open, and the user has started it.
    pub fn is_started(&self) -> bool {
        self.is_open() && self.standing != MissionStanding::Proposed
    }

    /// It can't go on without the user.
    pub fn is_waiting_on_user(&self) -> bool {
        matches!(
            self.standing,
            MissionStanding::Proposed | MissionStanding::AwaitingApproval
        ) || !self.questions.is_empty()
            || self.has_pending_amendment
    }

    /// Its own mate, unless that has been settled.
    pub fn live_mate(&self) -> Option<&MissionMate> {
        self.mate.as_ref().filter(|m| !m.settled)
    }
}

/// The tag of the stage at `index`: S1, S2, …
pub fn stage_tag(index: usize) -> String {
    format!("S{}", index + 1)
}
