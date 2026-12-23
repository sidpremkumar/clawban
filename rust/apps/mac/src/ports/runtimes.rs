//! T3 Code and Rex as they are on this Mac.

use std::sync::Arc;

use clawban_domain::agent_runtime::{RuntimeKind, RuntimeRegistry};
use clawban_engine::outbound::live::Permit;
use clawban_engine::ports::{Openable, Opener, ThisMac};

use super::guard::Guarded;
use crate::platform::opener::MacOpener;

pub const REX_APP: &str = "com.superlogical.rex";

/// The runtimes for everybody but the engine's own gate, which asks for leave itself.
pub fn guarded(mac: &ThisMac, permit: Option<&Permit>) -> RuntimeRegistry {
    let mut all = RuntimeRegistry::default();
    for kind in [RuntimeKind::T3, RuntimeKind::Rex] {
        if let Some(runtime) = mac.runtimes().registered(kind) {
            all.register(Arc::new(Guarded {
                runtime: runtime.clone(),
                permit: permit.cloned(),
            }));
        }
    }
    all
}

pub fn show_rex() {
    // Nothing to say when it isn't there: the pane it was to show is gone too.
    let _ = MacOpener.open(&Openable::App {
        bundle_id: REX_APP.to_owned(),
        url: None,
    });
}
