//! Everything Clawban talks to outside its own data: child processes, Git, GitHub, T3 Code, Linear, Grafana,
//! Rex and Clove.
//!
//! May import `clawban-domain` and `clawban-rex-protocol`. Must not import `clawban-store`: secrets reach it
//! through the `SecretSource` trait in `clawban_domain::secrets`. Must not import the engine or Rune.

pub mod clove;
pub mod git;
pub mod github;
pub mod grafana;
pub mod http;
pub mod linear;
pub mod process;
pub mod rex;
pub mod t3;
pub mod worktree;
