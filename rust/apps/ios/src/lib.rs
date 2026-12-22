//! Clawban for iPhone, linked into an Xcode target as a static library. A spike: one demo screen.
//!
//! May import any workspace crate. The C function Xcode calls is in `ffi`; everything else stays safe Rust.

mod ffi;
mod screen;

pub use screen::app;
