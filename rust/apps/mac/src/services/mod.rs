//! The one place where anything that runs by itself is started: the engine's services and the MCP server. The app starts
//! them once its boards are open and stops them when it quits.

mod mcp;

use clawban_engine::engine::Engine;
use clawban_engine::services::{Config, Services, StartServicesError};
use clawban_mcp::ServerStatus;

use crate::profile::Profile;

/// The services as they run. Dropping it stops them too.
#[must_use = "dropping it stops the services"]
#[derive(Debug)]
pub struct Running {
    // Stopped first, so no tool call reaches an engine whose services are gone.
    mcp: mcp::Server,
    engine: Services,
}

impl Running {
    /// Whether the engine talks to the outside world.
    #[allow(dead_code, reason = "S21's diagnostics say it")]
    pub const fn is_live(&self) -> bool {
        self.engine.config().live
    }

    /// The MCP server's port and how often a tool was called, or why it doesn't run.
    #[allow(dead_code, reason = "S21's Settings show it as \"Local server\"")]
    pub fn mcp_server(&self) -> Result<ServerStatus, String> {
        self.mcp.status()
    }

    /// Where agents hear what the window shows, and what opens a link in it.
    pub fn window(&self) -> &mcp::AppWindow {
        self.mcp.window()
    }

    /// Stops them and waits until they have, with everything saved.
    pub fn stop(self) {
        self.mcp.stop();
        self.engine.stop();
    }
}

pub fn start(
    engine: &Engine,
    config: Config,
    profile: Profile,
) -> Result<Running, StartServicesError> {
    Ok(Running {
        engine: clawban_engine::services::start(engine, config)?,
        mcp: mcp::start(engine, profile),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::demo_engine;

    #[test]
    fn they_start_as_told_and_stop() {
        let demo = demo_engine();
        for live in [false, true] {
            let running = start(&demo.engine, Config { live }, Profile::Dev).unwrap();
            assert_eq!(running.is_live(), live);
            assert_eq!(running.mcp_server().map(|server| server.calls), Ok(0));
            running.stop();
        }
    }
}
