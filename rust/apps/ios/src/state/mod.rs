//! What the app knows, apart from how it is shown.
//!
//! - `model`: boards, cards, missions and messages.
//! - `mock`: the ones the app has until it can reach a Mac.
//! - `store`: all of them, and what can be done to them.
//! - `nav`: where in the app you are.
//! - `canvas`: loading a canvas's page.

pub mod canvas;
pub mod mock;
pub mod model;
pub mod nav;
pub mod store;

#[cfg(test)]
mod tests;
