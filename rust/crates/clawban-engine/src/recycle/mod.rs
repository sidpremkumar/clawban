//! Giving a coordinator a fresh session before its context runs out.
//!
//! [`pressure`] says how full a session is, [`t3_meter`] and [`rex_meter`] measure it, [`digest`] judges the handoff
//! the old session wrote, and [`swap`] replaces the session.

pub mod digest;
pub mod pressure;
pub mod rex_meter;
pub mod swap;
pub mod t3_meter;

#[cfg(test)]
mod tests;
