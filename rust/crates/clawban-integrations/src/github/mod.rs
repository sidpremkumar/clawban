//! GitHub, through the `gh` CLI.
//!
//! [`Client`] runs `gh` with the user's own login and turns its failures into [`GhError`]; the modules below ask it for
//! one thing each and return typed answers. Every call that takes a `Client` blocks, so make it off the UI thread. The
//! rest is parsing and timing without I/O; the rules about pull requests are `clawban_domain::pr`'s.

pub mod action;
pub mod body;
pub mod cache;
mod client;
pub mod diff;
pub mod discovery;
pub mod labels;
pub mod pictures;
pub mod pr;
pub mod review;
pub mod schedule;
pub mod tree;
mod wire;

pub use clawban_domain::pr::ids::{PrId, RepoId};
pub use client::{Client, GhError};
pub use wire::RateLimit;

#[cfg(test)]
mod tests;
