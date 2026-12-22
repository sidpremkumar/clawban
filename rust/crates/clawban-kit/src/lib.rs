//! The Clawban design kit: the Rune components its Mac and iPhone apps are assembled from.
//!
//! May import `rune` and `rune-kit`, and no other workspace crate: a component takes plain values and callbacks,
//! so it can be shown and tested without a store, a network or a file.
//!
//! - [`theme`]: the one palette, the themes it comes from, and [`theme::Theme`], which components are built with.
//! - [`tokens`]: spacing, radii, the type scales and the text zoom.
//! - [`ui`]: buttons, badges, fields, sheets, toasts and the empty, loading and error states.
//! - [`effects`]: the spinner, the running border, the pulse and the spark of a finished card.
//! - [`board`]: the board and its cards.
//! - [`markdown`]: chat messages, read: blocks, tables, links and the issues and pull requests they mention.
//! - [`chat`]: a transcript's rows, and the forms that answer an agent.
//! - [`composer`]: the box messages are written in.
//! - [`webview`]: HTML canvases, on macOS.
//! - [`testing`]: goldens. `src/testing/README.md` has the rules.

pub mod board;
pub mod chat;
pub mod composer;
pub mod effects;
pub mod markdown;
pub mod testing;
pub mod theme;
pub mod tokens;
pub mod ui;
#[cfg(target_os = "macos")]
pub mod webview;
