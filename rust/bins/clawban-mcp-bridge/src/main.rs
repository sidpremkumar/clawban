//! A stdio MCP server that forwards to the running app's local HTTP server. Not built yet.
//!
//! Must not import any other workspace crate: agents start one of these each, so it stays small.

use std::ffi::OsString;
use std::process::ExitCode;

/// The data folder the app writes its port and token to, when it isn't the default one.
#[expect(
    clippy::disallowed_methods,
    reason = "the bridge can't import clawban-store, so it reads CLAWBAN_HOME itself"
)]
fn home_override() -> Option<OsString> {
    std::env::var_os("CLAWBAN_HOME")
}

fn main() -> ExitCode {
    // stdout carries protocol messages only.
    eprintln!(
        "clawban-mcp-bridge is not built yet (CLAWBAN_HOME: {:?})",
        home_override()
    );
    ExitCode::FAILURE
}
