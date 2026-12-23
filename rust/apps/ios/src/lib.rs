//! Clawban for iPhone: every screen, drawn by Rune and linked into the Xcode target `ClawbanIOS` as a static library.
//! On mock data for now.
//!
//! May import any workspace crate. The C functions Xcode calls are in `ffi`; everything else stays safe Rust.
//!
//! - `state`: the data and where in the app you are, with no clock and no drawing.
//! - `app`: the app's state as a whole, and what its screens do to it.
//! - `screens`: what is drawn.
//! - `shots`: opening the app at a screen of one's choice.
//! - `theme`: its colours.

mod app;
mod ffi;
mod screens;
mod shots;
mod state;
#[cfg(test)]
mod tests;
mod theme;

pub use app::{App, CanvasHost, launch};
