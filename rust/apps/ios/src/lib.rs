//! Clawban for iPhone, linked into an Xcode target as a static library. Not built yet.
//!
//! May import any workspace crate. The C functions Xcode calls are in `ffi`; everything else stays safe Rust.

use std::time::Instant;

mod ffi;

/// The app's `main`: what the exported entry point runs. Returns when the app launched.
#[expect(
    clippy::disallowed_methods,
    reason = "launch time is measured from main"
)]
pub fn main() -> Instant {
    Instant::now()
}
