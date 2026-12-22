//! Rex, the terminal app whose panes Clawban can run agents in, driven through its `rex` command.
//!
//! [`runtime`] puts the parts together behind `AgentRuntime`. Every call blocks, so make it off the UI thread.

pub mod audit;
pub mod client;
pub mod hooks;
pub mod import;
pub mod models;
pub mod private_files;
pub mod redact;
pub mod runtime;
pub mod telemetry;
#[cfg(test)]
pub(crate) mod testing;
pub mod transcript;

use clawban_domain::agent_runtime::RexCli;

pub use client::{RexClient, RexError};
pub use runtime::RexRuntime;

/// The name a CLI has in commands, files and settings.
pub const fn cli_name(cli: RexCli) -> &'static str {
    match cli {
        RexCli::Claude => "claude",
        RexCli::Codex => "codex",
        RexCli::Agy => "agy",
    }
}

/// This many random bytes, as hex digits.
pub(crate) fn random_hex(bytes: usize) -> String {
    let mut random = vec![0; bytes];
    #[expect(
        clippy::expect_used,
        reason = "ids and tokens must not be guessable, so there's nothing to do without randomness"
    )]
    getrandom::fill(&mut random).expect("the system has randomness");
    random.iter().map(|byte| format!("{byte:02x}")).collect()
}
