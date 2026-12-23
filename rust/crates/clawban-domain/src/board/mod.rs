//! Boards: their columns, order and links.

pub mod alive;
pub mod canvas;
pub mod canvas_data;
pub mod card_refs;
pub mod column;
pub mod completion;
mod context;
pub mod icon;
pub mod link;
pub mod mission_facts;
pub mod review;
pub mod tidy;
pub mod workspace;

use serde::{Deserialize, Serialize};

use crate::agent_runtime::RuntimeKind;
use crate::card::Card;
use crate::card::agent::CardAgent;
use crate::coordinator::{Captain, CrewMessage, HandoffDigest, Minion};
use crate::ids::{
    BoardId, CardId, ColumnId, LinearIssueId, LinearProjectId, LinearTeamId, MissionId, ProjectId,
    SectionId, ThreadId,
};
use crate::inbox::InboxItem;
use crate::pr::watch::PrWatch;
use crate::time::Timestamp;
use canvas::{Canvas, LinkedCanvas};
use column::{Column, ColumnRole};
use review::ReviewConfig;
use workspace::{ByRole, RexWorkspace, T3Workspace, ThreadModel};

pub use context::BoardContext;

/// The Linear team or project a board mirrors.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LinearLink {
    #[serde(rename = "teamID")]
    pub team_id: LinearTeamId,
    pub team_key: String,
    pub team_name: String,
    /// Limits the board to one project; new cards are created in it.
    #[serde(rename = "projectID", default, skip_serializing_if = "Option::is_none")]
    pub project_id: Option<LinearProjectId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_synced_at: Option<Timestamp>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_sync_error: Option<String>,
}

/// Marks a board built from the user's Linear tickets due on one day.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DueTodayLink {
    /// "yyyy-MM-dd".
    pub day: String,
    /// Open tickets due earlier are on it too.
    #[serde(default)]
    pub include_overdue: bool,
    /// Tickets the user deleted from this board.
    #[serde(
        rename = "dismissedIssueIDs",
        default,
        skip_serializing_if = "Vec::is_empty"
    )]
    pub dismissed_issue_ids: Vec<LinearIssueId>,
}

/// A board's own icon.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum BoardIcon {
    Emoji(String),
    /// A file in the store's icons folder.
    Image {
        file_name: String,
    },
}

const fn yes() -> bool {
    true
}

const fn is_true(value: &bool) -> bool {
    *value
}

fn default_symbol() -> String {
    "square.grid.3x1.below.line.grid.1x2".to_owned()
}

/// A kanban board. Its missions and cards are kept beside it, not in it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Board {
    pub id: BoardId,
    pub name: String,
    /// The SF Symbol shown when there is no icon.
    #[serde(default = "default_symbol")]
    pub symbol: String,
    pub columns: Vec<Column>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub linear: Option<LinearLink>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub t3: Option<T3Workspace>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rex: Option<RexWorkspace>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub captain: Option<Captain>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub minion: Option<Minion>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<BoardIcon>,
    /// Coordinators hear about the board's agents.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub notify_captain: bool,
    /// GitHub labels for the pull requests its agents open.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pr_labels: Vec<String>,
    /// Why labelling last failed for good.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pr_label_error: Option<String>,
    /// The T3 project of the last quick task.
    #[serde(
        rename = "lastTaskProjectID",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub last_task_project_id: Option<ProjectId>,
    /// New sessions on a Linear board get an issue.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub create_ticket_for_sessions: bool,
    /// Settle a card's thread when it lands in a Done column.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub auto_settle_on_done: bool,
    /// Studio pages the board tracks its work in.
    #[serde(rename = "canvases", default, skip_serializing_if = "Vec::is_empty")]
    pub linked_canvases: Vec<LinkedCanvas>,
    /// Pages its coordinators drew.
    #[serde(
        rename = "localCanvases",
        default,
        skip_serializing_if = "Vec::is_empty"
    )]
    pub canvases: Vec<Canvas>,
    /// The user's standing instructions for this board's captain.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub captain_instructions: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due_today: Option<DueTodayLink>,
    /// The sidebar section the user put it in.
    #[serde(rename = "sectionID", default, skip_serializing_if = "Option::is_none")]
    pub section_id: Option<SectionId>,
    /// When the user completed the board; its coordinators hear nothing while this is set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub completed_at: Option<Timestamp>,
    /// Open items and the last resolved ones, oldest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub inbox: Vec<InboxItem>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub models: Option<ByRole<ThreadModel>>,
    #[serde(rename = "watchedPRs", default, skip_serializing_if = "Vec::is_empty")]
    pub watched_prs: Vec<PrWatch>,
    /// The message board between captain and mission mates, newest last.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub crew_messages: Vec<CrewMessage>,
    /// The mission the captain is working on.
    #[serde(
        rename = "liveMissionID",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub live_mission_id: Option<MissionId>,
    /// It is a pull request review board.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review: Option<ReviewConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub handoff_digest: Option<HandoffDigest>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub minion_handoff_digest: Option<HandoffDigest>,
    pub created_at: Timestamp,
    #[serde(default)]
    pub sort_order: f64,
}

/// A named group of boards in the sidebar.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BoardSection {
    pub id: SectionId,
    pub name: String,
    #[serde(default)]
    pub sort_order: f64,
}

/// The columns of a new personal board.
pub const PERSONAL_COLUMNS: [(&str, ColumnRole); 3] = [
    ("To Do", ColumnRole::Todo),
    ("Doing", ColumnRole::InProgress),
    ("Done", ColumnRole::Done),
];

/// The columns of a new project board.
pub const PROJECT_COLUMNS: [(&str, ColumnRole); 5] = [
    ("Backlog", ColumnRole::Backlog),
    ("To Do", ColumnRole::Todo),
    ("In Progress", ColumnRole::InProgress),
    ("In Review", ColumnRole::Review),
    ("Done", ColumnRole::Done),
];

impl Board {
    /// A board with these columns and nothing else.
    pub fn new(id: BoardId, name: impl Into<String>, columns: Vec<Column>, now: Timestamp) -> Self {
        Self {
            id,
            name: name.into(),
            symbol: default_symbol(),
            columns,
            linear: None,
            t3: None,
            rex: None,
            captain: None,
            minion: None,
            icon: None,
            notify_captain: true,
            pr_labels: Vec::new(),
            pr_label_error: None,
            last_task_project_id: None,
            create_ticket_for_sessions: true,
            auto_settle_on_done: true,
            linked_canvases: Vec::new(),
            canvases: Vec::new(),
            captain_instructions: None,
            due_today: None,
            section_id: None,
            completed_at: None,
            inbox: Vec::new(),
            models: None,
            watched_prs: Vec::new(),
            crew_messages: Vec::new(),
            live_mission_id: None,
            review: None,
            handoff_digest: None,
            minion_handoff_digest: None,
            created_at: now,
            sort_order: 0.0,
        }
    }

    /// The runtime its agents use.
    pub fn effective_runtime(&self) -> RuntimeKind {
        if self.rex.is_some() {
            RuntimeKind::Rex
        } else {
            RuntimeKind::T3
        }
    }

    /// The user completed the board.
    pub const fn is_completed(&self) -> bool {
        self.completed_at.is_some()
    }

    /// The thread that gets the board's events: the minion when there is one, else the captain.
    pub fn events_thread(&self) -> Option<&ThreadId> {
        let minion = self.minion.as_ref().map(|m| &m.thread);
        minion
            .or(self.captain.as_ref().map(|c| &c.thread))
            .map(|t| &t.thread_id)
    }

    /// The column for a role: one that isn't hidden if there is one.
    pub fn column_for(&self, role: ColumnRole) -> Option<&Column> {
        let mut of_role = self.columns.iter().filter(|c| c.role == role);
        of_role
            .clone()
            .find(|c| !c.hidden)
            .or_else(|| of_role.next())
    }

    /// The column is Done or Canceled.
    pub fn is_closed_column(&self, id: ColumnId) -> bool {
        self.columns
            .iter()
            .find(|c| c.id == id)
            .is_some_and(|c| c.role.is_closed())
    }

    /// `card`'s agent, when the card is on this board and in a column where work is still open.
    fn open_agent<'c>(&self, card: &'c Card) -> Option<&'c CardAgent> {
        card.agent
            .as_ref()
            .filter(|_| card.board_id == self.id && !self.is_closed_column(card.column_id))
    }

    /// The card's agent finished and handed the work back, and the card is still open. Whose turn it is then:
    /// [`BoardContext::awaits_user`].
    pub fn agent_handed_back(&self, card: &Card) -> bool {
        self.open_agent(card)
            .is_some_and(CardAgent::finished_awaiting_user)
    }

    /// The card's agent failed, and the card is still open.
    pub fn has_failed_agent(&self, card: &Card) -> bool {
        self.open_agent(card).is_some_and(CardAgent::has_failed)
    }

    /// The card's circuit breaker is tripped, and the card is still open.
    pub fn has_loop_paused_agent(&self, card: &Card) -> bool {
        self.open_agent(card).is_some_and(CardAgent::is_loop_paused)
    }

    /// Adds a note to the message board, dropping the oldest past [`CrewMessage::KEEP`].
    pub fn post(&mut self, message: CrewMessage) {
        self.crew_messages.push(message);
        let extra = self.crew_messages.len().saturating_sub(CrewMessage::KEEP);
        self.crew_messages.drain(..extra);
    }

    /// Open inbox items, oldest first.
    pub fn open_inbox(&self) -> impl Iterator<Item = &InboxItem> {
        self.inbox.iter().filter(|i| i.is_open())
    }

    /// Resolved inbox items, newest first.
    pub fn resolved_inbox(&self) -> Vec<&InboxItem> {
        let mut out: Vec<_> = self.inbox.iter().filter(|i| !i.is_open()).collect();
        out.sort_by_key(|i| std::cmp::Reverse(i.resolved_at));
        out
    }

    /// Items the minion withdrew after the captain had heard of them, that the captain hasn't been told about.
    pub fn unheard_withdrawals(&self) -> impl Iterator<Item = &InboxItem> {
        self.inbox
            .iter()
            .filter(|i| !i.is_open() && i.withdrawn_unheard_at.is_some())
    }

    /// Open decisions and actions about a card, oldest first.
    pub fn open_asks_about(&self, card: CardId) -> impl Iterator<Item = &InboxItem> {
        self.inbox
            .iter()
            .filter(move |i| i.is_open_ask() && i.linked_card_id() == Some(card))
    }

    /// Inbox items wait for the captain's review before they reach the user: only with both a captain and a minion.
    pub const fn captain_reviews_inbox(&self) -> bool {
        self.captain.is_some() && self.minion.is_some()
    }

    /// `item` is still waiting for the captain's review.
    pub fn is_pending_captain_review(&self, item: &InboxItem) -> bool {
        self.captain_reviews_inbox()
            && item.is_open()
            && !item.is_held()
            && !item.is_reviewed_by_captain()
    }

    /// `item` asks something of the user now.
    pub fn inbox_item_needs_user(&self, item: &InboxItem) -> bool {
        item.is_open_ask()
            && !item.is_held()
            && (!self.captain_reviews_inbox() || item.is_reviewed_by_captain())
    }

    /// Open items the captain isn't holding, FYIs included.
    pub fn open_inbox_count(&self) -> usize {
        self.open_inbox().filter(|i| !i.is_held()).count()
    }

    /// The board's canvases, as a section of a prompt; empty when it has none.
    pub fn canvas_section(&self) -> String {
        if self.linked_canvases.is_empty() {
            return String::new();
        }
        let line = |c: &LinkedCanvas| format!("- {}: {} (id `{}`)", c.title, c.url(), c.id);
        let lines = self
            .linked_canvases
            .iter()
            .map(line)
            .collect::<Vec<_>>()
            .join("\n");
        format!(
            "## Board canvas\n\nThe board \"{}\" tracks its work in:\n{lines}\n\nA linked canvas is the board's living \
             tracking page on Vitalize Studio. Read it with the Vitalize MCP's canvas__get {{id}}; keep it current with \
             canvas__publish {{id, title, tsx or html}} (the same id keeps the link and bumps the version; only the \
             canvas's owner can change it); add PRs or issues to it with canvas__link {{id, refs}}.\n\n",
            self.name
        )
    }
}

#[cfg(test)]
pub(crate) mod fixtures;
#[cfg(test)]
mod tests;
