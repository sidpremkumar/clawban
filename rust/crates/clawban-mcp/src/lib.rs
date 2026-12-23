//! Clawban's MCP tools and the local HTTP server that serves them to agents.
//!
//! [`serve`] starts the server on an [`Engine`]. A request passes, in this order: the framing and the loopback checks
//! ([`server`]), the token ([`auth`]), who is calling and what they may do ([`authz`]), the tool's typed arguments
//! ([`registry`]) and then the tool itself. What a tool says that came from outside is fenced on its way out
//! ([`fencing`]).
//!
//! May import domain and the engine. Must not import the store or the integrations directly (the engine owns
//! them), `clawban-kit` or Rune.

pub mod auth;
pub mod authz;
pub mod fencing;
pub mod profile;
pub mod registry;
pub mod server;
pub mod setup;
#[cfg(test)]
mod testing;
mod tools;
pub mod wiring;

use clawban_engine::engine::Engine;

pub use profile::McpProfile;
pub use server::{ServeError, Server, ServerStatus};
pub use setup::Setup;
pub use wiring::Wiring;

/// Starts serving the tools on the engine's boards. Dropping the server stops it.
pub fn serve(engine: &Engine, profile: McpProfile, wiring: Wiring) -> Result<Server, ServeError> {
    let clock = engine.ports().clock.clone();
    let router = registry::Router::new(engine.clone(), wiring, profile.kind());
    Server::start(router, profile, server::Limits::default(), clock)
}
