//! GitHub, through the `gh` CLI.
//!
//! [`Client`] runs `gh` with the user's own login and turns its failures into [`GhError`]; the modules below ask it for
//! one thing each and return typed answers. Every call that takes a `Client` blocks, so make it off the UI thread. The
//! rest is rules without I/O.

pub mod action;
pub mod body;
pub mod cache;
mod client;
pub mod diff;
pub mod discovery;
pub mod events;
mod ids;
pub mod labels;
pub mod list;
pub mod poller;
pub mod pr;
pub mod review;
pub mod schedule;
pub mod tree;
pub mod watch;
mod wire;

pub use client::{Client, GhError};
pub use ids::{PrId, RepoId};
pub use wire::RateLimit;

#[cfg(test)]
mod tests;
