//! The one way out: everything Clawban does by itself to an agent, GitHub or Linear goes through [`Outbound`].
//!
//! It owns the [`Hands`] that can act, and nobody else gets them. Without a [`Permit`] it is a dry run: it writes down
//! what it would have done, and does nothing.

mod github;
pub mod live;
mod real;
mod threads;

use std::collections::VecDeque;
use std::convert::Infallible;
use std::fmt;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use clawban_domain::agent_runtime::{RexCli, RuntimeError, SendRequest, StartRequest, Started};
use clawban_domain::board::Board;
use clawban_domain::board::column::LinearState;
use clawban_domain::board::workspace::{RexCliChoice, ThreadModel};
use clawban_domain::card::agent::CardAgent;
use clawban_domain::coordinator::CoordinatorThread;
use clawban_domain::ids::{
    BoardId, CardId, LinearIssueId, LinearMilestoneId, LinearProjectId, LinearStateId,
    LinearTeamId, ThreadId, TranscriptItemId,
};
use clawban_domain::mission::linear::RemoteMilestone;
use clawban_domain::time::{Span, Timestamp};
use clawban_integrations::clove::CloveError;
use clawban_integrations::github::GhError;
use clawban_integrations::github::labels::LabelError;
use clawban_integrations::hex::mcp::{HexMcpError, HexMcpSetup};
use clawban_integrations::linear::model::NewProject;
use clawban_integrations::linear::sync::{Executed, Plan};
use clawban_integrations::linear::{LinearApi, LinearError};
use clawban_integrations::rex::RexError;
use clawban_integrations::rex::hooks::{HookError, HookInstaller};
use clawban_integrations::rex::runtime::RemoveWorktree;
use clawban_integrations::t3::requests::{AnswerError, PendingRequest, Response};
use clawban_integrations::worktree::{Candidate, SweepResult};

use crate::ports::{AgentCli, CliRegistration, PortError};
use live::{LiveRefused, Permit};

pub use github::{GitHubAct, GitHubDone};
pub use real::{RealHands, RealHandsParts};
pub use threads::{ThreadAct, ThreadError};

/// How many acts are remembered to show.
const REMEMBERED: usize = 500;

/// Who asks for something to be done in T3.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asker {
    User,
    /// An agent, through a tool. It can't have Clawban connect to T3, which is the user's to decide.
    Tool,
}

/// Which part a coordinator session is started for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Captain,
    Minion,
    MissionMate,
}

/// A coordinator session to start.
#[derive(Clone, Copy, Debug)]
pub struct StartCoordinator<'a> {
    pub part: Part,
    pub board: &'a Board,
    pub title: &'a str,
    pub prompt: &'a str,
    /// The T3 model; `None` is T3's own choice. Rex boards name theirs in their workspace.
    pub model: Option<&'a ThreadModel>,
    /// What this one runs in on a Rex board, when that isn't the board's usual.
    pub rex: Option<&'a RexCliChoice>,
    /// The name of its Rex window; `None` is the part's own.
    pub window: Option<&'a str>,
}

/// A thread to file away as done, or to take back out.
#[derive(Clone, Debug, Default)]
pub struct Settle {
    pub settled: bool,
    /// Remove the worktree of an agent in Rex along with its pane.
    pub worktree: Option<RemoveWorktree>,
}

impl Settle {
    pub const fn to(settled: bool) -> Self {
        Self {
            settled,
            worktree: None,
        }
    }
}

/// Worktrees of a repo that the user picked to be removed.
#[derive(Clone, Copy, Debug)]
pub struct Sweep<'a> {
    pub repo: &'a Path,
    pub picked: &'a [Candidate],
    /// Clove may run the repo's own steps while it removes one.
    pub approve_clove_steps: bool,
}

/// What can act on the outside world. Every call blocks.
pub trait Hands: Send + Sync {
    fn send(&self, agent: &CardAgent, request: &SendRequest) -> Result<(), RuntimeError>;
    fn send_to_coordinator(
        &self,
        to: &CoordinatorThread,
        request: &SendRequest,
    ) -> Result<(), RuntimeError>;
    fn settle(&self, agent: &CardAgent, request: &Settle) -> Result<(), RuntimeError>;
    /// Gets Clawban leave to change threads in T3.
    fn connect_to_t3(&self) -> Result<(), RuntimeError>;
    /// Adds Clawban's hook to the CLI's own settings, or takes it out.
    fn set_rex_hook(
        &self,
        installer: &HookInstaller,
        cli: RexCli,
        install: bool,
    ) -> Result<(), HookError>;
    /// Adds Clawban's MCP tools to an agent CLI's own settings, or takes them out.
    fn set_tools(
        &self,
        clis: &dyn CliRegistration,
        cli: AgentCli,
        add: bool,
    ) -> Result<(), PortError>;
    fn set_hex_mcp(&self, setup: &HexMcpSetup, cli: AgentCli, add: bool)
    -> Result<(), HexMcpError>;
    /// Has T3 make the worktrees of the repo at `root` with Clove, or stops that, by its t3.json.
    fn set_clove(&self, root: &Path, on: bool) -> Result<(), CloveError>;
    /// Removes worktrees, each only if it passes every check again now.
    fn sweep(&self, sweep: Sweep<'_>) -> Result<SweepResult, Infallible>;
    /// Forgets what Clawban keeps for an agent in Rex whose pane goes on without it.
    fn let_go(&self, agent: &CardAgent) -> Result<(), RuntimeError>;
    /// Ends a coordinator's session: settles its T3 thread, or lets go of its Rex pane.
    fn retire(&self, coordinator: &CoordinatorThread) -> Result<(), RuntimeError>;
    fn start(&self, request: &StartRequest) -> Result<Started, RuntimeError>;
    fn start_coordinator(
        &self,
        request: &StartCoordinator<'_>,
    ) -> Result<CoordinatorThread, RuntimeError>;
    fn rename(&self, thread: &ThreadId, title: &str) -> Result<(), RuntimeError>;
    /// Has T3 make up a title for the thread.
    fn regenerate_title(&self, thread: &ThreadId) -> Result<(), RuntimeError>;
    /// Makes the thread's next message start a fresh agent session. Returns how many were ended.
    fn restart_session(&self, thread: &ThreadId) -> Result<usize, RuntimeError>;
    /// Does what only T3 can to one of its threads.
    fn change_thread(
        &self,
        thread: &ThreadId,
        act: &ThreadAct,
        by: Asker,
    ) -> Result<(), ThreadError>;
    /// Answers a request that a thread in T3 waits on.
    fn answer(
        &self,
        thread: &ThreadId,
        request: &PendingRequest,
        response: &Response,
    ) -> Result<(), AnswerError>;
    fn add_labels(&self, pull: &str, labels: &[String]) -> Result<(), LabelError>;
    fn remove_labels(&self, pull: &str, labels: &[String]) -> Result<(), LabelError>;
    fn change_github(&self, act: &GitHubAct) -> Result<GitHubDone, GhError>;
    /// Makes a sync's changes in Linear.
    fn write_linear(&self, plan: &Plan) -> Result<Executed, PortError>;
    fn save_milestone(&self, write: &MilestoneWrite) -> Result<RemoteMilestone, LinearError>;
    fn create_project(&self, draft: &ProjectDraft) -> Result<NewProject, LinearError>;
    fn move_issue(&self, issue: &LinearIssueId, to: &LinearStateId) -> Result<(), LinearError>;
}

/// A mission's milestone as Linear should have it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MilestoneWrite {
    pub to: MilestonePlace,
    pub name: String,
    pub goal: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MilestonePlace {
    /// There is none yet.
    NewIn(LinearProjectId),
    There(LinearMilestoneId),
}

impl MilestoneWrite {
    pub(crate) fn run(&self, linear: &dyn LinearApi) -> Result<RemoteMilestone, LinearError> {
        let goal = self.goal.as_str();
        match &self.to {
            MilestonePlace::NewIn(project) => {
                let goal = Some(goal).filter(|goal| !goal.is_empty());
                linear.create_milestone(project, &self.name, goal)
            }
            // An empty goal clears the description.
            MilestonePlace::There(id) => linear.update_milestone(id, &self.name, Some(goal)),
        }
    }
}

/// A new project for Linear.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectDraft {
    pub name: String,
    pub description: Option<String>,
    /// Linear wants at least one.
    pub teams: Vec<LinearTeamId>,
}

impl ProjectDraft {
    pub(crate) fn run(&self, linear: &dyn LinearApi) -> Result<NewProject, LinearError> {
        linear.create_project(&self.name, self.description.as_deref(), &self.teams)
    }
}

/// Something done, or not done, to the outside world.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Act {
    Send {
        thread: ThreadId,
        message: String,
    },
    Settle {
        thread: ThreadId,
        settled: bool,
    },
    ConnectToT3,
    SetRexHook {
        cli: RexCli,
        install: bool,
    },
    SetTools {
        cli: AgentCli,
        add: bool,
    },
    SetHexMcp {
        cli: AgentCli,
        add: bool,
    },
    SetClove {
        folder: String,
        on: bool,
    },
    /// The names of the worktrees.
    Sweep(Vec<String>),
    LetGo(ThreadId),
    Retire(ThreadId),
    Start {
        card: Option<CardId>,
        title: String,
    },
    StartCoordinator {
        part: Part,
        board: BoardId,
        title: String,
    },
    Rename {
        thread: ThreadId,
        title: String,
    },
    RegenerateTitle(ThreadId),
    RestartSession(ThreadId),
    ChangeThread {
        thread: ThreadId,
        act: ThreadAct,
    },
    /// Which request was answered. The answer can be a secret, so it is left out.
    Answer {
        thread: ThreadId,
        request: TranscriptItemId,
    },
    AddLabels {
        pull: String,
        labels: Vec<String>,
    },
    RemoveLabels {
        pull: String,
        labels: Vec<String>,
    },
    ChangeGitHub(GitHubAct),
    /// How many changes a sync has for Linear.
    WriteLinear(usize),
    /// Makes the milestone, or changes the one there is.
    SaveMilestone(String),
    /// Its name.
    CreateProject(String),
    MoveIssue {
        issue: String,
        state: String,
    },
}

impl fmt::Display for Act {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Send { thread, message } => write!(f, "send to {thread}: {message}"),
            Self::Settle { thread, settled } => {
                let what = if *settled { "settle" } else { "unsettle" };
                write!(f, "{what} {thread}")
            }
            Self::ConnectToT3 => write!(f, "connect to T3 Code"),
            Self::SetRexHook { cli, install } => {
                let what = if *install { "install" } else { "remove" };
                write!(f, "{what} Clawban's hooks in {}", cli.display_name())
            }
            Self::SetTools { cli, add } => {
                let (what, side) = if *add {
                    ("add", "to")
                } else {
                    ("remove", "from")
                };
                write!(f, "{what} Clawban's tools {side} {}", cli.name())
            }
            Self::SetHexMcp { cli, add } => {
                let (what, side) = if *add {
                    ("add", "to")
                } else {
                    ("remove", "from")
                };
                write!(f, "{what} Hex MCP {side} {}", cli.name())
            }
            Self::SetClove { folder, on } => {
                let what = if *on {
                    "add Clove to"
                } else {
                    "take Clove out of"
                };
                write!(f, "{what} t3.json in {folder}")
            }
            Self::Sweep(names) => write!(f, "remove the worktrees {}", names.join(", ")),
            Self::LetGo(thread) => write!(f, "let go of {thread}"),
            Self::Retire(thread) => write!(f, "end the session of {thread}"),
            Self::Start { title, .. } => write!(f, "start an agent: {title}"),
            Self::StartCoordinator { title, .. } => write!(f, "start {title}"),
            Self::Rename { thread, title } => write!(f, "rename {thread} to {title}"),
            Self::RegenerateTitle(thread) => write!(f, "have T3 title {thread}"),
            Self::RestartSession(thread) => write!(f, "restart the session of {thread}"),
            Self::ChangeThread { thread, act } => write!(f, "in {thread}: {act}"),
            Self::Answer { thread, request } => write!(f, "answer {request} in {thread}"),
            Self::AddLabels { pull, labels } => {
                write!(f, "label {pull} with {}", labels.join(", "))
            }
            Self::RemoveLabels { pull, labels } => {
                write!(f, "take {} off {pull}", labels.join(", "))
            }
            Self::ChangeGitHub(act) => act.fmt(f),
            Self::WriteLinear(1) => f.write_str("make 1 change in Linear"),
            Self::WriteLinear(count) => write!(f, "make {count} changes in Linear"),
            Self::SaveMilestone(name) => write!(f, "save the Linear milestone {name}"),
            Self::CreateProject(name) => write!(f, "create the Linear project {name}"),
            Self::MoveIssue { issue, state } => write!(f, "move {issue} to {state} in Linear"),
        }
    }
}

/// What became of an act.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fate {
    /// It was handed over. Whether it worked is the caller's to tell.
    Done,
    /// Nothing happened: this is a dry run.
    DryRun,
    /// Nothing happened: the shipped app got in the way.
    Held(LiveRefused),
}

/// An act as it is remembered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub at: Timestamp,
    pub act: Act,
    pub fate: Fate,
}

/// The answer to an act that was allowed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer<T> {
    /// It was done, and this came of it.
    Done(T),
    /// It would have been. See [`Outbound::entries`].
    DryRun,
}

impl<T> Answer<T> {
    pub fn done(self) -> Option<T> {
        match self {
            Self::Done(value) => Some(value),
            Self::DryRun => None,
        }
    }
}

/// Why an act wasn't done, when it wasn't for a dry run.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum OutboundError<E> {
    #[error(transparent)]
    Held(#[from] LiveRefused),
    /// Rex held an automated message back: the pane is at work, asks the user something, or hasn't said how it is.
    #[error("{0}")]
    Busy(String),
    /// The branch of a new agent is there already.
    #[error("a branch named `{0}` already exists")]
    BranchTaken(String),
    #[error("{0}")]
    Failed(E),
}

impl OutboundError<RuntimeError> {
    /// Tells [`Self::Busy`] from a failure. The runtime hands on only Rex's words, so this one place compares them.
    fn of_send(self) -> Self {
        let blocked = RexError::NotReady(String::new()).to_string();
        match self {
            Self::Failed(RuntimeError::Failed(why)) if why.starts_with(blocked.trim_end()) => {
                Self::Busy(why)
            }
            other => other,
        }
    }

    /// Tells [`Self::BranchTaken`] from a failure. T3 says it in words only, so this one place compares them.
    fn of_start(self, branch: Option<&str>) -> Self {
        let Some(branch) = branch else { return self };
        let words = format!("branch \"{}\" already exists", branch.to_lowercase());
        match self {
            Self::Failed(RuntimeError::BranchExists(name)) => Self::BranchTaken(name),
            Self::Failed(RuntimeError::Failed(why)) if why.to_lowercase().contains(&words) => {
                Self::BranchTaken(branch.to_owned())
            }
            other => other,
        }
    }
}

pub type Acted<T, E = RuntimeError> = Result<Answer<T>, OutboundError<E>>;

/// How something that is tried again later went the last time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Attempt {
    At(Timestamp),
    /// A dry run wrote it down, and once is enough.
    Withheld,
}

impl Attempt {
    pub const fn of<T, E>(answer: &Acted<T, E>, now: Timestamp) -> Self {
        match answer {
            Ok(Answer::DryRun) => Self::Withheld,
            _ => Self::At(now),
        }
    }

    /// It is too early to try again.
    pub fn holds(self, now: Timestamp, wait: Span) -> bool {
        match self {
            Self::At(at) => now.since(at) < wait,
            Self::Withheld => true,
        }
    }
}

enum Mode {
    DryRun,
    Live {
        hands: Arc<dyn Hands>,
        permit: Permit,
    },
}

/// Counts of what went through the gate.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    pub sent: usize,
    /// Written down instead of done.
    pub withheld: usize,
}

#[derive(Default)]
struct Log {
    entries: VecDeque<Entry>,
    tally: Tally,
}

/// The gate. Clones share it.
#[derive(Clone)]
pub struct Outbound {
    mode: Arc<Mode>,
    log: Arc<Mutex<Log>>,
    clock: Arc<dyn clawban_domain::time::Clock>,
}

impl fmt::Debug for Outbound {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut out = f.debug_struct("Outbound");
        out.field("live", &self.is_live()).finish_non_exhaustive()
    }
}

impl Outbound {
    /// Does nothing but write down. It isn't even given anything to act with.
    pub fn dry_run(clock: Arc<dyn clawban_domain::time::Clock>) -> Self {
        Self::new(Mode::DryRun, clock)
    }

    /// Acts through `hands` for as long as `permit` holds.
    pub fn live(
        hands: Arc<dyn Hands>,
        permit: Permit,
        clock: Arc<dyn clawban_domain::time::Clock>,
    ) -> Self {
        Self::new(Mode::Live { hands, permit }, clock)
    }

    fn new(mode: Mode, clock: Arc<dyn clawban_domain::time::Clock>) -> Self {
        Self {
            mode: Arc::new(mode),
            log: Arc::default(),
            clock,
        }
    }

    pub fn is_live(&self) -> bool {
        matches!(&*self.mode, Mode::Live { .. })
    }

    fn log(&self) -> MutexGuard<'_, Log> {
        self.log.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The last acts, oldest first.
    pub fn entries(&self) -> Vec<Entry> {
        self.log().entries.iter().cloned().collect()
    }

    pub fn tally(&self) -> Tally {
        self.log().tally
    }

    /// Such as `dry-run, 0 sent`.
    pub fn summary(&self) -> String {
        let mode = if self.is_live() { "live" } else { "dry-run" };
        format!("{mode}, {} sent", self.tally().sent)
    }

    fn act<T, E>(&self, act: Act, run: impl FnOnce(&dyn Hands) -> Result<T, E>) -> Acted<T, E> {
        let allowed = match &*self.mode {
            Mode::DryRun => Err(Fate::DryRun),
            Mode::Live { hands, permit } => permit.check().map(|()| hands).map_err(Fate::Held),
        };
        let at = self.clock.now().into();
        let fate = allowed.as_ref().err().copied().unwrap_or(Fate::Done);
        {
            let mut log = self.log();
            match fate {
                Fate::Done => log.tally.sent += 1,
                Fate::DryRun | Fate::Held(_) => log.tally.withheld += 1,
            }
            log.entries.push_back(Entry { at, act, fate });
            if log.entries.len() > REMEMBERED {
                log.entries.pop_front();
            }
        }
        match allowed {
            Ok(hands) => run(&**hands)
                .map(Answer::Done)
                .map_err(OutboundError::Failed),
            Err(Fate::Held(why)) => Err(why.into()),
            Err(_) => Ok(Answer::DryRun),
        }
    }

    pub fn send(&self, agent: &CardAgent, request: &SendRequest) -> Acted<()> {
        let act = Act::Send {
            thread: agent.thread_id.clone(),
            message: request.message.clone(),
        };
        let sent = self.act(act, |hands| hands.send(agent, request));
        sent.map_err(OutboundError::of_send)
    }

    pub fn send_to_coordinator(&self, to: &CoordinatorThread, request: &SendRequest) -> Acted<()> {
        let act = Act::Send {
            thread: to.thread_id.clone(),
            message: request.message.clone(),
        };
        let sent = self.act(act, |hands| hands.send_to_coordinator(to, request));
        sent.map_err(OutboundError::of_send)
    }

    pub fn settle(&self, agent: &CardAgent, request: &Settle) -> Acted<()> {
        let act = Act::Settle {
            thread: agent.thread_id.clone(),
            settled: request.settled,
        };
        self.act(act, |hands| hands.settle(agent, request))
    }

    pub fn connect_to_t3(&self) -> Acted<()> {
        self.act(Act::ConnectToT3, |hands| hands.connect_to_t3())
    }

    pub fn set_rex_hook(
        &self,
        installer: &HookInstaller,
        cli: RexCli,
        install: bool,
    ) -> Acted<(), HookError> {
        let act = Act::SetRexHook { cli, install };
        self.act(act, |hands| hands.set_rex_hook(installer, cli, install))
    }

    pub fn set_tools(
        &self,
        clis: &dyn CliRegistration,
        cli: AgentCli,
        add: bool,
    ) -> Acted<(), PortError> {
        let act = Act::SetTools { cli, add };
        self.act(act, |hands| hands.set_tools(clis, cli, add))
    }

    pub fn set_hex_mcp(
        &self,
        setup: &HexMcpSetup,
        cli: AgentCli,
        add: bool,
    ) -> Acted<(), HexMcpError> {
        let act = Act::SetHexMcp { cli, add };
        self.act(act, |hands| hands.set_hex_mcp(setup, cli, add))
    }

    pub fn set_clove(&self, root: &Path, on: bool) -> Acted<(), CloveError> {
        let folder = root.display().to_string();
        self.act(Act::SetClove { folder, on }, |hands| {
            hands.set_clove(root, on)
        })
    }

    pub fn sweep(&self, sweep: Sweep<'_>) -> Acted<SweepResult, Infallible> {
        let names = sweep.picked.iter().map(Candidate::name).collect();
        self.act(Act::Sweep(names), |hands| hands.sweep(sweep))
    }

    pub fn let_go(&self, agent: &CardAgent) -> Acted<()> {
        let act = Act::LetGo(agent.thread_id.clone());
        self.act(act, |hands| hands.let_go(agent))
    }

    pub fn retire(&self, coordinator: &CoordinatorThread) -> Acted<()> {
        let act = Act::Retire(coordinator.thread_id.clone());
        self.act(act, |hands| hands.retire(coordinator))
    }

    pub fn start(&self, request: &StartRequest) -> Acted<Started> {
        let act = Act::Start {
            card: request.card,
            title: request.title.clone().unwrap_or_default(),
        };
        let started = self.act(act, |hands| hands.start(request));
        started.map_err(|why| why.of_start(request.branch.as_deref()))
    }

    pub fn start_coordinator(&self, request: &StartCoordinator<'_>) -> Acted<CoordinatorThread> {
        let act = Act::StartCoordinator {
            part: request.part,
            board: request.board.id,
            title: request.title.to_owned(),
        };
        self.act(act, |hands| hands.start_coordinator(request))
    }

    pub fn rename(&self, thread: &ThreadId, title: &str) -> Acted<()> {
        let act = Act::Rename {
            thread: thread.clone(),
            title: title.to_owned(),
        };
        self.act(act, |hands| hands.rename(thread, title))
    }

    pub fn regenerate_title(&self, thread: &ThreadId) -> Acted<()> {
        self.act(Act::RegenerateTitle(thread.clone()), |hands| {
            hands.regenerate_title(thread)
        })
    }

    pub fn restart_session(&self, thread: &ThreadId) -> Acted<usize> {
        self.act(Act::RestartSession(thread.clone()), |hands| {
            hands.restart_session(thread)
        })
    }

    pub fn add_labels(&self, pull: &str, labels: &[String]) -> Acted<(), LabelError> {
        let act = Act::AddLabels {
            pull: pull.to_owned(),
            labels: labels.to_vec(),
        };
        self.act(act, |hands| hands.add_labels(pull, labels))
    }

    pub fn remove_labels(&self, pull: &str, labels: &[String]) -> Acted<(), LabelError> {
        let act = Act::RemoveLabels {
            pull: pull.to_owned(),
            labels: labels.to_vec(),
        };
        self.act(act, |hands| hands.remove_labels(pull, labels))
    }

    /// Makes a sync's changes in Linear. A plan without any needs no leave and leaves no trace.
    pub fn write_linear(&self, plan: &Plan) -> Acted<Executed, PortError> {
        let pushes = plan.ops.iter().filter(|op| op.is_push()).count();
        self.act(Act::WriteLinear(pushes), |hands| hands.write_linear(plan))
    }

    pub fn save_milestone(&self, write: &MilestoneWrite) -> Acted<RemoteMilestone, LinearError> {
        self.act(Act::SaveMilestone(write.name.clone()), |hands| {
            hands.save_milestone(write)
        })
    }

    pub fn create_project(&self, draft: &ProjectDraft) -> Acted<NewProject, LinearError> {
        self.act(Act::CreateProject(draft.name.clone()), |hands| {
            hands.create_project(draft)
        })
    }

    pub fn move_issue(&self, issue: &LinearIssueId, to: &LinearState) -> Acted<(), LinearError> {
        let act = Act::MoveIssue {
            issue: issue.to_string(),
            state: to.name.clone(),
        };
        self.act(act, |hands| hands.move_issue(issue, &to.id))
    }
}

pub mod fakes;
#[cfg(test)]
mod tests;
