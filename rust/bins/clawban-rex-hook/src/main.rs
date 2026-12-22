//! The hook agents in a Rex pane run on their events, to report their state to the app:
//! `clawban-rex-hook --provider <claude|codex|agy> --state-dir <folder> < payload.json`.
//! Only the shipped app's copy has a folder of its own to fall back on: any other writes nothing without an absolute
//! `--state-dir`.
//!
//! May import `clawban-rex-protocol` only. It runs on every agent event, so it must start and exit in a few
//! milliseconds. It must never fail the agent that called it, so it always succeeds and says nothing about a problem;
//! only Antigravity gets an answer, the empty one it expects.

mod args;
mod file;
mod hook;
mod shipped;

use std::ffi::OsString;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use args::Args;
use clawban_rex_protocol::{AGENT_VARIABLE, BLOCK_VARIABLE};

fn main() {
    let home = std::env::home_dir().filter(|home| home.is_absolute());
    let own = own_arguments(home.as_deref()).into_iter().flatten();
    let args = Args::parse(own.chain(std::env::args_os().skip(1)), home.as_deref());
    hook::run(
        &args,
        pane(),
        std::io::stdin(),
        std::io::stdout(),
        seconds_since_1970,
    );
}

fn own_arguments(home: Option<&Path>) -> Option<[OsString; 2]> {
    let exe = std::env::current_exe().ok()?.canonicalize().ok()?;
    shipped::arguments(&exe, home?)
}

/// What says which agent and Rex block this hook runs in, or `None` outside a pane Clawban manages.
#[expect(
    clippy::disallowed_methods,
    reason = "Rex passes the pane's identity in CLAWBAN_AGENT_ID and REX_BLOCK"
)]
fn pane() -> Option<(OsString, OsString)> {
    Some((
        std::env::var_os(AGENT_VARIABLE)?,
        std::env::var_os(BLOCK_VARIABLE)?,
    ))
}

#[expect(clippy::disallowed_methods, reason = "the hook has no Clock to take")]
fn seconds_since_1970() -> f64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0.0, |since| since.as_secs_f64())
}
