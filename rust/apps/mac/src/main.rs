//! Clawban for Mac: wires the engine, the MCP server and the Rune views together.
//!
//! May import any workspace crate. Holds no rules of its own: those belong in the domain or the engine.

mod app;
mod args;
mod identity;
mod platform;
mod ports;
mod screens;
mod services;
mod shell;
mod startup;
#[cfg(test)]
mod testing;
mod update;

use std::path::PathBuf;
use std::process::ExitCode;

use args::Args;

fn main() -> ExitCode {
    // First, while the process has one thread: answers the updater's `--stage-warm` run and tells a waiting update
    // supervisor that this build reached `main`.
    rune::handoff::Handoff::new().init();
    // Then: this process may be the supervisor itself (`--apply-update`), which swaps the bundles and never returns.
    rune_update::macos::run_if_asked_with(|| None, update::supervisor_options());

    let args: Vec<String> = std::env::args().skip(1).collect();
    let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("clawban"));
    app::run(
        exe,
        Args::parse(&args),
        update::LabArgs::parse(&args),
        home_override(),
    )
}

/// `CLAWBAN_HOME`: another data folder than the dev builds' own.
#[expect(
    clippy::disallowed_methods,
    reason = "main reads what the app was started with"
)]
fn home_override() -> Option<PathBuf> {
    std::env::var_os("CLAWBAN_HOME").map(PathBuf::from)
}
