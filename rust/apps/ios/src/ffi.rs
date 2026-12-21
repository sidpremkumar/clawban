//! C functions the Xcode target calls. One of the three modules where `unsafe` is allowed; every block needs a `// SAFETY:` comment.
#![allow(unsafe_code)]

/// Starts the app. The Xcode target calls it once, from its own `main`.
// SAFETY: the symbol is prefixed, so nothing else in the app defines it.
#[unsafe(no_mangle)]
pub extern "C" fn clawban_ios_main() {
    crate::main();
}
