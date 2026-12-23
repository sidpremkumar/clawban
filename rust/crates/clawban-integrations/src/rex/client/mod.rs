//! The `rex` command: listing sessions, opening panes, reading and sending to them.
//!
//! Reads pass `--autostart=false`, so looking never starts Rex. A message goes in on stdin, never as an argument, and
//! only to a pane whose program is the CLI it is meant for.

mod parse;

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use clawban_domain::agent_runtime::RexCli;
use clawban_domain::ids::{RexBlockId, RexSessionId, RexWindowId};
use clawban_rex_protocol::id;
use clawban_rex_protocol::state::HookState;

use super::cli_name;
use crate::process::version::MINIMUM_REX_API;
use crate::process::{Invocation, Output, ProcessError, ProcessRunner, Tool};

/// Rex only lets another program switch its session once the user allows it.
pub const REMOTE_CONTROL_WARNING: &str =
    "Enable Remote Control in Rex.app Settings so Clawban can switch sessions.";

/// What Clawban may set in a pane. No secrets: other programs can read a pane's environment.
const PANE_VARIABLES: [&str; 6] = [
    "PATH",
    clawban_rex_protocol::AGENT_VARIABLE,
    "CLAWBAN_TOKEN_FILE",
    "CLAWBAN_BOARD_ID",
    "CLAWBAN_ROLE",
    "CLAWBAN_RUNTIME",
];

/// Why Rex didn't do what it was asked.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum RexError {
    #[error("Rex CLI was not found or its api_revision is below {MINIMUM_REX_API}.")]
    NotInstalled,
    #[error("Invalid Rex identifier \"{0}\".")]
    BadId(String),
    #[error("Refused disallowed or invalid Rex --env entry \"{0}\".")]
    BadVariable(String),
    #[error("Refused to send an empty message to Rex.")]
    EmptyMessage,
    /// The agent isn't ready for a message the user didn't type.
    #[error("Automated send blocked: {0}")]
    NotReady(String),
    #[error("Refused send: {0}")]
    WrongProgram(String),
    /// Rex's own words, or what was wrong with the request.
    #[error("{0}")]
    Failed(String),
    #[error("Unexpected JSON from Rex: {0}")]
    BadAnswer(&'static str),
}

impl RexError {
    /// Rex answered that the session is gone, rather than not answering at all.
    pub fn is_session_missing(&self) -> bool {
        let Self::Failed(detail) = self else {
            return false;
        };
        let detail = detail.to_lowercase();
        ["not found", "no such session", "unknown session"]
            .iter()
            .any(|words| detail.contains(words))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Session {
    pub id: RexSessionId,
    pub label: String,
}

/// A pane.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    pub id: RexBlockId,
    pub label: Option<String>,
    pub creator: Option<String>,
    /// `process` for one that runs a program.
    pub flavor: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Window {
    pub id: RexWindowId,
    pub label: String,
    pub focused: Option<RexBlockId>,
    pub blocks: Vec<Block>,
}

/// A session and everything in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Inspection {
    pub session: Session,
    pub active_window: Option<RexWindowId>,
    pub windows: Vec<Window>,
}

impl Inspection {
    /// The window a block is in.
    pub fn window_of(&self, block: &RexBlockId) -> Option<&Window> {
        self.windows
            .iter()
            .find(|window| window.blocks.iter().any(|b| b.id == *block))
    }
}

/// Something connected to Rex, such as Rex.app.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Client {
    pub id: String,
    pub is_app: bool,
    pub is_connected: bool,
}

/// What runs in a pane.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Program {
    /// Set once the program has ended. -1 when Rex gives no code, as after a signal.
    pub exit_code: Option<i32>,
    pub name: Option<String>,
    pub argv0: Option<String>,
    pub path: Option<String>,
    pub cwd: Option<String>,
    /// What the pane was opened with. Only when Rex names no program in the foreground.
    pub child_name: Option<String>,
    pub child_path: Option<String>,
}

impl Program {
    /// Whether the pane runs `cli`, so a message can't end up in a shell.
    pub fn is(&self, cli: RexCli) -> bool {
        if self.exit_code.is_some() {
            return false;
        }
        let names: &[&str] = match cli {
            RexCli::Claude => &["claude"],
            RexCli::Codex => &["codex"],
            RexCli::Agy => &["agy", "antigravity"],
        };
        let last = |path: &Option<String>| {
            let path = path.as_deref()?.trim_end_matches('/');
            Some(path.rsplit('/').next()?.to_lowercase())
        };
        let candidates = [
            self.name.as_deref().map(str::to_lowercase),
            last(&self.argv0),
            last(&self.path),
        ];
        let matches = |candidate: &str| {
            names.iter().any(|name| {
                candidate
                    .strip_prefix(name)
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with('-'))
            })
        };
        // Claude's own installer names the program after its version: `…/claude/versions/2.1.0`.
        let in_versions = |path: &Option<String>| {
            path.as_deref()
                .is_some_and(|path| path.to_lowercase().contains("/claude/versions/"))
        };
        candidates.iter().flatten().any(|name| matches(name))
            || (cli == RexCli::Claude
                && [&self.path, &self.argv0, &self.child_path]
                    .into_iter()
                    .any(in_versions))
    }
}

/// A new pane.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Created {
    pub session: RexSessionId,
    pub window: RexWindowId,
    pub block: RexBlockId,
}

/// A window to open with one pane in it.
#[derive(Clone, Debug)]
pub struct NewWindow<'a> {
    pub label: &'a str,
    pub folder: &'a str,
    /// The program's absolute path, then its arguments.
    pub command: &'a [String],
    pub env: &'a [(&'static str, String)],
}

/// The `rex` command.
#[derive(Clone)]
pub struct RexClient {
    runner: Arc<dyn ProcessRunner>,
    home: PathBuf,
    show_app: Arc<dyn Fn() + Send + Sync>,
}

impl RexClient {
    /// `show_app` brings Rex.app to the front.
    pub fn new(
        runner: Arc<dyn ProcessRunner>,
        home: impl Into<PathBuf>,
        show_app: impl Fn() + Send + Sync + 'static,
    ) -> Self {
        Self {
            runner,
            home: home.into(),
            show_app: Arc::new(show_app),
        }
    }

    pub fn sessions(&self) -> Result<Vec<Session>, RexError> {
        parse::sessions(&self.look(&["ls", "--json"])?)
    }

    /// What is in a session. A pane that isn't in it is gone: an answer that can't be read in full is an error.
    pub fn inspect(&self, session: &RexSessionId) -> Result<Inspection, RexError> {
        parse::inspection(&self.look_inside(session)?, true)
    }

    /// What can be read of a session, without the windows and panes that can't.
    pub fn inspect_readable(&self, session: &RexSessionId) -> Result<Inspection, RexError> {
        parse::inspection(&self.look_inside(session)?, false)
    }

    fn look_inside(&self, session: &RexSessionId) -> Result<Vec<u8>, RexError> {
        let session = checked(session.as_str(), id::is_session)?;
        self.look(&["session", "inspect", session, "--json"])
    }

    pub fn clients(&self) -> Result<Vec<Client>, RexError> {
        parse::clients(&self.look(&["client", "ls", "--json"])?)
    }

    /// What runs in a pane.
    pub fn program(&self, session: &RexSessionId, block: &RexBlockId) -> Result<Program, RexError> {
        let (session, block) = pane(session, block)?;
        let args = ["block", "call", "process", "-s", session, "-b", block];
        parse::program(&self.look(&args)?)
    }

    /// The text on a pane's screen and in its scrollback.
    pub fn capture(&self, session: &RexSessionId, block: &RexBlockId) -> Result<String, RexError> {
        let (session, block) = pane(session, block)?;
        let args = ["capture", "--trim", "--unwrap", "-s", session, "-b", block];
        Ok(String::from_utf8_lossy(&self.look(&args)?).into_owned())
    }

    /// Opens a session with one window.
    pub fn new_session(&self, label: &str, window: &NewWindow<'_>) -> Result<Created, RexError> {
        check_label("session", label)?;
        check_window(window)?;
        let mut args = strings(&["--autostart=true", "new", label, "--window", window.label]);
        args.extend(strings(&["--cwd", window.folder, "--shell=none"]));
        self.open(args, window, None)
    }

    /// Opens a window in a session, without switching to it.
    pub fn new_window(
        &self,
        session: &RexSessionId,
        window: &NewWindow<'_>,
    ) -> Result<Created, RexError> {
        let id = checked(session.as_str(), id::is_session)?;
        check_window(window)?;
        let mut args = strings(&["--autostart=true", "window", "new", window.label, "-s", id]);
        args.extend(strings(&[
            "-c",
            window.folder,
            "--shell=none",
            "--focus=false",
        ]));
        self.open(args, window, Some(session))
    }

    fn open(
        &self,
        mut args: Vec<String>,
        window: &NewWindow<'_>,
        session: Option<&RexSessionId>,
    ) -> Result<Created, RexError> {
        args.extend(self.env_flags(window.env)?);
        args.extend(strings(&["--json", "--"]));
        args.extend_from_slice(window.command);
        parse::created(&self.run(args, None)?.stdout, session)
    }

    /// Submits a message to the CLI in a pane. One that is `automated` only goes out when the hook's `state` says the
    /// agent isn't waiting on the user.
    pub fn send(
        &self,
        session: &RexSessionId,
        block: &RexBlockId,
        cli: RexCli,
        message: &str,
        automated: bool,
        state: Option<HookState>,
    ) -> Result<(), RexError> {
        let (session_id, block_id) = pane(session, block)?;
        let clean = printable(message);
        let clean = clean.trim();
        if clean.is_empty() {
            return Err(RexError::EmptyMessage);
        }
        if automated && let Some(reason) = not_ready(state, cli, block) {
            return Err(RexError::NotReady(reason));
        }

        let program = self.program(session, block)?;
        if !program.is(cli) {
            return Err(RexError::WrongProgram(match program.exit_code {
                Some(code) => format!("pane process already exited (status {code})."),
                None => format!(
                    "foreground process \"{}\" does not match expected CLI \"{}\".",
                    program.name.as_deref().unwrap_or("unknown"),
                    cli_name(cli)
                ),
            }));
        }
        let args = ["--autostart=false", "send", "--submit", "-s", session_id];
        let args = [&args[..], &["-b", block_id]].concat();
        self.run(strings(&args), Some(format!("{clean}\n").into_bytes()))?;
        Ok(())
    }

    /// Closes a pane and ends what runs in it.
    pub fn close(&self, session: &RexSessionId, block: &RexBlockId) -> Result<(), RexError> {
        let (session, block) = pane(session, block)?;
        self.look(&["block", "close", "-s", session, block])?;
        Ok(())
    }

    /// Shows a pane in Rex.app. Returns what the user should know when that didn't quite work.
    pub fn focus(&self, session: &RexSessionId, block: &RexBlockId) -> Option<String> {
        let Ok((session, block)) = pane(session, block) else {
            return Some("Invalid Rex session or block identifier.".to_owned());
        };
        let app = self.clients().ok().and_then(|clients| {
            let mut clients = clients.into_iter();
            clients.find(|client| client.is_app && client.is_connected)
        });
        let mut warning = None;
        if let Some(app) = app {
            let select = format!("session_id={session}");
            let args = ["-C", &app.id, "do", "session.select", &select];
            if self.look(&args).is_err() {
                warning = Some(REMOTE_CONTROL_WARNING.to_owned());
            }
        }
        // `block focus` takes the block by position; it exits with 2 when given `-b`.
        if let Err(error) = self.look(&["block", "focus", "-s", session, block]) {
            warning.get_or_insert_with(|| format!("Couldn't focus Rex pane {block}: {error}"));
        }
        (self.show_app)();
        warning
    }

    /// Runs a command that doesn't start Rex.
    fn look(&self, args: &[&str]) -> Result<Vec<u8>, RexError> {
        let args = [&["--autostart=false"], args].concat();
        Ok(self.run(strings(&args), None)?.stdout)
    }

    fn run(&self, args: Vec<String>, stdin: Option<Vec<u8>>) -> Result<Output, RexError> {
        let first = args.iter().take(3).cloned().collect::<Vec<_>>().join(" ");
        let mut invocation = Invocation::new(Tool::Rex, args.into_iter().map(OsString::from));
        invocation.stdin = stdin;
        let output = self.runner.run(&invocation).map_err(|error| match error {
            ProcessError::NotInstalled(_) => RexError::NotInstalled,
            ProcessError::TimedOut { after, .. } => {
                RexError::Failed(format!("rex {first} timed out after {}s.", after.as_secs()))
            }
            other => RexError::Failed(other.to_string()),
        })?;
        if output.is_success() {
            return Ok(output);
        }
        let (error, said) = (output.stderr_text(), output.stdout_text());
        let said = [error.trim(), said.trim()]
            .into_iter()
            .find(|said| !said.is_empty())
            .map_or_else(
                || format!("rex exited {}.", output.status.unwrap_or(-1)),
                str::to_owned,
            );
        Err(RexError::Failed(said))
    }

    /// `--env` for each variable, and for the `PATH` a pane without a shell would otherwise not have.
    fn env_flags(&self, env: &[(&'static str, String)]) -> Result<Vec<String>, RexError> {
        let mut env: Vec<_> = env.iter().filter(|(name, _)| *name != "PATH").collect();
        let path = ("PATH", pane_path(&self.home));
        env.push(&path);
        env.sort();
        let mut flags = Vec::new();
        for (name, value) in env {
            let is_safe = !value.is_empty() && !value.contains(['\0', '\n', '\r']);
            if !is_safe || !PANE_VARIABLES.contains(name) {
                return Err(RexError::BadVariable((*name).to_owned()));
            }
            flags.extend(["--env".to_owned(), format!("{name}={value}")]);
        }
        Ok(flags)
    }
}

/// Where a pane finds programs. Written out in full, since nothing there would expand a `~`.
fn pane_path(home: &Path) -> String {
    let home = home.to_string_lossy();
    let home = home.trim_end_matches('/');
    format!(
        "/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin:\
         {home}/.local/bin:{home}/.cargo/bin:{home}/.bun/bin"
    )
}

/// Why an agent can't take an automated message now.
fn not_ready(state: Option<HookState>, cli: RexCli, block: &RexBlockId) -> Option<String> {
    Some(match state {
        None => format!(
            "Tier 1 hook state is missing for {} pane {block}.",
            cli_name(cli)
        ),
        Some(HookState::Waiting) => "agent is waiting for user input in Rex.".to_owned(),
        Some(HookState::Failed) => "agent is in failed state.".to_owned(),
        Some(HookState::Running) if cli == RexCli::Agy => {
            "agy requires completed Tier 1 hook state before automated sends.".to_owned()
        }
        Some(HookState::Running | HookState::Completed) => return None,
    })
}

/// `text` without anything a terminal acts on or that hides text: control characters except newlines and tabs, line
/// separators, and marks that change the direction of writing.
pub fn printable(text: &str) -> String {
    text.chars()
        .filter(|c| match c {
            '\t' | '\n' => true,
            '\u{2028}' | '\u{2029}' | '\u{61C}' | '\u{200E}' | '\u{200F}' => false,
            '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' => false,
            c => !c.is_control(),
        })
        .collect()
}

/// Whether `label` can be passed before options: not empty, not an option itself, and nothing a terminal acts on.
pub fn is_safe_label(label: &str) -> bool {
    !label.is_empty() && !label.starts_with('-') && !label.chars().any(char::is_control)
}

fn check_label(of: &str, label: &str) -> Result<(), RexError> {
    match is_safe_label(label) {
        true => Ok(()),
        false => Err(RexError::Failed(format!(
            "Invalid Rex {of} label \"{label}\"."
        ))),
    }
}

fn check_window(window: &NewWindow<'_>) -> Result<(), RexError> {
    let is_absolute = |path: &str| path.starts_with('/') && !path.contains('\0');
    check_label("window", window.label)?;
    if !is_absolute(window.folder) {
        return Err(RexError::Failed(
            "Rex working directory must be an absolute path without NUL bytes.".to_owned(),
        ));
    }
    if !window.command.first().is_some_and(|path| is_absolute(path)) {
        return Err(RexError::Failed(
            "Command executable must be an absolute path.".to_owned(),
        ));
    }
    Ok(())
}

fn checked(id: &str, is_valid: fn(&str) -> bool) -> Result<&str, RexError> {
    match is_valid(id) {
        true => Ok(id),
        false => Err(RexError::BadId(id.to_owned())),
    }
}

fn pane<'a>(
    session: &'a RexSessionId,
    block: &'a RexBlockId,
) -> Result<(&'a str, &'a str), RexError> {
    Ok((
        checked(session.as_str(), id::is_session)?,
        checked(block.as_str(), id::is_block)?,
    ))
}

fn strings(args: &[&str]) -> Vec<String> {
    args.iter().map(|arg| (*arg).to_owned()).collect()
}

#[cfg(test)]
mod tests;
