//! The hook agents in a Rex pane run on their events, to report their state to the app:
//! `clawban-rex-hook --provider <claude|codex|agy> [--state-dir <folder>] < payload.json`.
//!
//! May import `clawban-rex-protocol` only. It runs on every agent event, so it must start and exit in a few
//! milliseconds. It must never fail the agent that called it, so it always succeeds and says nothing about a problem;
//! only Antigravity gets an answer, the empty one it expects.

mod args;
mod file;

use std::ffi::OsString;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use args::Args;
use clawban_rex_protocol::payload::{MAX_PAYLOAD_BYTES, Payload};
use clawban_rex_protocol::state::{Record, file_name};
use clawban_rex_protocol::{AGENT_VARIABLE, BLOCK_VARIABLE, Provider, id};

/// Where state files go, under the home folder, when the caller names no folder.
const STATE_FOLDER: &str = "Library/Application Support/Clawban/rex-state";

fn main() {
    let args = Args::parse(std::env::args_os().skip(1));
    // Checked first: outside a pane Clawban manages there is nothing to do, not even reading stdin.
    if let Some((agent, block)) = pane() {
        report(&args, &agent, &block);
    }
    if args.provider == Some(Provider::Agy) {
        let _ = std::io::stdout().write_all(b"{}\n");
    }
}

/// The agent and the Rex block this hook runs in, or `None` outside a pane Clawban manages.
#[expect(
    clippy::disallowed_methods,
    reason = "Rex passes the pane's identity in CLAWBAN_AGENT_ID and REX_BLOCK"
)]
fn pane() -> Option<(String, String)> {
    let valid = |value: OsString, is_valid: fn(&str) -> bool| {
        value.into_string().ok().filter(|id| is_valid(id))
    };
    Some((
        valid(std::env::var_os(AGENT_VARIABLE)?, id::is_agent)?,
        valid(std::env::var_os(BLOCK_VARIABLE)?, id::is_block)?,
    ))
}

/// Writes the state the payload on stdin puts the agent in. Does nothing when it can't.
fn report(args: &Args, agent: &str, block: &str) -> Option<()> {
    let provider = args.provider?;
    let payload = Payload::parse(&read_payload());
    let state = payload.state(provider)?;
    let folder = match &args.state_folder {
        Some(folder) => folder.clone(),
        None => home()?.join(STATE_FOLDER),
    };
    let now = seconds_since_1970();
    let record = Record::new(agent, block, provider, &payload, state, now);
    let json = record.to_json().ok()?;
    file::replace(&folder, &file_name(agent, block), &json, now.to_bits()).ok()
}

fn read_payload() -> Vec<u8> {
    let mut payload = Vec::new();
    // What arrived before an error is still worth a try.
    let _ = std::io::stdin()
        .take(MAX_PAYLOAD_BYTES as u64)
        .read_to_end(&mut payload);
    payload
}

fn home() -> Option<PathBuf> {
    std::env::home_dir().filter(|home| home.is_absolute())
}

#[expect(clippy::disallowed_methods, reason = "the hook has no Clock to take")]
fn seconds_since_1970() -> f64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0.0, |since| since.as_secs_f64())
}
