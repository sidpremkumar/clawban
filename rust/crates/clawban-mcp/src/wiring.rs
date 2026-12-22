//! What the tools need besides the engine: who has a pane's token, where denials are written down, and the window. It is
//! the one seam to what runs around the engine, so a service that isn't there yet is added here and nowhere else.

use std::sync::Arc;

use clawban_domain::board::link::DeepLink;
use clawban_domain::ids::BoardId;

use crate::auth::{NoPanes, PaneKeys};
use crate::authz::Denial;

/// Writes down that somebody was refused.
pub trait Audit: Send + Sync {
    fn denied(&self, denial: &Denial);
}

/// Keeps no log.
#[derive(Clone, Copy, Debug)]
pub struct NoAudit;

impl Audit for NoAudit {
    fn denied(&self, _: &Denial) {}
}

/// Clawban's own window. The links of [`DeepLink`] never go through macOS, which would hand them to whichever Clawban is
/// installed.
pub trait Window: Send + Sync {
    /// Brings the window to the front, on this.
    fn open(&self, link: DeepLink);
    /// The board on show.
    fn board(&self) -> Option<BoardId>;
}

/// Passed to [`crate::serve`].
#[derive(Clone)]
pub struct Wiring {
    pub panes: Arc<dyn PaneKeys>,
    pub audit: Arc<dyn Audit>,
    /// Without one, the tools that show something say they can't.
    pub window: Option<Arc<dyn Window>>,
}

impl Default for Wiring {
    /// Knows no pane's token, so only the main one opens anything.
    fn default() -> Self {
        Self {
            panes: Arc::new(NoPanes),
            audit: Arc::new(NoAudit),
            window: None,
        }
    }
}
