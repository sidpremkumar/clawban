//! Rune components Clawban's apps share (the board, the web view) and the snapshot helper for tests.
//!
//! May import `rune` and `rune-kit`, and no other workspace crate: a component takes plain values and callbacks,
//! so it can be shown and tested without a store or a network.

pub mod board;
pub mod testing;
#[cfg(target_os = "macos")]
pub mod webview;
