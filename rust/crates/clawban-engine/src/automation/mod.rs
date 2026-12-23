//! Moves cards as their agents work, settles finished threads, labels pull requests, and stops what keeps failing.
//!
//! The rules are pure: they say what should happen. The monitor makes it happen.

pub mod guard;
pub mod labels;
pub mod log;
pub mod moves;
pub mod settle;
#[cfg(test)]
mod tests;
