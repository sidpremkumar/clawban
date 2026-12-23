//! Running agents in Rex: a pane for each, in a session per board.

mod labels;
mod settle;

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use clawban_domain::agent_runtime::{
    AgentRuntime, AgentSnapshot, Capability, ReadRequest, RexAgentRef, RexCli, RuntimeError,
    RuntimeKind, SendRequest, SettleRequest, StartIn, StartRequest, Started, ThreadMessage,
    WorktreeKind,
};
use clawban_domain::board::Board;
use clawban_domain::card::agent::{AgentStatus, CardAgent};
use clawban_domain::chat::transcript::ItemKind;
use clawban_domain::coordinator::CoordinatorThread;
use clawban_domain::coordinator::updates::CURRENT_VERSION;
use clawban_domain::ids::{AgentId, BoardId, CardId, RexBlockId, ThreadId};
use clawban_domain::time::Clock;
use clawban_rex_protocol::state::HookState;

pub use settle::{RemoveWorktree, SettleOptions};

use super::audit::{AuditLog, Entry};
use super::client::{Created, Inspection, NewWindow, RexClient, RexError};
use super::models::{self, LaunchRequest};
use super::redact::Redactor;
use super::telemetry::{Exit, Telemetry};
use super::transcript::{TranscriptReader, TranscriptSources};
use super::{cli_name, random_hex};
use crate::process::{SystemRunner, Tool};
use crate::worktree::{self, Confirmed, NewWorktree, Policy, RemoveOptions, Target, Worktrees};

const NO_WORKSPACE: &str = "This board or card has no Rex workspace configured.";
const NO_CARD: &str = "A Rex card agent needs a card to work on.";
const NO_PANE: &str = "Missing Rex session/block coordinates on this agent.";

/// Who runs in a pane, which decides what it may do in Clawban.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaneRole {
    Card,
    Captain,
    Minion,
}

impl PaneRole {
    /// Its name in tokens, panes and the audit log.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Card => "card",
            Self::Captain => "mate",
            Self::Minion => "minion",
        }
    }
}

/// Whom a token is for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TokenOwner {
    pub role: PaneRole,
    pub board: BoardId,
    pub card: Option<CardId>,
    pub agent: AgentId,
}

/// Gives each agent a token for Clawban's own tools, in a file only this user can read.
pub trait PaneTokens: Send + Sync {
    /// Makes a token that does nothing yet. Returns the file it is in.
    fn issue(&self, owner: &TokenOwner) -> Result<PathBuf, String>;
    /// Makes an agent's token work, for this pane.
    fn activate(&self, agent: &AgentId, block: &RexBlockId) -> Result<(), String>;
    /// Ends the tokens of these agents, in one step.
    fn revoke(&self, agents: &[AgentId]);
}

/// Finds the programs panes run.
pub trait Programs: Send + Sync {
    /// The absolute path of `tool`, if it's installed where it can be trusted.
    fn locate(&self, tool: Tool) -> Option<PathBuf>;
}

impl Programs for SystemRunner {
    fn locate(&self, tool: Tool) -> Option<PathBuf> {
        Self::locate(self, tool)
    }
}

/// What the user chose in the settings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RexSettings {
    /// The CLI of coordinators on boards that don't name one.
    pub captain_cli: RexCli,
    pub minion_cli: RexCli,
    /// Arguments to start each CLI with. See [`models::allowed_args`].
    pub claude_args: Vec<String>,
    pub codex_args: Vec<String>,
    pub agy_args: Vec<String>,
}

impl Default for RexSettings {
    fn default() -> Self {
        Self {
            captain_cli: RexCli::Claude,
            minion_cli: RexCli::Claude,
            claude_args: Vec::new(),
            codex_args: Vec::new(),
            agy_args: Vec::new(),
        }
    }
}

impl RexSettings {
    fn args(&self, cli: RexCli) -> &[String] {
        match cli {
            RexCli::Claude => &self.claude_args,
            RexCli::Codex => &self.codex_args,
            RexCli::Agy => &self.agy_args,
        }
    }
}

/// What the runtime is made of.
pub struct RexParts {
    pub client: RexClient,
    pub programs: Arc<dyn Programs>,
    pub worktrees: Worktrees,
    pub telemetry: Arc<Telemetry>,
    pub tokens: Arc<dyn PaneTokens>,
    pub audit: Arc<AuditLog>,
    pub redactor: Arc<Redactor>,
    pub clock: Arc<dyn Clock>,
    /// Asked at each start.
    pub settings: Arc<dyn Fn() -> RexSettings + Send + Sync>,
    /// Where long prompts go.
    pub prompts: PathBuf,
    pub home: PathBuf,
}

/// A coordinator to start.
#[derive(Clone, Copy, Debug)]
pub struct StartCoordinator<'a> {
    /// `false` for the captain.
    pub is_minion: bool,
    pub board: &'a Board,
    pub prompt: &'a str,
    /// `None` uses the board's choice, else the settings'.
    pub cli: Option<RexCli>,
    pub model: Option<&'a str>,
    pub window_label: Option<&'a str>,
}

/// Runs agents in Rex.
pub struct RexRuntime {
    parts: RexParts,
    /// One lock per board, so two agents that start at once don't each make the board's session.
    starting: Mutex<HashMap<BoardId, Arc<Mutex<()>>>>,
    /// How long to wait between looks at whether a closed pane is gone.
    exit_poll: Duration,
}

/// A pane to start an agent in.
struct PaneRequest<'a> {
    owner: TokenOwner,
    cli: RexCli,
    model: Option<&'a str>,
    prompt: &'a str,
    folder: &'a str,
    session_label: String,
    window_label: String,
}

/// Where a start got to when it failed.
struct FailedPane {
    error: RuntimeError,
    created: Option<Created>,
}

impl RexRuntime {
    pub fn new(parts: RexParts) -> Self {
        Self {
            parts,
            starting: Mutex::default(),
            exit_poll: Duration::from_millis(50),
        }
    }

    pub const fn client(&self) -> &RexClient {
        &self.parts.client
    }

    pub const fn telemetry(&self) -> &Arc<Telemetry> {
        &self.parts.telemetry
    }

    /// The transcript of an agent that works in `workspace`.
    pub fn transcript(&self, agent: RexAgentRef, workspace: &Path) -> TranscriptReader {
        let sources = TranscriptSources {
            projects: self.parts.home.join(".claude/projects"),
            client: self.parts.client.clone(),
            telemetry: Arc::clone(&self.parts.telemetry),
            redactor: Arc::clone(&self.parts.redactor),
            clock: Arc::clone(&self.parts.clock),
        };
        TranscriptReader::new(agent, workspace, sources)
    }

    /// Opens a pane with an agent in it, in the session of its board. On an error the token is revoked and the prompt's
    /// file deleted, but a pane that was made is still there.
    fn open_pane(&self, request: &PaneRequest<'_>) -> Result<RexAgentRef, FailedPane> {
        let parts = &self.parts;
        let owner = &request.owner;
        let mut created = None;
        let opened = self.try_open_pane(request, &mut created);
        match opened {
            Ok(agent) => {
                let entry = Entry::new("spawn").role(owner.role.name()).agent(&agent);
                parts.audit.record(entry.on(owner.board, owner.card));
                Ok(agent)
            }
            Err(error) => {
                parts.tokens.revoke(std::slice::from_ref(&owner.agent));
                models::delete_prompt(&owner.agent, &parts.prompts);
                Err(FailedPane { error, created })
            }
        }
    }

    fn try_open_pane(
        &self,
        request: &PaneRequest<'_>,
        opened: &mut Option<Created>,
    ) -> Result<RexAgentRef, RuntimeError> {
        let parts = &self.parts;
        let owner = &request.owner;
        let program = self.program_of(request.cli)?;
        let token_file = parts.tokens.issue(owner).map_err(RuntimeError::Failed)?;
        let settings = (parts.settings)();
        let launch = models::launch(
            &LaunchRequest {
                cli: request.cli,
                program: &program,
                model: request.model,
                prompt: request.prompt,
                agent: &owner.agent,
                user_args: settings.args(request.cli),
            },
            &parts.prompts,
        )
        .map_err(failed)?;
        let env = [
            (
                clawban_rex_protocol::AGENT_VARIABLE,
                owner.agent.to_string(),
            ),
            (
                "CLAWBAN_TOKEN_FILE",
                token_file.to_string_lossy().into_owned(),
            ),
            ("CLAWBAN_BOARD_ID", owner.board.to_string()),
            ("CLAWBAN_ROLE", owner.role.name().to_owned()),
            ("CLAWBAN_RUNTIME", "rex".to_owned()),
        ];
        let window = NewWindow {
            label: &request.window_label,
            folder: request.folder,
            command: &launch.command,
            env: &env,
        };
        let created = self
            .open_window(owner.board, &request.session_label, &window)
            .map_err(rex_failed)?;
        *opened = Some(created.clone());
        parts
            .tokens
            .activate(&owner.agent, &created.block)
            .map_err(RuntimeError::Failed)?;
        Ok(RexAgentRef {
            agent_id: owner.agent.clone(),
            session_id: created.session,
            window_id: created.window,
            block_id: created.block,
            cli: request.cli,
            model: request.model.map(str::to_owned),
            worktree_kind: WorktreeKind::None,
            pane_count: Some(1),
        })
    }

    /// Opens a window in the board's session, which it makes when it isn't there.
    fn open_window(
        &self,
        board: BoardId,
        session_label: &str,
        window: &NewWindow<'_>,
    ) -> Result<Created, RexError> {
        let turn = {
            let mut starting = self.starting.lock().unwrap_or_else(PoisonError::into_inner);
            Arc::clone(starting.entry(board).or_default())
        };
        let _turn = turn.lock().unwrap_or_else(PoisonError::into_inner);
        let client = &self.parts.client;
        // Not an answer when Rex isn't running: `new_session` starts it.
        let sessions = client.sessions().unwrap_or_default();
        match sessions
            .iter()
            .find(|session| session.label == session_label)
        {
            Some(session) => client.new_window(&session.id, window),
            None => client.new_session(session_label, window),
        }
    }

    fn program_of(&self, cli: RexCli) -> Result<PathBuf, RuntimeError> {
        self.parts.programs.locate(Tool::from(cli)).ok_or_else(|| {
            RuntimeError::Failed(format!(
                "{} CLI was not found in a trusted directory.",
                cli_name(cli)
            ))
        })
    }

    /// Starts a captain or minion in the board's repo.
    pub fn start_coordinator(
        &self,
        start: &StartCoordinator<'_>,
    ) -> Result<CoordinatorThread, RuntimeError> {
        let board = start.board;
        let workspace = board
            .rex
            .as_ref()
            .ok_or_else(|| RuntimeError::Failed(NO_WORKSPACE.to_owned()))?;
        let settings = (self.parts.settings)();
        let models = workspace.models.as_ref();
        let (role, choice, default) = match start.is_minion {
            true => (
                PaneRole::Minion,
                models.and_then(|models| models.minion.as_ref()),
                settings.minion_cli,
            ),
            false => (
                PaneRole::Captain,
                models.and_then(|models| models.captain.as_ref()),
                settings.captain_cli,
            ),
        };
        let label = match start.is_minion {
            true => "minion",
            false => "captain",
        };
        let agent = self
            .open_pane(&PaneRequest {
                owner: TokenOwner {
                    role,
                    board: board.id,
                    card: None,
                    agent: new_agent_id(),
                },
                cli: start
                    .cli
                    .or(choice.map(|choice| choice.cli))
                    .unwrap_or(default),
                model: start
                    .model
                    .or(choice.and_then(|choice| choice.model.as_deref())),
                prompt: start.prompt,
                folder: &workspace.repo_path,
                session_label: labels::session(
                    &board.name,
                    board.id,
                    workspace.session_name.as_deref(),
                ),
                window_label: start.window_label.unwrap_or(label).to_owned(),
            })
            .map_err(|failed| {
                if let Some(created) = &failed.created {
                    let _ = self.parts.client.close(&created.session, &created.block);
                }
                failed.error
            })?;
        Ok(CoordinatorThread {
            instructions_version: Some(CURRENT_VERSION),
            runtime: Some(RuntimeKind::Rex),
            rex: Some(agent.clone()),
            ..CoordinatorThread::new(thread_of(&agent), self.parts.clock.now().into())
        })
    }

    /// Sends a coordinator a message.
    pub fn send_to_coordinator(
        &self,
        coordinator: &CoordinatorThread,
        request: &SendRequest,
    ) -> Result<(), RuntimeError> {
        let reason = match request.automated {
            true => "coordinator_automated",
            false => "coordinator_interactive",
        };
        self.send_to(pane_of(coordinator.rex.as_ref())?, request, reason)
    }

    fn send_to(
        &self,
        agent: &RexAgentRef,
        request: &SendRequest,
        reason: &str,
    ) -> Result<(), RuntimeError> {
        let state = self.parts.telemetry.state(&agent.agent_id, &agent.block_id);
        self.parts
            .client
            .send(
                &agent.session_id,
                &agent.block_id,
                agent.cli,
                &request.message,
                request.automated,
                state,
            )
            .map_err(rex_failed)?;
        let entry = Entry::new("send").agent(agent).reason(reason);
        self.parts.audit.record(entry);
        Ok(())
    }

    /// How an agent is doing. `inspection` is what is in its session, so that agents in the same one need a single look.
    pub fn status_in(
        &self,
        agent: &CardAgent,
        inspection: &Result<Inspection, RexError>,
    ) -> Result<AgentSnapshot, RuntimeError> {
        let mut rex = pane_of(agent.rex.as_ref())?.clone();
        // Rex closes the pane of a program that ended, so how it ended counts before whether it's there.
        if let Some(exit) = self.parts.telemetry.exit_of(&rex.block_id) {
            return Ok(ended(agent, rex, exit));
        }
        let missing = |rex| snapshot(agent, rex, AgentStatus::Missing);
        let window = match inspection {
            Ok(inspection) => inspection.window_of(&rex.block_id),
            Err(error) if error.is_session_missing() => None,
            // Rex not answering says nothing about the agent.
            Err(error) => return Err(rex_failed(error.clone())),
        };
        let Some(window) = window else {
            return Ok(missing(rex));
        };
        rex.pane_count = u32::try_from(window.blocks.len()).ok();

        let program = self.parts.client.program(&rex.session_id, &rex.block_id);
        if let Some(code) = program.ok().and_then(|program| program.exit_code) {
            let exit = self.parts.telemetry.record_exit(&rex.block_id, code);
            return Ok(ended(agent, rex, exit));
        }

        let hook = self.parts.telemetry.snapshot(&rex.agent_id, &rex.block_id);
        let status = match hook.as_ref().map(|hook| hook.state) {
            Some(HookState::Waiting) => AgentStatus::Waiting,
            Some(HookState::Completed) => AgentStatus::Completed,
            Some(HookState::Failed) => AgentStatus::Failed,
            Some(HookState::Running) | None => AgentStatus::Running,
        };
        let updated_at = hook
            .as_ref()
            .map_or_else(|| self.parts.clock.now().into(), |hook| hook.updated_at);
        let message = hook.as_ref().and_then(|hook| hook.message.clone());
        let tool = hook.and_then(|hook| hook.tool_name);
        let mut now = snapshot(agent, rex, status);
        if status == AgentStatus::Waiting {
            let said = message.clone().filter(|message| !message.is_empty());
            let approve = tool.filter(|tool| !tool.is_empty());
            now.waiting_request = said
                .or_else(|| Some(format!("Approve {} in Rex", approve?)))
                .or_else(|| Some("Needs your input in Rex".to_owned()));
        }
        now.last_message = message;
        now.updated_at = Some(updated_at);
        now.last_finished_at = (status == AgentStatus::Completed).then_some(updated_at);
        Ok(now)
    }

    /// Takes a worktree away again that was made for an agent that didn't start.
    fn undo_start(
        &self,
        request: &StartRequest,
        repo: &Path,
        worktree: Option<&worktree::Created>,
        pane: Option<&Created>,
    ) {
        if let Some(pane) = pane {
            let _ = self.parts.client.close(&pane.session, &pane.block);
            // While it may still run, its worktree stays; the user finds it in the board's settings.
            if !self.wait_until_gone(&pane.session, &pane.block) {
                return;
            }
        }
        let Some(worktree) = worktree else {
            return;
        };
        let target = Target {
            repo,
            path: &worktree.path,
            kind: worktree.kind,
            branch: Some(&worktree.branch),
            policy: Policy::LocalOnly,
            known_prs: &[],
        };
        let approve_clove_steps = matches!(&request.start_in, StartIn::Rex { workspace, .. } if workspace.approve_clove_steps);
        let options = RemoveOptions {
            approve_clove_steps,
            keep_forks: true,
            force: false,
        };
        // One that can't go safely stays; the user finds it in the board's settings.
        let confirmed = Confirmed::for_failed_start(worktree);
        let _ = self.parts.worktrees.remove(&target, options, confirmed);
    }
}

impl AgentRuntime for RexRuntime {
    fn kind(&self) -> RuntimeKind {
        RuntimeKind::Rex
    }

    fn capabilities(&self) -> BTreeSet<Capability> {
        BTreeSet::new()
    }

    fn is_installed(&self) -> bool {
        self.parts.programs.locate(Tool::Rex).is_some()
    }

    fn start(&self, request: &StartRequest) -> Result<Started, RuntimeError> {
        let StartIn::Rex {
            workspace,
            cli,
            model,
        } = &request.start_in
        else {
            return Err(RuntimeError::Failed(NO_WORKSPACE.to_owned()));
        };
        // Before a worktree is made for nothing. Its token has to name the card.
        let card = request
            .card
            .ok_or_else(|| RuntimeError::Failed(NO_CARD.to_owned()))?;
        self.program_of(*cli)?;
        let repo = Path::new(&workspace.repo_path);
        let worktree = match &request.branch {
            Some(branch) if request.use_worktree => {
                let base = request.base_branch.as_deref();
                let new = NewWorktree {
                    repo,
                    branch,
                    base: base.unwrap_or(&workspace.base_branch),
                    use_clove: workspace.use_clove,
                    approve_clove_steps: workspace.approve_clove_steps,
                };
                Some(self.parts.worktrees.create(&new).map_err(failed)?)
            }
            _ => None,
        };
        let path = worktree
            .as_ref()
            .map(|worktree| worktree.path.to_string_lossy().into_owned());
        let agent_id = new_agent_id();
        let end = &agent_id.as_str()[agent_id.as_str().len() - 6..];
        let choice = workspace.models.as_ref();
        let choice = choice.and_then(|models| models.agent.as_ref());
        let opened = self.open_pane(&PaneRequest {
            window_label: labels::window(request.title.as_deref(), &format!("card-{end}")),
            owner: TokenOwner {
                role: PaneRole::Card,
                board: request.board,
                card: Some(card),
                agent: agent_id,
            },
            cli: *cli,
            model: model
                .as_deref()
                .or(choice.and_then(|choice| choice.model.as_deref())),
            prompt: &request.prompt,
            folder: path.as_deref().unwrap_or(&workspace.repo_path),
            session_label: labels::session(
                &request.board_name,
                request.board,
                workspace.session_name.as_deref(),
            ),
        });
        let mut rex = match opened {
            Ok(rex) => rex,
            Err(failed) => {
                self.undo_start(request, repo, worktree.as_ref(), failed.created.as_ref());
                return Err(failed.error);
            }
        };
        let mut branch = request.branch.clone();
        if let Some(worktree) = worktree {
            rex.worktree_kind = worktree.kind;
            branch = Some(worktree.branch);
        }
        Ok(Started {
            thread: thread_of(&rex),
            link: None,
            runtime: RuntimeKind::Rex,
            rex: Some(rex),
            branch,
            worktree_path: path,
        })
    }

    fn send(&self, agent: &CardAgent, request: &SendRequest) -> Result<(), RuntimeError> {
        let reason = match request.automated {
            true => "automated",
            false => "interactive",
        };
        self.send_to(pane_of(agent.rex.as_ref())?, request, reason)
    }

    fn read(
        &self,
        agent: &CardAgent,
        request: ReadRequest,
    ) -> Result<Vec<ThreadMessage>, RuntimeError> {
        let rex = pane_of(agent.rex.as_ref())?.clone();
        let workspace = agent
            .worktree_path
            .as_deref()
            .map_or(&*self.parts.home, Path::new);
        let items = self.transcript(rex, workspace).read();
        let mut messages: Vec<ThreadMessage> = items
            .into_iter()
            .filter_map(|item| match item.kind {
                ItemKind::Message { is_user, text, .. } => Some(ThreadMessage {
                    by_agent: !is_user,
                    text,
                    at: None,
                }),
                _ => None,
            })
            .collect();
        messages.drain(..messages.len().saturating_sub(request.limit));
        Ok(messages)
    }

    fn status(&self, agent: &CardAgent) -> Result<AgentSnapshot, RuntimeError> {
        let rex = pane_of(agent.rex.as_ref())?;
        if let Some(exit) = self.parts.telemetry.exit_of(&rex.block_id) {
            return Ok(ended(agent, rex.clone(), exit));
        }
        self.status_in(agent, &self.parts.client.inspect(&rex.session_id))
    }

    fn focus(&self, agent: &CardAgent) -> Result<Option<String>, RuntimeError> {
        let rex = pane_of(agent.rex.as_ref())?;
        Ok(self.parts.client.focus(&rex.session_id, &rex.block_id))
    }

    fn settle(&self, agent: &CardAgent, request: SettleRequest) -> Result<(), RuntimeError> {
        if !request.settled {
            return Err(RuntimeError::Unsupported {
                runtime: RuntimeKind::Rex,
                capability: Capability::Unsettle,
            });
        }
        let remove_worktree = request.remove_worktree.then(RemoveWorktree::default);
        self.settle_with(agent, &SettleOptions { remove_worktree })
    }
}

fn new_agent_id() -> AgentId {
    AgentId::new(format!("cb_{}", random_hex(16)))
}

fn thread_of(agent: &RexAgentRef) -> ThreadId {
    ThreadId::new(format!("rex:{}", agent.block_id))
}

fn pane_of(rex: Option<&RexAgentRef>) -> Result<&RexAgentRef, RuntimeError> {
    rex.ok_or_else(|| RuntimeError::Failed(NO_PANE.to_owned()))
}

fn failed(error: impl std::error::Error) -> RuntimeError {
    RuntimeError::Failed(error.to_string())
}

fn rex_failed(error: RexError) -> RuntimeError {
    match error {
        RexError::NotInstalled => RuntimeError::NotInstalled(RuntimeKind::Rex),
        other => failed(other),
    }
}

fn snapshot(agent: &CardAgent, rex: RexAgentRef, status: AgentStatus) -> AgentSnapshot {
    AgentSnapshot {
        rex: Some(rex),
        ..AgentSnapshot::new(agent.thread_id.clone(), RuntimeKind::Rex, status)
    }
}

fn ended(agent: &CardAgent, rex: RexAgentRef, exit: Exit) -> AgentSnapshot {
    let is_fine = exit.code == 0;
    let status = match is_fine {
        true => AgentStatus::Completed,
        false => AgentStatus::Failed,
    };
    AgentSnapshot {
        updated_at: Some(exit.at),
        last_finished_at: is_fine.then_some(exit.at),
        failure: (!is_fine).then(|| format!("Rex agent exited with status {}.", exit.code)),
        failed_at: (!is_fine).then_some(exit.at),
        ..snapshot(agent, rex, status)
    }
}

#[cfg(test)]
mod tests;
