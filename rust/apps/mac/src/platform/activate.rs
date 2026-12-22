//! Bringing another copy of the app to the front.

use objc2_app_kit::{NSApplicationActivationOptions, NSRunningApplication};

/// Asks macOS to bring the process forward. `false` when it runs no app, or macOS says no.
pub fn bring_forward(pid: u32) -> bool {
    let Ok(pid) = i32::try_from(pid) else {
        return false;
    };
    NSRunningApplication::runningApplicationWithProcessIdentifier(pid).is_some_and(|app| {
        app.activateWithOptions(NSApplicationActivationOptions::ActivateAllWindows)
    })
}
