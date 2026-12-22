//! The user's own review commands: shell text with the pull request's values filled in.

use std::time::Duration;

use crate::process::{Invocation, Output, ProcessError, ProcessRunner, Tool};
use clawban_domain::pr::ids::PrId;

const TIMEOUT: Duration = Duration::from_secs(300);
/// Most lines of output to show.
const OUTPUT_LINES: usize = 12;

/// The pull request a command is for. Branches and title are empty until its details were read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Context {
    pub pr: PrId,
    pub head: String,
    pub base: String,
    pub title: String,
}

impl Context {
    /// The value a placeholder stands for, by its name in braces or as a variable.
    fn value(&self, name: &str) -> Option<String> {
        Some(match name {
            "url" | "PR_URL" => self.pr.url(),
            "number" | "PR_NUMBER" => self.pr.number.to_string(),
            "repo" | "REPO" => self.pr.repo.to_string(),
            "owner" | "OWNER" => self.pr.repo.owner().to_owned(),
            "name" | "REPO_NAME" => self.pr.repo.name().to_owned(),
            "head" | "HEAD_BRANCH" => self.head.clone(),
            "base" | "BASE_BRANCH" => self.base.clone(),
            "title" | "PR_TITLE" => self.title.clone(),
            _ => return None,
        })
    }
}

/// `command` with its placeholders (`{url}`, `$PR_URL` or `${PR_URL}`) replaced by the pull request's values, each
/// quoted for the shell. It reads the command once, so a value that looks like a placeholder is left as it is.
///
/// A placeholder has to stand outside the command's own quotes: inside double quotes the shell would read the value.
pub fn expand(command: &str, context: &Context) -> String {
    let mut out = String::with_capacity(command.len());
    let mut rest = command;
    while let Some(at) = rest.find(['{', '$']) {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let found = placeholder(rest).and_then(|(len, name)| Some((len, context.value(name)?)));
        match found {
            Some((len, value)) => {
                out.push_str(&quoted(&value));
                rest = &rest[len..];
            }
            None => {
                out.push_str(&rest[..1]);
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// The placeholder `text` starts with: its length and its name.
fn placeholder(text: &str) -> Option<(usize, &str)> {
    let is_variable = |name: &str| name.bytes().all(|b| b.is_ascii_uppercase() || b == b'_');
    if let Some(inside) = text.strip_prefix("${") {
        let name = &inside[..inside.find('}')?];
        return is_variable(name).then_some((name.len() + 3, name));
    }
    if let Some(inside) = text.strip_prefix('{') {
        let name = &inside[..inside.find('}')?];
        return (!is_variable(name)).then_some((name.len() + 2, name));
    }
    let name = text.strip_prefix('$')?;
    let end = name
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .unwrap_or(name.len());
    Some((end + 1, &name[..end]))
}

fn quoted(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

/// How a command went.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome {
    /// "exited with status 1"; `None` when it worked.
    pub failure: Option<String>,
    /// The last lines it printed.
    pub output: String,
}

/// Runs an [`expand`]ed command in the user's login shell. The one place Clawban uses a shell: the text is the user's.
pub fn run(runner: &dyn ProcessRunner, command: &str) -> Outcome {
    let invocation = Invocation::new(Tool::Zsh, ["-lc", command]).timeout(TIMEOUT);
    outcome(runner.run(&invocation))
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
