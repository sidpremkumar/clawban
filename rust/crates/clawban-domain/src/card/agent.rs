//! The coding agent working on a card, and what its state means.

use serde::{Deserialize, Serialize};

use super::loop_guard::LoopState;
use crate::agent_runtime::{RexAgentRef, RuntimeKind};
use crate::coordinator::nudge::ReminderState;
use crate::ids::ThreadId;
use crate::pr::{PrState, PullRequestRef};
use crate::time::{Span, Timestamp};

/// How long a finished run stays in Recently Finished if the user never opens it.
pub const UNREAD_FINISH_WINDOW: Span = Span::hours(12);
/// T3 stamps a visit when a run ends, whether or not anyone looked; a visit this close to the finish is that stamp.
const FINISH_STAMP_SLACK: Span = Span::seconds(5);
/// What a thread is said to wait on when its runtime doesn't say what.
pub const UNNAMED_WORK: &str = "Background task running";

/// The state of an agent's thread.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentStatus {
    Idle,
    Preparing,
    Queued,
    Starting,
    Running,
    Waiting,
    Completed,
    Interrupted,
    Failed,
    Cancelled,
    RolledBack,
    Unknown,
    Missing,
}

impl AgentStatus {
    /// A run is under way.
    pub const fn is_active(self) -> bool {
        matches!(
            self,
            Self::Preparing | Self::Queued | Self::Starting | Self::Running
        )
    }

    /// The run ended without finishing its work.
    pub const fn is_finished_badly(self) -> bool {
        matches!(
            self,
            Self::Failed | Self::Interrupted | Self::Cancelled | Self::RolledBack | Self::Missing
        )
    }

    /// The runtime's word for it.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Preparing => "preparing",
            Self::Queued => "queued",
            Self::Starting => "starting",
            Self::Running => "running",
            Self::Waiting => "waiting",
            Self::Completed => "completed",
            Self::Interrupted => "interrupted",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
            Self::RolledBack => "rolled_back",
            Self::Unknown => "unknown",
            Self::Missing => "missing",
        }
    }
}

/// How a thread stops and waits on the user.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RequestKind {
    /// A command or tool call to approve.
    Approval,
    /// A question the agent asked.
    Question,
    /// A password, token or other secret.
    Secret,
    /// A request to link another T3 environment; only T3 can answer it.
    Link,
}

impl RequestKind {
    /// What the card says.
    pub const fn headline(self) -> &'static str {
        match self {
            Self::Approval => "Needs your approval",
            Self::Question => "Asked you a question",
            Self::Secret => "Needs a secret from you",
            Self::Link => "Needs a linked environment",
        }
    }
}

/// The agent on a card.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CardAgent {
    #[serde(rename = "threadID")]
    pub thread_id: ThreadId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
    pub status: AgentStatus,
    #[serde(default)]
    pub pending_request_count: u32,
    /// Title of a request the thread is blocked on that the runtime's own count misses, such as a sign-in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waiting_request: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waiting_kind: Option<RequestKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worktree_path: Option<String>,
    #[serde(default)]
    pub pull_requests: Vec<PullRequestRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_message: Option<String>,
    pub started_at: Timestamp,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<Timestamp>,
    /// Filed away as done in its runtime.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub settled: bool,
    /// The thread's title the last time Clawban looked, so a card that follows it can tell the runtime renamed it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thread_title: Option<String>,
    /// The `[🦞 board]` title mark: `None` when Clawban doesn't manage it, `false` while it waits for the generated
    /// title, `true` when done.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title_prefixed: Option<bool>,
    /// The thread's first title, unmarked, to tell when the generated one arrives.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title_baseline: Option<String>,
    /// What the runtime still waits on after the run ended, such as `Watching PR #25292`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background_work: Option<String>,
    /// Clawban already settled the thread for the card's current stay in a Done column.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub done_settle_handled: bool,
    /// The user dismissed "Your turn" for this hand-back.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub turn_dismissed: bool,
    /// When the latest run finished.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_finished_at: Option<Timestamp>,
    /// When the user last opened the thread in its runtime.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_visited_at: Option<Timestamp>,
    /// When the user marked the finish read in Clawban.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finish_acked_at: Option<Timestamp>,
    /// Why the run failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failed_at: Option<Timestamp>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runtime: Option<RuntimeKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rex: Option<RexAgentRef>,
    /// Clawban started this agent (true) or imported a thread the user started (false). `None` on older records.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub launched_by_clawban: Option<bool>,
    /// What the coordinator was nudged about the current wait.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nudge: Option<ReminderState>,
    /// What the user was reminded about the current wait.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reminder: Option<ReminderState>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loop_state: Option<LoopState>,
}

impl CardAgent {
    /// An agent nothing more is known about.
    pub fn new(thread_id: impl Into<ThreadId>, status: AgentStatus, started_at: Timestamp) -> Self {
        Self {
            thread_id: thread_id.into(),
            link: None,
            status,
            pending_request_count: 0,
            waiting_request: None,
            waiting_kind: None,
            branch: None,
            worktree_path: None,
            pull_requests: Vec::new(),
            last_message: None,
            started_at,
            updated_at: None,
            settled: false,
            thread_title: None,
            title_prefixed: None,
            title_baseline: None,
            background_work: None,
            done_settle_handled: false,
            turn_dismissed: false,
            last_finished_at: None,
            last_visited_at: None,
            finish_acked_at: None,
            failure: None,
            failed_at: None,
            runtime: None,
            rex: None,
            launched_by_clawban: None,
            nudge: None,
            reminder: None,
            loop_state: None,
        }
    }

    /// The runtime it runs in: the one recorded, else Rex when it has a Rex pane.
    pub fn effective_runtime(&self) -> RuntimeKind {
        self.runtime.unwrap_or(if self.rex.is_some() {
            RuntimeKind::Rex
        } else {
            RuntimeKind::T3
        })
    }

    /// A T3 agent Clawban started, rather than a thread the user imported.
    pub fn is_clawban_launched_t3(&self) -> bool {
        self.effective_runtime() == RuntimeKind::T3
            && self
                .launched_by_clawban
                .unwrap_or(self.title_prefixed.is_some())
    }

    /// The run failed and the user hasn't filed it away.
    pub fn has_failed(&self) -> bool {
        self.status == AgentStatus::Failed && !self.settled
    }

    /// The circuit breaker has paused automated steering.
    pub fn is_loop_paused(&self) -> bool {
        self.loop_state.as_ref().is_some_and(LoopState::is_paused)
    }

    /// Running, waiting (on the user or on its own background work) or needing input: a second start would compete
    /// with it.
    pub fn is_live(&self) -> bool {
        self.status.is_active() || self.status == AgentStatus::Waiting || self.needs_input()
    }

    /// The latest run finished recently and the user hasn't seen it.
    pub fn has_unread_finish(&self, now: Timestamp) -> bool {
        let Some(finished) = self.last_finished_at else {
            return false;
        };
        if self.status.is_active() || now.since(finished) >= UNREAD_FINISH_WINDOW {
            return false;
        }
        let opened = self
            .last_visited_at
            .is_some_and(|at| at.since(finished) > FINISH_STAMP_SLACK);
        let acked = self.finish_acked_at.is_some_and(|at| at >= finished);
        !opened && !acked
    }

    /// The run ended but the runtime still holds the thread for background work.
    pub fn is_background_working(&self) -> bool {
        (self.background_work.is_some() || self.is_waiting_on_work()) && !self.status.is_active()
    }

    /// Running, or waiting on background work: not ready for review.
    pub fn is_working(&self) -> bool {
        self.status.is_active() || self.is_background_working()
    }

    /// The agent needs the user: [`Self::awaits_user`], under the name boards, badges and counts read.
    pub fn needs_input(&self) -> bool {
        self.awaits_user()
    }

    /// The one source of truth for "this agent waits on the user's answer": it has an open request addressed to them.
    /// T3 also marks a run "waiting" once its turn ended while it watches its pull request, a background task or a
    /// subagent; in Rex, waiting is always a request.
    pub fn awaits_user(&self) -> bool {
        self.pending_request_count > 0
            || self.waiting_request.is_some()
            || (self.effective_runtime() == RuntimeKind::Rex && self.status == AgentStatus::Waiting)
    }

    /// T3 ended the agent's turn but holds the thread "waiting" with no request for the user: it watches its pull
    /// request, a background task or a subagent, and takes messages. Swift's `isIdleWatching`.
    pub fn is_waiting_on_work(&self) -> bool {
        self.effective_runtime() == RuntimeKind::T3
            && self.status == AgentStatus::Waiting
            && !self.awaits_user()
    }

    fn count_prs(&self, state: PrState) -> usize {
        self.pull_requests
            .iter()
            .filter(|pr| pr.state == Some(state))
            .count()
    }

    /// At least one pull request was merged.
    pub fn has_merged_pr(&self) -> bool {
        self.count_prs(PrState::Merged) > 0
    }

    /// How many pull requests are open.
    pub fn open_pr_count(&self) -> usize {
        self.count_prs(PrState::Open)
    }

    /// At least one pull request was merged and none is open or unknown.
    pub fn all_prs_done(&self) -> bool {
        self.has_merged_pr()
            && self
                .pull_requests
                .iter()
                .all(|pr| matches!(pr.state, Some(PrState::Merged | PrState::Closed)))
    }

    /// The run finished cleanly and handed the work back without a pull request. The card's column matters too, so ask
    /// [`crate::board::BoardContext::awaits_user`] whose turn it is.
    pub fn finished_awaiting_user(&self) -> bool {
        matches!(self.status, AgentStatus::Completed | AgentStatus::Idle)
            && !self.needs_input()
            && !self.is_working()
            && !self.settled
            && !self.turn_dismissed
            && self
                .pull_requests
                .iter()
                .all(|pr| pr.state == Some(PrState::Closed))
    }

    /// Its thread can be shown in Clawban's own chat.
    pub fn can_chat(&self) -> bool {
        self.status != AgentStatus::Missing
            && !self.thread_id.as_str().is_empty()
            && (self.effective_runtime() == RuntimeKind::T3
                || (self.rex.is_some() && !self.settled))
    }

    /// The state in words. `awaiting_user` is [`crate::board::BoardContext::awaits_user`] for the card.
    pub fn display_state(&self, awaiting_user: bool) -> String {
        if self.needs_input() {
            return "Needs input".to_owned();
        }
        if awaiting_user {
            return "Your turn".to_owned();
        }
        if self.status.is_active() {
            return "Running".to_owned();
        }
        if let Some(work) = &self.background_work {
            return work.clone();
        }
        if self.all_prs_done() {
            return "PR merged".to_owned();
        }
        match self.open_pr_count() {
            0 => {}
            1 => return "PR open".to_owned(),
            n => return format!("{n} PRs open"),
        }
        match self.status {
            AgentStatus::Completed | AgentStatus::Idle => "Finished",
            AgentStatus::Failed => "Failed",
            AgentStatus::Interrupted | AgentStatus::Cancelled | AgentStatus::RolledBack => {
                "Stopped"
            }
            AgentStatus::Missing if self.effective_runtime() == RuntimeKind::Rex => "Pane missing",
            AgentStatus::Missing => "Thread missing",
            AgentStatus::Waiting => "Waiting",
            _ => "Unknown",
        }
        .to_owned()
    }
}
