//! Runs the user's own review commands, which [`clawban_domain::pr::action`] writes.

use std::time::Duration;

use crate::process::{Invocation, Output, ProcessError, ProcessRunner, Tool};
use clawban_domain::pr::action::ShellCommand;

const TIMEOUT: Duration = Duration::from_secs(300);
/// Most lines of output to show.
const OUTPUT_LINES: usize = 12;

/// How a command went.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome {
    /// "exited with status 1"; `None` when it worked.
    pub failure: Option<String>,
    /// The last lines it printed.
    pub output: String,
}

/// Runs `command` in the user's login shell. The one place Clawban uses a shell: the text is the user's, and the pull
/// request's values are in the environment.
pub fn run(runner: &dyn ProcessRunner, command: &ShellCommand) -> Outcome {
    outcome(runner.run(&invocation(command)))
}

pub(super) fn invocation(command: &ShellCommand) -> Invocation {
    let shell = Invocation::new(Tool::Zsh, ["-lc", command.text()]).timeout(TIMEOUT);
    command
        .variables()
        .iter()
        .fold(shell, |shell, (name, value)| shell.env(name, value))
}

pub(super) fn outcome(result: Result<Output, ProcessError>) -> Outcome {
    let (failure, output) = match result {
        Ok(output) if output.is_success() => (None, output),
        Ok(output) => {
            let why = match output.status {
                Some(status) => format!("exited with status {status}"),
                None => "was stopped".to_owned(),
            };
            (Some(why), output)
        }
        Err(ProcessError::TimedOut { after, partial, .. }) => (
            Some(format!("timed out after {} min", after.as_secs() / 60)),
            *partial,
        ),
        Err(error) => (Some(error.to_string()), Output::default()),
    };
    let text = format!("{}\n{}", output.stdout_text(), output.stderr_text());
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    let tail = &lines[lines.len().saturating_sub(OUTPUT_LINES)..];
    Outcome {
        failure,
        output: tail.join("\n").trim().to_owned(),
    }
}
