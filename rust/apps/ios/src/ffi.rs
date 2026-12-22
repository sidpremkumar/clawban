//! C functions the Xcode target calls. One of the three modules where `unsafe` is allowed; every block needs a `// SAFETY:` comment.
#![cfg(target_os = "ios")]
#![allow(unsafe_code)]

use std::ffi::c_void;

/// Creates the app's view: a `UIView *` the caller owns (+1 retained). Call it on the main thread.
/// `RuneHostView` takes the reference over; nothing else should call this. Declared in `include/ClawbanRune.h`.
// SAFETY: the symbol is prefixed, so nothing else in the app defines it.
#[unsafe(no_mangle)]
pub extern "C" fn clawban_ios_create_view() -> *mut c_void {
    rune::ios::view_app(crate::app())
}
