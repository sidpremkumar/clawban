//! What the services look at and act on.

use std::sync::Arc;

use clawban_integrations::github::Client;
use clawban_integrations::poller::CancelToken;
use clawban_integrations::rex::audit::AuditLog;
use clawban_integrations::rex::redact::Redactor;
use clawban_integrations::rex::telemetry::RexEvent;
use clawban_integrations::theme_sync;

use crate::engine::Engine;
use crate::monitor::eyes::Eyes;
use crate::outbound::Hands;
use crate::outbound::live::ShippedApp;
use crate::recycle::gauge::Measure;
use crate::sync::LinearReader;

/// The world outside Clawban: T3 Code, Rex, GitHub and Linear.
pub trait Outside: Send + Sync {
    /// Reads it.
    fn eyes(&self, engine: &Engine) -> Arc<dyn Eyes>;
    /// Changes it. Only asked for when the services are live, and only the gate gets them.
    fn hands(&self, engine: &Engine) -> Arc<dyn Hands>;
    /// The installed Clawban, which may be acting on the same agents.
    fn shipped(&self) -> Arc<dyn ShippedApp>;
    /// Knows every secret, to keep them out of what is shown.
    fn redactor(&self) -> Arc<Redactor>;
    /// The log Rex's side writes to. Whoever else writes to it shares this one, so it is rotated by one hand.
    fn audit(&self) -> Arc<AuditLog>;
    /// The user's Linear, to read. `None` while it isn't connected.
    fn linear(&self) -> Option<LinearReader> {
        None
    }
    /// Reads how full the coordinators' sessions are. `None` where there are none to read.
    fn measure(&self) -> Option<Arc<dyn Measure>> {
        None
    }
    /// Where T3 Code keeps its theme. `None` where nothing is to be followed.
    fn theme_paths(&self) -> Option<theme_sync::Paths> {
        None
    }
    /// The app's build. Coordinators started by another one are given its tools.
    fn build(&self) -> String;
    /// Tells `on_event` what happens to panes until `cancel`. Blocks.
    fn listen_to_rex(&self, cancel: &CancelToken, on_event: &mut dyn FnMut(&RexEvent));
    /// The one that reads GitHub. Whoever else reads it shares this one, so a rate limit found by any holds back all.
    fn github(&self) -> Arc<Client>;
}
