//! Runs the rules in `clawban-domain` against the store and the integrations: applies effects, polls and keeps
//! the workspace current. It has no user interface.
//!
//! [`Engine`](engine::Engine) owns the store. Changes go in as a [`Command`](command::Command), come out as
//! [`Event`](events::Event)s, and are read back through a [`View`](query::View). What the engine needs from outside
//! comes in as [`Ports`](ports::Ports), and [`services::start`] runs its background work.
//!
//! May import domain, store and integrations. Must not import `clawban-mcp`, `clawban-kit` or Rune.

pub mod command;
pub mod demo;
pub mod engine;
pub mod events;
pub mod files;
pub mod for_mcp;
pub mod ports;
pub mod query;
pub mod services;

pub mod automation;
pub mod crew;
pub mod monitor;
pub mod notify;
pub mod outbound;
pub mod outbox;
pub mod recycle;
pub mod sync;
pub mod theme;
pub mod tokens;

#[cfg(test)]
mod testing;
