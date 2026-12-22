//! The runner that starts real processes, and the environment they get.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

use super::{
    Invocation, Output, ProcessError, ProcessRunner, ProcessStreamer, StreamEnd, Tool, spawn,
    stream,
};
use crate::poller::CancelToken;

/// The variables a child process may inherit. Everything else, tokens included, stays out.
const INHERITED: &[&str] = &[
    "HOME",
    "LANG",
    "LC_ALL",
    "LOGNAME",
    "PATH",
    "SHELL",
    "SSH_AUTH_SOCK",
    "TMPDIR",
    "USER",
];

/// Tried before the inherited `PATH`, which is minimal in an app opened from the Finder. A tool finds its own helpers
/// this way (`gh` runs `git`); Clawban's own lookup never reads `PATH`.
const PATH_FIRST: &str = "/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin";

/// How long a process has between SIGTERM and SIGKILL.
const KILL_GRACE: Duration = Duration::from_secs(2);

/// Runs tools on this Mac.
#[derive(Clone, Debug)]
pub struct SystemRunner {
    /// The variables children start with.
    pub(super) env: Vec<(&'static str, OsString)>,
    pub(super) home: PathBuf,
    pub(super) user: u32,
    pub(super) kill_grace: Duration,
}

impl SystemRunner {
    /// Reads the home folder and the allowed variables from this process's environment.
    pub fn new() -> Self {
        let env = with_tool_folders(inherited_env());
        let home = env.iter().find(|(name, _)| *name == "HOME");
        Self {
            home: home
                .map(|(_, value)| PathBuf::from(value))
                .unwrap_or_default(),
            user: rustix::process::getuid().as_raw(),
            kill_grace: KILL_GRACE,
            env,
        }
    }

    /// Where `tool` is, when a copy passes the checks. For a program someone else is to start, such as the CLI in a Rex
    /// pane; everything here goes by [`Tool`].
    pub fn locate(&self, tool: Tool) -> Option<PathBuf> {
        tool.locate(&self.home, self.user)
    }

    /// The home folder tools and their files are looked up in.
    pub fn home(&self) -> &Path {
        &self.home
    }
}

impl Default for SystemRunner {
    fn default() -> Self {
        Self::new()
    }
}

impl ProcessRunner for SystemRunner {
    fn run(&self, invocation: &Invocation) -> Result<Output, ProcessError> {
        let program = self
            .locate(invocation.tool)
            .ok_or(ProcessError::NotInstalled(invocation.tool))?;
        spawn::run(&program, invocation, &self.env, self.kill_grace)
    }
}

impl ProcessStreamer for SystemRunner {
    fn stream(
        &self,
        invocation: &Invocation,
        longest_line: usize,
        cancel: &CancelToken,
        on_line: &mut dyn FnMut(&[u8]),
    ) -> Result<StreamEnd, ProcessError> {
        let program = self
            .locate(invocation.tool)
            .ok_or(ProcessError::NotInstalled(invocation.tool))?;
        let command = spawn::command(&program, invocation, &self.env);
        let lines = stream::Lines::new(longest_line, on_line);
        stream::run(command, invocation.tool, lines, cancel, self.kill_grace)
    }
}

/// This process's values for the variables a child may inherit.
#[expect(
    clippy::disallowed_methods,
    reason = "builds the child environment allow-list"
)]
fn inherited_env() -> Vec<(&'static str, OsString)> {
    INHERITED
        .iter()
        .filter_map(|name| Some((*name, std::env::var_os(name)?)))
        .collect()
}

pub(super) fn with_tool_folders(
    mut env: Vec<(&'static str, OsString)>,
) -> Vec<(&'static str, OsString)> {
    let mut path = OsString::from(PATH_FIRST);
    if let Some(at) = env.iter().position(|(name, _)| *name == "PATH") {
        path.push(":");
        path.push(env.swap_remove(at).1);
    }
    env.push(("PATH", path));
    env
}
