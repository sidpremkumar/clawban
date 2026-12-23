//! Asking the user's Claude where a setting is.

use crate::shell::after_panic::AfterPanic;
use std::time::Duration;

use clawban_domain::search::settings::{SettingsAnswer, ask_prompt};
use clawban_engine::services::PANICKED;
use clawban_integrations::process::{Invocation, ProcessError, ProcessRunner, Tool};

const PATIENCE: Duration = Duration::from_secs(60);
/// Most letters of Claude's own complaint that are shown.
const LONGEST_COMPLAINT: usize = 160;

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum AskError {
    #[error("The claude CLI isn't installed, so here is a plain search instead.")]
    NoClaude,
    #[error("Claude's answer wasn't readable. Here is a plain search instead.")]
    Unreadable,
    #[error("Couldn't ask Claude ({0}).")]
    Failed(String),
}

impl AfterPanic for AskError {
    fn after_panic() -> Self {
        Self::Failed(PANICKED.to_owned())
    }
}

/// Runs the user's `claude`. Takes seconds.
pub fn ask(runner: &dyn ProcessRunner, question: &str) -> Result<SettingsAnswer, AskError> {
    let args = ["-p", &ask_prompt(question), "--model", "haiku"].map(str::to_owned);
    let run = Invocation::new(Tool::Claude, args).timeout(PATIENCE);
    let output = runner.run(&run).map_err(|why| match why {
        ProcessError::NotInstalled(_) => AskError::NoClaude,
        why => AskError::Failed(why.to_string()),
    })?;
    if !output.is_success() {
        let said = output.stderr_text();
        let said: String = said.trim().chars().take(LONGEST_COMPLAINT).collect();
        let status = || {
            output
                .status
                .map_or("a signal".to_owned(), |s| s.to_string())
        };
        return Err(AskError::Failed(if said.is_empty() {
            format!("claude exited with {}", status())
        } else {
            said
        }));
    }
    SettingsAnswer::parse(&output.stdout_text()).ok_or(AskError::Unreadable)
}
