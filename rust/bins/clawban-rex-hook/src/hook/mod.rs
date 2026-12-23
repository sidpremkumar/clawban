//! One run of the hook: a payload in, a state file out.

use std::ffi::OsString;
use std::io::{Read, Write};

use clawban_rex_protocol::payload::{MAX_PAYLOAD_BYTES, Payload};
use clawban_rex_protocol::state::{Record, file_name};
use clawban_rex_protocol::{Provider, id};

use crate::args::Args;
use crate::file;

/// Reports what `payload` says about the agent in `pane`, and answers the CLI on `answer` if it wants that.
///
/// It writes only in the folder `args` names. Without one it does nothing: no folder is a safe guess, since the usual
/// one belongs to the shipped app, whose own hook names it in `main`.
pub fn run(
    args: &Args,
    pane: Option<(OsString, OsString)>,
    payload: impl Read,
    mut answer: impl Write,
    now: impl Fn() -> f64,
) {
    // Checked first: outside a pane Clawban manages there is nothing to do, not even reading the payload.
    if let Some((agent, block)) = pane.and_then(valid) {
        report(args, &agent, &block, payload, now);
    }
    if args.provider == Some(Provider::Agy) {
        let _ = answer.write_all(b"{}\n");
    }
}

/// The agent's and the block's ids, when both are well formed: they become a file's name.
fn valid((agent, block): (OsString, OsString)) -> Option<(String, String)> {
    let agent = agent.into_string().ok().filter(|agent| id::is_agent(agent));
    let block = block.into_string().ok().filter(|block| id::is_block(block));
    agent.zip(block)
}

/// Writes the state the payload puts the agent in. Does nothing when it can't.
fn report(
    args: &Args,
    agent: &str,
    block: &str,
    payload: impl Read,
    now: impl Fn() -> f64,
) -> Option<()> {
    let provider = args.provider?;
    let folder = args.state_folder.as_deref()?;
    let payload = Payload::parse(&read(payload));
    let state = payload.state(provider)?;
    let now = now();
    let record = Record::new(agent, block, provider, &payload, state, now);
    let json = record.to_json().ok()?;
    file::replace(folder, &file_name(agent, block), &json, now.to_bits()).ok()
}

fn read(payload: impl Read) -> Vec<u8> {
    let mut bytes = Vec::new();
    // What arrived before an error is still worth a try.
    let _ = payload
        .take(MAX_PAYLOAD_BYTES as u64)
        .read_to_end(&mut bytes);
    bytes
}

#[cfg(test)]
mod tests;
