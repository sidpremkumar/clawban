//! The hook agents in a Rex pane run to report their state to the app. Not built yet.
//!
//! May import `clawban-rex-protocol` only. It runs on every agent event, so it must start and exit in a few
//! milliseconds, and must never fail the agent that called it.

use std::ffi::OsString;

/// The agent and the Rex block this hook runs in, or `None` outside a pane Clawban manages.
#[expect(
    clippy::disallowed_methods,
    reason = "Rex passes the pane's identity in CLAWBAN_AGENT_ID and REX_BLOCK"
)]
fn pane() -> Option<(OsString, OsString)> {
    Some((
        std::env::var_os("CLAWBAN_AGENT_ID")?,
        std::env::var_os("REX_BLOCK")?,
    ))
}

fn main() {
    // Reporting the pane's state comes with the Rex port; until then the hook does nothing, successfully.
    let _pane = pane();
}
