//! Clawban's types and rules: boards, cards, missions, inbox, chat and pull requests, plus the traits
//! (`Clock`, `SecretSource`) that the outer layers implement.
//!
//! Must not import any other workspace crate or Rune, and does no I/O: no files, processes, sockets or
//! environment. Rules are pure functions and `step(state, event) -> Effects` machines.

pub mod agent_runtime;
pub mod board;
pub mod bridge;
pub mod card;
pub mod chat;
pub mod color;
pub mod coordinator;
pub mod ids;
pub mod inbox;
pub mod mission;
pub mod pr;
pub mod search;
pub mod secrets;
pub mod subtask;
pub mod time;
pub mod yard;

#[cfg(test)]
mod no_io_tests;
