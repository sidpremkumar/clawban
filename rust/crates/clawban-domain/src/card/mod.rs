//! Cards: a unit of work, its state and what it is attached to.

pub mod agent;
pub mod automation;
pub mod loop_guard;
pub mod needs_you;
pub mod place;
pub mod refresh;
pub mod session;
pub mod threads;
pub mod title;

use serde::{Deserialize, Serialize};

use crate::agent_runtime::RuntimeKind;
use crate::board::Board;
use crate::board::workspace::{RexWorkspace, T3Workspace};
use crate::ids::{
    BoardId, CardId, ColumnId, LinearIssueId, LinearMilestoneId, LinearStateId, MissionId, ThreadId,
};
use crate::pr::labels;
use crate::time::Timestamp;
use agent::CardAgent;

/// Linear's priority scale, saved as Linear's number.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "u8", into = "u8")]
pub enum Priority {
    #[default]
    None,
    Urgent,
    High,
    Medium,
    Low,
}

/// The number isn't on Linear's priority scale.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("priority {0} is not between 0 and 4")]
pub struct InvalidPriority(u8);

impl TryFrom<u8> for Priority {
    type Error = InvalidPriority;
    fn try_from(number: u8) -> Result<Self, InvalidPriority> {
        Self::ALL
            .into_iter()
            .find(|p| u8::from(*p) == number)
            .ok_or(InvalidPriority(number))
    }
}

impl From<Priority> for u8 {
    fn from(priority: Priority) -> Self {
        priority as Self
    }
}

impl Priority {
    /// Every priority, in Linear's order.
    pub const ALL: [Self; 5] = [
        Self::None,
        Self::Urgent,
        Self::High,
        Self::Medium,
        Self::Low,
    ];

    /// What the user calls it.
    pub const fn label(self) -> &'static str {
        match self {
            Self::None => "No priority",
            Self::Urgent => "Urgent",
            Self::High => "High",
            Self::Medium => "Medium",
            Self::Low => "Low",
        }
    }

    /// Sort key: urgent first, none last.
    pub fn rank(self) -> u8 {
        if self == Self::None { 5 } else { self.into() }
    }
}

/// Who a Linear issue is assigned to, when Clawban last read it.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Assignee {
    pub name: String,
    /// It's the signed-in Linear user.
    pub is_you: bool,
    #[serde(rename = "avatarURL", default, skip_serializing_if = "Option::is_none")]
    pub avatar_url: Option<String>,
}

/// The Linear issue behind a card.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LinearIssueLink {
    #[serde(rename = "issueID")]
    pub issue_id: LinearIssueId,
    /// "PLA-123".
    pub identifier: String,
    pub url: String,
    /// When the issue last changed in Linear, as of the last read or write.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote_updated_at: Option<Timestamp>,
    /// Linear's state, when it differs from the card's column because the user put the card there.
    #[serde(
        rename = "pinnedStateID",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub pinned_state_id: Option<LinearStateId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assignee: Option<Assignee>,
    #[serde(
        rename = "milestoneID",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub milestone_id: Option<LinearMilestoneId>,
}

impl LinearIssueLink {
    /// A link nothing more is known about.
    pub fn new(
        issue_id: impl Into<LinearIssueId>,
        identifier: impl Into<String>,
        url: impl Into<String>,
    ) -> Self {
        Self {
            issue_id: issue_id.into(),
            identifier: identifier.into(),
            url: url.into(),
            remote_updated_at: None,
            pinned_state_id: None,
            assignee: None,
            milestone_id: None,
        }
    }
}

/// A card moved to another Linear board whose issue still has to follow, and where it came from in case Linear refuses.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Rehome {
    #[serde(rename = "fromBoardID")]
    pub from_board_id: BoardId,
    #[serde(rename = "fromColumnID")]
    pub from_column_id: ColumnId,
    /// The issue changes team and the new board names no project, so the old team's project goes.
    pub clear_project: bool,
}

/// A column change, and what made it.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CardMove {
    pub from: String,
    pub to: String,
    pub by: String,
    pub at: Timestamp,
}

const fn yes() -> bool {
    true
}

const fn is_true(value: &bool) -> bool {
    *value
}

/// A unit of work on a board.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Card {
    pub id: CardId,
    #[serde(rename = "boardID")]
    pub board_id: BoardId,
    #[serde(rename = "columnID")]
    pub column_id: ColumnId,
    pub title: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub priority: Priority,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due_date: Option<Timestamp>,
    #[serde(default)]
    pub labels: Vec<String>,
    #[serde(default)]
    pub sort_order: f64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
    /// The Linear issue this card is synced with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub linear: Option<LinearIssueLink>,
    /// The Linear issue a card on a personal board was copied from. Shown and given to agents; never synced.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub imported_from: Option<LinearIssueLink>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<CardAgent>,
    /// This card's own T3 project; `None` uses the board's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub t3: Option<T3Workspace>,
    /// This card's own Rex workspace; `None` uses the board's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rex: Option<RexWorkspace>,
    /// The user typed the notes as a prompt, so a leading `/skill` is sent as it is.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub allow_slash_passthrough: bool,
    /// Has edits not yet pushed to Linear.
    #[serde(default)]
    pub dirty: bool,
    /// Deleted here; the Linear issue still has to be archived.
    #[serde(default)]
    pub pending_archive: bool,
    /// The user handles this card themselves: coordinators and automation leave it alone. Only the user sets it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hands_off: bool,
    /// Pull requests that already got their labels, so a label the user removes stays removed.
    #[serde(rename = "labelledPRs", default, skip_serializing_if = "Vec::is_empty")]
    pub labelled_prs: Vec<String>,
    /// Labels on top of the board's, from older builds. Ignored once `pr_label_override` is set.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pr_labels: Vec<String>,
    /// This card's labels instead of the board's; empty means none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pr_label_override: Option<Vec<String>>,
    /// Threads this card had before its current one, oldest first.
    #[serde(
        rename = "pastThreadIDs",
        default,
        skip_serializing_if = "Vec::is_empty"
    )]
    pub past_thread_ids: Vec<ThreadId>,
    /// The title follows the thread's title until the user renames the card.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub title_follows_thread: bool,
    /// On a Linear board but never synced.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub local_only: bool,
    /// The card may move as its agent progresses, when its board allows that too.
    #[serde(rename = "autoMove", default = "yes", skip_serializing_if = "is_true")]
    pub moves_with_agent: bool,
    /// `moves_with_agent` was turned off by the user moving the card out of Done or Canceled.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub auto_move_off_by_move: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_move: Option<CardMove>,
    /// The Linear identifier of the parent issue, known even when it isn't on the board.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_identifier: Option<String>,
    /// A parent card on the same board, when the parent isn't a Linear issue.
    #[serde(
        rename = "parentCardID",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub parent_card_id: Option<CardId>,
    #[serde(rename = "missionID", default, skip_serializing_if = "Option::is_none")]
    pub mission_id: Option<MissionId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rehome: Option<Rehome>,
}

impl Card {
    /// An empty card in `column`.
    pub fn new(
        id: CardId,
        board_id: BoardId,
        column_id: ColumnId,
        title: impl Into<String>,
        now: Timestamp,
    ) -> Self {
        Self {
            id,
            board_id,
            column_id,
            title: title.into(),
            notes: String::new(),
            priority: Priority::None,
            due_date: None,
            labels: Vec::new(),
            sort_order: 0.0,
            created_at: now,
            updated_at: now,
            linear: None,
            imported_from: None,
            agent: None,
            t3: None,
            rex: None,
            allow_slash_passthrough: false,
            dirty: false,
            pending_archive: false,
            hands_off: false,
            labelled_prs: Vec::new(),
            pr_labels: Vec::new(),
            pr_label_override: None,
            past_thread_ids: Vec::new(),
            title_follows_thread: false,
            local_only: false,
            moves_with_agent: true,
            auto_move_off_by_move: false,
            last_move: None,
            parent_identifier: None,
            parent_card_id: None,
            mission_id: None,
            rehome: None,
        }
    }

    /// The runtime the card itself names: its agent's, else its own workspace's. `None` leaves it to the board.
    pub fn effective_runtime(&self) -> Option<RuntimeKind> {
        self.agent
            .as_ref()
            .map(CardAgent::effective_runtime)
            .or(self.rex.as_ref().map(|_| RuntimeKind::Rex))
            .or(self.t3.as_ref().map(|_| RuntimeKind::T3))
    }

    /// The Linear issue this card is about: the synced one, else the one it was copied from.
    pub fn linear_issue(&self) -> Option<&LinearIssueLink> {
        self.linear.as_ref().or(self.imported_from.as_ref())
    }

    /// The card has no Linear issue yet and could be given one.
    pub fn can_link_linear_issue(&self) -> bool {
        self.linear_issue().is_none() && !self.pending_archive
    }

    /// "PLA-1 Title", or just the title.
    pub fn label(&self) -> String {
        self.linear_issue().map_or_else(
            || self.title.clone(),
            |l| format!("{} {}", l.identifier, self.title),
        )
    }

    /// The labels this card's pull requests get on `board`.
    pub fn agent_pr_labels(&self, board: &Board) -> Vec<String> {
        match &self.pr_label_override {
            Some(own) => labels::normalize(own),
            None => labels::normalize(board.pr_labels.iter().chain(&self.pr_labels)),
        }
    }

    /// The card's quiet line: ticket, priority, due date (`due`, already in words), two labels, settled.
    pub fn details_line(&self, due: Option<&str>) -> String {
        let mut parts: Vec<String> = Vec::new();
        parts.extend(self.linear_issue().map(|l| l.identifier.clone()));
        if self.priority != Priority::None {
            parts.push(self.priority.label().to_owned());
        }
        parts.extend(due.map(|d| format!("Due {d}")));
        parts.extend(self.labels.iter().take(2).cloned());
        if self.agent.as_ref().is_some_and(|a| a.settled) {
            parts.push("settled".to_owned());
        }
        parts.join(" · ")
    }
}

#[cfg(test)]
mod tests;
