//! The MCP server agents talk to Clawban through. This stub starts nothing: S16 fills this file, and only this one, with
//! the server from `clawban-mcp`.

use clawban_engine::engine::Engine;
use clawban_engine::services::Config;

/// The server as it runs.
#[derive(Debug)]
pub struct Server;

impl Server {
    #[expect(clippy::unused_self, reason = "S16's server is stopped by value")]
    pub const fn stop(self) {}
}

pub const fn start(_engine: &Engine, _config: Config) -> Server {
    Server
}
