//! Where the pane's data comes from: the fixtures, or this Mac. Neither changes anything of the user's.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use clawban_domain::agent_runtime::{RexCli, WorktreeKind};
use clawban_domain::ids::{AgentId, RexBlockId};
use clawban_domain::time::{Clock, SystemClock, Timestamp};
use clawban_integrations::clove::{self, Layout};
use clawban_integrations::process::{ProcessRunner, SystemRunner, Tool};
use clawban_integrations::rex::hooks::{ConfigFiles, HookError, HookInstaller, HookStatus};
use clawban_integrations::rex::import;
use clawban_integrations::rex::private_files;
use clawban_integrations::rex::telemetry::{RexEvent, Telemetry};
use clawban_integrations::rex::{RexClient, RexError};
use clawban_integrations::worktree::state::State;
use clawban_integrations::worktree::{Candidate, WorktreeError, Worktrees};
use clawban_store::paths::{self, DataRoot, RootError};
use serde_json::{Value, json};

use super::diff::{self, Line};

pub const CLIS: [RexCli; 3] = [RexCli::Claude, RexCli::Codex, RexCli::Agy];

const WORKTREES: &str =
    include_str!("../../../../../crates/clawban-integrations/fixtures/rex/worktrees.json");
const STREAM: &str =
    include_str!("../../../../../crates/clawban-integrations/fixtures/rex/telemetry.jsonl");
/// Where the hook is in an installed dev build. The shipped app's is in `Clawban.app`, and its entries aren't ours.
const HOOK: &str = "/Applications/Clawban Lab.app/Contents/MacOS/clawban-rex-hook";
/// Whose settings the samples are.
const SAMPLE_HOME: &str = "/Users/sam";
const AGENT: &str = "cb_0123456789abcdef0123456789abcdef";
const BLOCK: &str = "block:01a2726e-b61e-7f43-9f7e-50d7a73c0b42";

/// A worktree in the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub branch: String,
    pub path: String,
    pub card: Option<String>,
    pub kind: &'static str,
    pub state: State,
    /// Why it can't be swept. Empty when it can.
    pub kept_because: Vec<String>,
    pub bytes: Option<u64>,
}

impl From<Candidate> for Row {
    fn from(found: Candidate) -> Self {
        let folder = || found.path.file_name().unwrap_or_default().to_string_lossy();
        Self {
            branch: found
                .branch
                .clone()
                .unwrap_or_else(|| folder().into_owned()),
            path: found.path.to_string_lossy().into_owned(),
            card: found.card_title.clone(),
            kind: kind_name(found.kind),
            state: found.state(),
            kept_because: found
                .report
                .violations
                .iter()
                .map(|v| v.summary())
                .collect(),
            bytes: found.bytes,
        }
    }
}

const fn kind_name(kind: WorktreeKind) -> &'static str {
    match kind {
        WorktreeKind::Clove => "Clove clone",
        WorktreeKind::Git | WorktreeKind::None => "git worktree",
    }
}

pub fn sample_worktrees() -> Vec<Row> {
    let rows: Vec<Value> = serde_json::from_str(WORKTREES).unwrap_or_default();
    let text = |row: &Value, key: &str| row[key].as_str().map(str::to_owned);
    let row = |row: &Value| Row {
        branch: text(row, "branch").unwrap_or_default(),
        path: text(row, "path").unwrap_or_default(),
        card: text(row, "card"),
        kind: kind_name(match row["kind"].as_str() {
            Some("clove") => WorktreeKind::Clove,
            _ => WorktreeKind::Git,
        }),
        state: match row["state"].as_str() {
            Some("in_use") => State::InUse,
            _ => State::Ready,
        },
        kept_because: row["kept_because"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|why| Some(why.as_str()?.to_owned()))
            .collect(),
        bytes: row["bytes"].as_u64(),
    };
    rows.iter().map(row).collect()
}

/// The worktrees of a repo on this Mac. Slow: it asks git, Clove, GitHub and `lsof`.
pub fn live_worktrees(repo: &str) -> Result<Vec<Row>, WorktreeError> {
    let runner = SystemRunner::new();
    let home = runner.home().to_owned();
    let repo = match repo.strip_prefix("~/") {
        Some(rest) => home.join(rest),
        None => PathBuf::from(repo),
    };
    if !repo.is_absolute() || !repo.join(".git").exists() {
        return Err(WorktreeError::BadRepo(repo));
    }
    if clove::layout_of_repo(&repo) == Layout::Clove && runner.locate(Tool::Clove).is_none() {
        return Err(WorktreeError::NotInstalled(Tool::Clove));
    }
    let runner: Arc<dyn ProcessRunner> = Arc::new(runner);
    let found = Worktrees::new(runner, home).discover(&repo, &BTreeMap::new(), &[]);
    Ok(found.into_iter().map(Row::from).collect())
}

/// The panes that run in Rex on this Mac.
pub fn live_panes() -> Result<Vec<import::Pane>, RexError> {
    let runner = SystemRunner::new();
    let home = runner.home().to_owned();
    import::panes(&RexClient::new(Arc::new(runner), home, || {}))
}

/// What installing the hook in one CLI would do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    pub status: HookStatus,
    /// The file as the user knows it, such as `~/.claude/settings.json`.
    pub file: String,
    pub is_new: bool,
    pub lines: Vec<Line>,
}

/// Why there is no plan.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum PlanError {
    #[error(transparent)]
    Hook(#[from] HookError),
    /// The hook has no folder of this build's to write in.
    #[error("{0}")]
    NoFolder(String),
}

pub type Plans = Vec<(RexCli, Result<Plan, PlanError>)>;

/// The changes to the sample settings.
pub fn sample_plans() -> Plans {
    sample_plans_from("claude-settings.json")
}

/// The same, with Claude Code's settings as an older build left them: its hook isn't told where to write.
pub fn outdated_plans() -> Plans {
    sample_plans_from("claude-settings-outdated.json")
}

fn sample_plans_from(claude_settings: &str) -> Plans {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR"));
    let folder = folder.join("../../crates/clawban-integrations/fixtures/rex/configs");
    let files = ConfigFiles {
        claude_settings: folder.join(claude_settings),
        codex_hooks: folder.join("codex-hooks.json"),
        codex_config: folder.join("codex-config.toml"),
        agy_hooks: folder.join("agy-hooks.json"),
    };
    plans(&files, DataRoot::for_dev(None, Path::new(SAMPLE_HOME)))
}

/// The changes to this user's own settings, which are only read.
pub fn live_plans() -> Plans {
    let runner = SystemRunner::new();
    let root = DataRoot::for_dev(paths::home_override(), runner.home());
    plans(&ConfigFiles::in_home(runner.home()), root)
}

/// The hook would write in `root`, which can't be the shipped app's folder.
fn plans(files: &ConfigFiles, root: Result<DataRoot, RootError>) -> Plans {
    let root = match root {
        Ok(root) => root,
        Err(error) => {
            let error = PlanError::NoFolder(error.to_string());
            return CLIS.map(|cli| (cli, Err(error.clone()))).into();
        }
    };
    let installer = HookInstaller::new(files.clone(), HOOK, root.path().join("rex-state"));
    let known_as = ConfigFiles::in_home(Path::new("~"));
    let plan = |cli: RexCli| {
        let status = installer.status(cli)?;
        let edits = installer.plan_install(cli)?;
        let before = |edit| Option::as_deref(edit).unwrap_or_default();
        Ok(Plan {
            status,
            file: known_as.hooks_of(cli).to_string_lossy().into_owned(),
            is_new: edits.iter().any(|edit| edit.before.is_none()),
            lines: edits
                .iter()
                .flat_map(|edit| diff::lines(before(&edit.before), &edit.after))
                .collect(),
        })
    };
    CLIS.map(|cli| (cli, plan(cli))).into()
}

/// One thing that happens in the sample stream.
#[derive(Clone, Debug)]
struct Step {
    after: Duration,
    /// What the hook writes.
    hook: Option<Value>,
    /// What Rex prints.
    rex: Option<Value>,
}

/// Plays the sample stream through the real reader: the hook's part as files in a folder of its own, Rex's as lines.
pub struct Player {
    folder: PathBuf,
    telemetry: Telemetry,
    steps: Vec<Step>,
    next: usize,
}

impl Player {
    /// `number` tells the players of one run apart.
    pub fn new(number: u64) -> Self {
        let folder = format!("clawban-workbench-rex-{}-{number}", std::process::id());
        let folder = std::env::temp_dir().join(folder);
        let steps = STREAM.lines().filter_map(|line| {
            let step: Value = serde_json::from_str(line).ok()?;
            Some(Step {
                after: Duration::from_millis(step["after_ms"].as_u64()?),
                hook: step.get("hook").cloned(),
                rex: step.get("rex").cloned(),
            })
        });
        Self {
            telemetry: Telemetry::new(&folder, Arc::default(), Arc::new(SystemClock)),
            folder,
            steps: steps.collect(),
            next: 0,
        }
    }

    /// How long each step waits for, in order.
    pub fn waits(&self) -> Vec<Duration> {
        self.steps.iter().map(|step| step.after).collect()
    }

    /// Does the next step. Says in a line what happened.
    pub fn step(&mut self) -> Option<String> {
        let step = self.steps.get(self.next)?.clone();
        self.next += 1;
        if let Some(event) = step.rex {
            return Some(
                match self.telemetry.take_line(event.to_string().as_bytes()) {
                    Some(RexEvent::ChildExited { code, .. }) => {
                        format!("rex: the program ended ({code})")
                    }
                    Some(RexEvent::BlockClosed { .. }) => "rex: the pane closed".to_owned(),
                    None => "rex: an event Clawban has no use for".to_owned(),
                },
            );
        }
        let mut state = step.hook?;
        let said = format!("hook: {}", state["event"].as_str().unwrap_or("?"));
        let now = Timestamp::from(SystemClock.now()).unix_millis();
        state["agent_id"] = json!(AGENT);
        state["block_id"] = json!(BLOCK);
        state["provider"] = json!("claude");
        state["updated_at_epoch"] = json!(now as f64 / 1000.0);
        let file = self.telemetry.file_of(&AGENT.into(), &BLOCK.into());
        let written = private_files::write(&file, state.to_string().as_bytes());
        Some(written.map_or_else(|error| error.to_string(), |()| said))
    }

    /// What is known about the agent now.
    pub fn agent(&self) -> Agent {
        let (agent, block): (AgentId, RexBlockId) = (AGENT.into(), BLOCK.into());
        Agent {
            state: self.telemetry.state(&agent, &block),
            message: self
                .telemetry
                .snapshot(&agent, &block)
                .and_then(|hook| hook.message),
        }
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

/// How the agent in the sample stream is doing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Agent {
    pub state: Option<clawban_integrations::rex::telemetry::HookState>,
    pub message: Option<String>,
}
