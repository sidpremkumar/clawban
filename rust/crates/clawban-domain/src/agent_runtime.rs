//! Which runtime (T3 Code or Rex) an agent runs in, and what each can do.
//!
//! [`AgentRuntime`] is implemented by the integrations; everything above them talks to agents through a
//! [`RuntimeRegistry`].

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::board::Board;
use crate::board::workspace::{OptionSelection, RexWorkspace, ThreadModel};
use crate::card::Card;
use crate::card::agent::{AgentStatus, CardAgent, RequestKind};
use crate::ids::{
    AgentId, BoardId, CardId, ProjectId, RexBlockId, RexSessionId, RexWindowId, ThreadId,
};
use crate::pr::PullRequestRef;
use crate::time::Timestamp;

/// Which runtime backs a board, card, coordinator or agent.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(rename_all = "lowercase")]
pub enum RuntimeKind {
    /// T3 Code.
    #[default]
    T3,
    /// Rex.
    Rex,
}

/// The coding agent CLI running inside a Rex pane.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RexCli {
    /// Claude Code.
    Claude,
    /// Codex.
    Codex,
    /// Antigravity.
    Agy,
}

impl RexCli {
    /// What the user calls it.
    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Claude => "Claude Code",
            Self::Codex => "Codex",
            Self::Agy => "Antigravity (agy)",
        }
    }
}

/// How a Rex agent's folder was made.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WorktreeKind {
    /// By Clove.
    Clove,
    /// By `git worktree`.
    Git,
    /// The agent works in the project folder.
    None,
}

/// Where a live Rex agent is, and what runs in it.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RexAgentRef {
    #[serde(rename = "agentID")]
    pub agent_id: AgentId,
    #[serde(rename = "sessionID")]
    pub session_id: RexSessionId,
    #[serde(rename = "windowID")]
    pub window_id: RexWindowId,
    #[serde(rename = "blockID")]
    pub block_id: RexBlockId,
    pub cli: RexCli,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    pub worktree_kind: WorktreeKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pane_count: Option<u32>,
}

/// Something only some runtimes can do.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Capability {
    /// Take back a settle.
    Unsettle,
    /// Rename a thread.
    Retitle,
    /// Steer a running turn with a message.
    SteerSend,
    /// Answer a waiting request from Clawban.
    WaitingRequestForms,
    /// Make a worktree itself.
    NativeWorktrees,
}

/// What the new agent runs in.
#[derive(Clone, Debug, PartialEq)]
pub enum StartIn {
    /// A T3 project.
    T3 {
        project: ProjectId,
        /// `None` uses T3's default.
        model: Option<ThreadModel>,
        /// Set on the model, such as how hard it thinks. Those not here stay as they are.
        options: Vec<OptionSelection>,
    },
    /// A Rex workspace.
    Rex {
        workspace: RexWorkspace,
        cli: RexCli,
        model: Option<String>,
    },
}

/// Starts an agent for a card, or a coordinator for a board.
#[derive(Clone, Debug, PartialEq)]
pub struct StartRequest {
    /// `None` for a coordinator.
    pub card: Option<CardId>,
    pub board: BoardId,
    pub board_name: String,
    pub title: Option<String>,
    pub prompt: String,
    pub base_branch: Option<String>,
    pub branch: Option<String>,
    pub use_worktree: bool,
    pub start_in: StartIn,
    /// Send a prompt that begins with `/skill` as it is, instead of escaping it.
    pub allow_slash_passthrough: bool,
}

/// The agent that was started.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Started {
    pub thread: ThreadId,
    pub link: Option<String>,
    pub runtime: RuntimeKind,
    pub rex: Option<RexAgentRef>,
    pub branch: Option<String>,
    pub worktree_path: Option<String>,
}

/// A message for an agent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SendRequest {
    pub message: String,
    /// Sent by Clawban or a coordinator rather than typed by the user.
    pub automated: bool,
}

/// Which of an agent's messages to read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReadRequest {
    /// The newest this many.
    pub limit: usize,
}

/// One message in an agent's thread.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThreadMessage {
    /// Written by the agent; otherwise sent to it.
    pub by_agent: bool,
    pub text: String,
    pub at: Option<Timestamp>,
}

/// Files an agent's thread away as done, or takes it back out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SettleRequest {
    pub settled: bool,
    pub remove_worktree: bool,
}

/// How an agent is doing, as its runtime sees it now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AgentSnapshot {
    pub thread: ThreadId,
    pub runtime: RuntimeKind,
    pub link: Option<String>,
    pub status: AgentStatus,
    pub pending_request_count: u32,
    pub waiting_request: Option<String>,
    pub waiting_kind: Option<RequestKind>,
    pub background_work: Option<String>,
    pub branch: Option<String>,
    pub worktree_path: Option<String>,
    /// `None` when the runtime doesn't track them, so a refresh never clears the ones already found.
    pub pull_requests: Option<Vec<PullRequestRef>>,
    pub last_message: Option<String>,
    pub updated_at: Option<Timestamp>,
    pub settled: Option<bool>,
    pub title: Option<String>,
    pub failure: Option<String>,
    pub failed_at: Option<Timestamp>,
    pub last_finished_at: Option<Timestamp>,
    pub rex: Option<RexAgentRef>,
}

impl AgentSnapshot {
    /// A snapshot that says nothing but the status.
    pub fn new(thread: ThreadId, runtime: RuntimeKind, status: AgentStatus) -> Self {
        Self {
            thread,
            runtime,
            link: None,
            status,
            pending_request_count: 0,
            waiting_request: None,
            waiting_kind: None,
            background_work: None,
            branch: None,
            worktree_path: None,
            pull_requests: None,
            last_message: None,
            updated_at: None,
            settled: None,
            title: None,
            failure: None,
            failed_at: None,
            last_finished_at: None,
            rex: None,
        }
    }
}

/// Why a runtime couldn't do what it was asked.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum RuntimeError {
    #[error("{} isn't installed", runtime_name(*.0))]
    NotInstalled(RuntimeKind),
    #[error("{} is turned off or not set up", runtime_name(*.0))]
    Unavailable(RuntimeKind),
    #[error("the agent's thread `{0}` no longer exists")]
    ThreadMissing(ThreadId),
    #[error("a branch named `{0}` already exists")]
    BranchExists(String),
    #[error("{} can't do that ({capability:?})", runtime_name(*.runtime))]
    Unsupported {
        runtime: RuntimeKind,
        capability: Capability,
    },
    /// The runtime refused or broke; its own words.
    #[error("{0}")]
    Failed(String),
}

const fn runtime_name(kind: RuntimeKind) -> &'static str {
    match kind {
        RuntimeKind::T3 => "T3 Code",
        RuntimeKind::Rex => "Rex",
    }
}

/// A backend that runs coding agents. Calls block until the runtime answers, so make them off the main thread.
pub trait AgentRuntime: Send + Sync {
    /// Which runtime this is.
    fn kind(&self) -> RuntimeKind;
    /// What it can do beyond the methods here.
    fn capabilities(&self) -> BTreeSet<Capability>;
    /// Whether it is on this machine.
    fn is_installed(&self) -> bool;
    /// Starts a new agent.
    fn start(&self, request: &StartRequest) -> Result<Started, RuntimeError>;
    /// Sends the agent a message.
    fn send(&self, agent: &CardAgent, request: &SendRequest) -> Result<(), RuntimeError>;
    /// The agent's newest messages, oldest first.
    fn read(
        &self,
        agent: &CardAgent,
        request: ReadRequest,
    ) -> Result<Vec<ThreadMessage>, RuntimeError>;
    /// How the agent is doing.
    fn status(&self, agent: &CardAgent) -> Result<AgentSnapshot, RuntimeError>;
    /// Shows the agent in its own app. `Some` is a warning for the user.
    fn focus(&self, agent: &CardAgent) -> Result<Option<String>, RuntimeError>;
    /// Files the agent's thread away as done, or takes it back out.
    fn settle(&self, agent: &CardAgent, request: SettleRequest) -> Result<(), RuntimeError>;
}

/// The runtimes that can be used. `rex_enabled` is the user's setting; Rex is off until they turn it on.
#[derive(Clone, Default)]
pub struct RuntimeRegistry {
    runtimes: BTreeMap<RuntimeKind, Arc<dyn AgentRuntime>>,
    /// Whether the user turned Rex on.
    pub rex_enabled: bool,
}

impl RuntimeRegistry {
    /// Adds a runtime, replacing the one of the same kind.
    pub fn register(&mut self, runtime: Arc<dyn AgentRuntime>) {
        self.runtimes.insert(runtime.kind(), runtime);
    }

    /// The runtime of this kind, unless it's missing or turned off.
    pub fn get(&self, kind: RuntimeKind) -> Result<&Arc<dyn AgentRuntime>, RuntimeError> {
        if kind == RuntimeKind::Rex && !self.rex_enabled {
            return Err(RuntimeError::Unavailable(kind));
        }
        self.registered(kind).ok_or(RuntimeError::Unavailable(kind))
    }

    /// The runtime of this kind even when it's turned off, to stop or clean up what it still runs.
    pub fn registered(&self, kind: RuntimeKind) -> Option<&Arc<dyn AgentRuntime>> {
        self.runtimes.get(&kind)
    }

    /// The runtime that owns `agent`.
    pub fn for_agent(&self, agent: &CardAgent) -> Result<&Arc<dyn AgentRuntime>, RuntimeError> {
        self.get(agent.effective_runtime())
    }

    /// The runtime for `card`: its agent's, else its own workspace's, else its board's.
    pub fn for_card(
        &self,
        card: &Card,
        board: Option<&Board>,
    ) -> Result<&Arc<dyn AgentRuntime>, RuntimeError> {
        let board_runtime = board.map(Board::effective_runtime);
        self.get(
            card.effective_runtime()
                .or(board_runtime)
                .unwrap_or_default(),
        )
    }

    /// The runtime a new session on `board` uses: the board's workspace decides, else Rex when it's turned on.
    pub fn interactive(&self, board: Option<&Board>) -> RuntimeKind {
        match board {
            Some(b) if b.rex.is_some() => RuntimeKind::Rex,
            Some(b) if b.t3.is_some() => RuntimeKind::T3,
            _ if self.rex_enabled => RuntimeKind::Rex,
            _ => RuntimeKind::T3,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fake(RuntimeKind);

    impl AgentRuntime for Fake {
        fn kind(&self) -> RuntimeKind {
            self.0
        }
        fn capabilities(&self) -> BTreeSet<Capability> {
            BTreeSet::new()
        }
        fn is_installed(&self) -> bool {
            true
        }
        fn start(&self, _: &StartRequest) -> Result<Started, RuntimeError> {
            Err(RuntimeError::BranchExists("b".into()))
        }
        fn send(&self, _: &CardAgent, _: &SendRequest) -> Result<(), RuntimeError> {
            Ok(())
        }
        fn read(&self, _: &CardAgent, _: ReadRequest) -> Result<Vec<ThreadMessage>, RuntimeError> {
            Ok(Vec::new())
        }
        fn status(&self, agent: &CardAgent) -> Result<AgentSnapshot, RuntimeError> {
            Ok(AgentSnapshot::new(
                agent.thread_id.clone(),
                self.0,
                agent.status,
            ))
        }
        fn focus(&self, _: &CardAgent) -> Result<Option<String>, RuntimeError> {
            Ok(None)
        }
        fn settle(&self, _: &CardAgent, _: SettleRequest) -> Result<(), RuntimeError> {
            Ok(())
        }
    }

    #[test]
    fn rex_is_reachable_only_once_turned_on() {
        let mut registry = RuntimeRegistry::default();
        registry.register(Arc::new(Fake(RuntimeKind::T3)));
        registry.register(Arc::new(Fake(RuntimeKind::Rex)));
        assert_eq!(
            registry.get(RuntimeKind::T3).unwrap().kind(),
            RuntimeKind::T3
        );
        assert_eq!(
            registry.get(RuntimeKind::Rex).err(),
            Some(RuntimeError::Unavailable(RuntimeKind::Rex))
        );
        assert!(
            registry.registered(RuntimeKind::Rex).is_some(),
            "still there to stop what it runs"
        );
        assert_eq!(registry.interactive(None), RuntimeKind::T3);
        registry.rex_enabled = true;
        assert_eq!(
            registry.get(RuntimeKind::Rex).unwrap().kind(),
            RuntimeKind::Rex
        );
        assert_eq!(registry.interactive(None), RuntimeKind::Rex);
    }

    // T3StoreBackwardCompatibilityTests
    #[test]
    fn a_new_session_runs_where_its_board_works_and_else_where_the_setting_says() {
        use crate::board::fixtures::personal_board;
        let mut registry = RuntimeRegistry::default();
        let unlinked = personal_board("Chores");
        let (mut on_t3, mut on_rex) = (unlinked.clone(), unlinked.clone());
        on_t3.t3 =
            serde_json::from_str(r#"{"projectID":"p","projectTitle":"p","workspaceRoot":"/tmp"}"#)
                .unwrap();
        on_rex.rex = serde_json::from_str(r#"{"repoPath":"/tmp","repoTitle":"tmp"}"#).unwrap();
        for (rex_enabled, else_in) in [(false, RuntimeKind::T3), (true, RuntimeKind::Rex)] {
            registry.rex_enabled = rex_enabled;
            assert_eq!(registry.interactive(Some(&unlinked)), else_in);
            assert_eq!(registry.interactive(Some(&on_t3)), RuntimeKind::T3);
            assert_eq!(registry.interactive(Some(&on_rex)), RuntimeKind::Rex);
        }
    }
}
