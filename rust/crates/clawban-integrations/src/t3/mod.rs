//! T3 Code: its database, read-only, its CLI, and its server.
//!
//! Everything comes back as typed values; T3's JSON and SQL stay in here. Nothing writes to T3's database or files:
//! changes go through [`cli`] or [`server`].

pub mod cli;
pub mod command;
pub mod db;
pub mod import;
mod json;
mod legacy;
pub mod models;
pub mod paths;
pub mod requests;
pub mod runtime;
pub mod server;
pub mod skills;
pub mod transcript;
pub mod ws;

#[cfg(test)]
mod fixture;
