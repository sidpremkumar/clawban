//! What macOS does for the app: AppKit and Foundation calls Rune doesn't cover, and the menu bar, the menu bar item, links
//! and notifications. One of the three modules where `unsafe` is allowed; every block needs a `// SAFETY:` comment.
#![allow(unsafe_code)]

pub mod activate;
pub mod links;
pub mod main_thread;
pub mod menu;
pub mod notify;
pub mod opener;
pub mod preferences;
pub mod sounds;
pub mod tray;
pub mod video;
pub mod zone;

use objc2_foundation::{NSUserDefaults, ns_string};

/// Whether this copy is opted in to beta builds. The key is the one the Swift app writes
/// (`UpdateTrack.betaDefaultsKey`), so a copy that arrives here through Sparkle keeps its track.
pub fn beta_updates() -> bool {
    NSUserDefaults::standardUserDefaults().boolForKey(ns_string!("ClawbanBetaUpdates"))
}

pub fn set_beta_updates(on: bool) {
    NSUserDefaults::standardUserDefaults().setBool_forKey(on, ns_string!("ClawbanBetaUpdates"));
}

/// Whether this copy looks for updates by itself. Sparkle's own key, so the choice made in the Swift app stays. Without
/// one it does.
pub fn automatic_updates() -> bool {
    let defaults = NSUserDefaults::standardUserDefaults();
    let key = ns_string!("SUEnableAutomaticChecks");
    defaults.objectForKey(key).is_none() || defaults.boolForKey(key)
}

/// Whether an update that is ready installs by itself. Sparkle's own key again, which its window set. Off until the user
/// turns it on.
pub fn installs_updates() -> bool {
    NSUserDefaults::standardUserDefaults().boolForKey(ns_string!("SUAutomaticallyUpdate"))
}

pub fn set_installs_updates(on: bool) {
    let defaults = NSUserDefaults::standardUserDefaults();
    defaults.setBool_forKey(on, ns_string!("SUAutomaticallyUpdate"));
}

pub fn set_automatic_updates(on: bool) {
    let defaults = NSUserDefaults::standardUserDefaults();
    defaults.setBool_forKey(on, ns_string!("SUEnableAutomaticChecks"));
}
