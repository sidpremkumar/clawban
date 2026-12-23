//! What the tools need besides the engine: who has a pane's token, where denials are written down, and the window. It is
//! the one seam to what runs around the engine, so a service that isn't there yet is added here and nowhere else.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use clawban_domain::board::link::DeepLink;
use clawban_domain::ids::BoardId;
use clawban_domain::time::Span;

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

/// Keeps secrets out of what is written down.
pub trait Secrets: Send + Sync {
    /// `secret` is one from now on.
    fn register(&self, secret: &str);
    /// `secret` no longer opens anything.
    fn unregister(&self, secret: &str);
}

/// Writes nothing down, so it has nothing to keep out.
#[derive(Clone, Copy, Debug)]
pub struct NoSecrets;

impl Secrets for NoSecrets {
    fn register(&self, _: &str) {}
    fn unregister(&self, _: &str) {}
}

/// How long an agent's answer to a question is waited for.
#[derive(Clone, Copy, Debug)]
pub struct Patience {
    pub pause: Duration,
    /// How often it is looked for after the first time.
    pub looks: u32,
}

impl Default for Patience {
    fn default() -> Self {
        Self {
            pause: Duration::from_secs(2),
            looks: 45,
        }
    }
}

impl Patience {
    pub(crate) fn whole(self) -> Span {
        let seconds = (self.pause * self.looks).as_secs();
        Span::seconds(i64::try_from(seconds).unwrap_or(i64::MAX))
    }
}

/// Passed to [`crate::serve`].
#[derive(Clone)]
pub struct Wiring {
    pub panes: Arc<dyn PaneKeys>,
    pub audit: Arc<dyn Audit>,
    /// Hears the main token, before anybody else does.
    pub secrets: Arc<dyn Secrets>,
    /// The user's home folder, for paths that start with `~/`.
    pub home: Option<PathBuf>,
    /// Without one, the tools that show something say they can't.
    pub window: Option<Arc<dyn Window>>,
    pub patience: Patience,
}

impl Default for Wiring {
    /// Knows no pane's token, so only the main one opens anything.
    fn default() -> Self {
        Self {
            panes: Arc::new(NoPanes),
            audit: Arc::new(NoAudit),
            secrets: Arc::new(NoSecrets),
            home: None,
            window: None,
            patience: Patience::default(),
        }
    }
}
