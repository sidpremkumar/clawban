//! Clawban for Mac: wires the engine, the MCP server and the Rune views together. For now only the updater is real:
//! one window that says which build this is and what the updater is doing.
//!
//! May import any workspace crate. Holds no rules of its own: those belong in the domain or the engine.

mod identity;
mod platform;
mod update;
mod window;

use std::path::PathBuf;

fn main() {
    // First, while the process has one thread: answers the updater's `--stage-warm` run and tells a waiting update
    // supervisor that this build reached `main`.
    rune::handoff::Handoff::new().init();
    // Then: this process may be the supervisor itself (`--apply-update`), which swaps the bundles and never returns.
    rune_update::macos::run_if_asked_with(|| None, update::supervisor_options());

    let args: Vec<String> = std::env::args().skip(1).collect();
    let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("clawban"));
    window::app(exe, update::LabArgs::parse(&args)).run();
}
