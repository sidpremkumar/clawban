//! Child processes. This is the only module that starts one: everything else describes an [`Invocation`] and hands it to
//! a [`ProcessRunner`].
//!
//! [`SystemRunner`] runs a [`Tool`] only from the folders it is trusted in, never through a shell or by searching `PATH`,
//! with an allow-listed environment, a timeout and a cap on output. Tests use [`FakeRunner`], which starts nothing.
//!
//! A [`ProcessStreamer`] hands over a process's lines as it prints them, for one that runs until it's told to stop.
//!
//! Every call blocks until the process ends, so make it off the UI thread.

mod fake;
mod spawn;
mod stream;
mod system;
mod tool;
pub mod version;

use std::ffi::OsString;
use std::path::PathBuf;
use std::time::Duration;

pub use fake::FakeRunner;
pub use stream::{ProcessStreamer, StreamEnd};
pub use system::SystemRunner;
pub use tool::Tool;

/// How long a process gets when its caller doesn't say.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(5);

/// For a test with a real program in it: longer than any machine takes, since how fast it goes isn't what is tested.
#[cfg(test)]
pub(crate) const PATIENT: Duration = Duration::from_secs(60 * 60);
/// Most bytes kept of each of stdout and stderr when the caller doesn't say.
pub const DEFAULT_OUTPUT_LIMIT: usize = 64 * 1024 * 1024;

/// Starts processes and waits for them.
pub trait ProcessRunner: Send + Sync {
    /// Runs to the end. A non-zero exit is an [`Output`], not an error.
    fn run(&self, invocation: &Invocation) -> Result<Output, ProcessError>;
}

/// One run of a tool.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Invocation {
    pub tool: Tool,
    /// Passed as they are; no shell reads them.
    pub args: Vec<OsString>,
    /// `None` inherits this process's folder.
    pub folder: Option<PathBuf>,
    /// Added to the allow-listed variables, or replacing them.
    pub env: Vec<(&'static str, OsString)>,
    /// Written to its stdin, which is empty otherwise.
    pub stdin: Option<Vec<u8>>,
    pub timeout: Duration,
    pub output_limit: usize,
}

impl Invocation {
    /// `tool` with these arguments and the default limits.
    pub fn new(tool: Tool, args: impl IntoIterator<Item = impl Into<OsString>>) -> Self {
        Self {
            tool,
            args: args.into_iter().map(Into::into).collect(),
            folder: None,
            env: Vec::new(),
            stdin: None,
            timeout: DEFAULT_TIMEOUT,
            output_limit: DEFAULT_OUTPUT_LIMIT,
        }
    }

    /// Runs it in `folder`.
    pub fn in_folder(mut self, folder: impl Into<PathBuf>) -> Self {
        self.folder = Some(folder.into());
        self
    }

    /// Sets one environment variable.
    pub fn env(mut self, name: &'static str, value: impl Into<OsString>) -> Self {
        self.env.push((name, value.into()));
        self
    }

    /// Writes `bytes` to its stdin, then closes it.
    pub fn stdin(mut self, bytes: impl Into<Vec<u8>>) -> Self {
        self.stdin = Some(bytes.into());
        self
    }

    /// Ends it and what it started after `timeout`: SIGTERM first, then SIGKILL two seconds later.
    pub const fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Ends it once either stream holds more than `bytes`.
    pub const fn output_limit(mut self, bytes: usize) -> Self {
        self.output_limit = bytes;
        self
    }

    /// The arguments as text, for matching and messages.
    pub fn args_text(&self) -> Vec<String> {
        self.args
            .iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect()
    }
}

/// What a finished process left.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Output {
    /// Its exit status. `None` when a signal ended it.
    pub status: Option<i32>,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

impl Output {
    /// A successful run that printed `stdout`.
    pub fn ok(stdout: impl Into<Vec<u8>>) -> Self {
        Self {
            status: Some(0),
            stdout: stdout.into(),
            stderr: Vec::new(),
        }
    }

    /// A run that exited with `status` and printed `stderr`.
    pub fn failed(status: i32, stderr: impl Into<Vec<u8>>) -> Self {
        Self {
            status: Some(status),
            stdout: Vec::new(),
            stderr: stderr.into(),
        }
    }

    /// It exited with 0.
    pub fn is_success(&self) -> bool {
        self.status == Some(0)
    }

    /// Its stdout, with invalid UTF-8 replaced.
    pub fn stdout_text(&self) -> String {
        String::from_utf8_lossy(&self.stdout).into_owned()
    }

    /// Its stderr, with invalid UTF-8 replaced.
    pub fn stderr_text(&self) -> String {
        String::from_utf8_lossy(&self.stderr).into_owned()
    }
}

/// Why a process has no usable output.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ProcessError {
    /// It isn't in any folder it is trusted in, or the file there could be changed by someone else.
    #[error("{0} isn't installed where Clawban looks for it")]
    NotInstalled(Tool),
    #[error("couldn't start {tool}: {reason}")]
    Start { tool: Tool, reason: String },
    /// It was ended at its timeout. Holds what it had printed until then.
    #[error("{tool} timed out after {} seconds", after.as_secs_f32())]
    TimedOut {
        tool: Tool,
        after: Duration,
        partial: Box<Output>,
    },
    #[error("{tool} printed more than {limit} bytes")]
    OutputTooLarge { tool: Tool, limit: usize },
}

#[cfg(test)]
mod tests;
