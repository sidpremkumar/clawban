//! The engine's ports as this app has them: AppKit, the user's keys and the installed runtimes.

mod guard;
mod runtimes;

use std::sync::Arc;

use clawban_domain::time::{SystemClock, Timestamp};
use clawban_engine::outbound::live::Permit;
use clawban_engine::ports::{
    AgentCli, CanvasPicture, CanvasRenderer, CliRegistration, CliStatus, PortError, Ports,
};
use clawban_engine::tokens::TokenError;
use clawban_integrations::process::SystemRunner;
use clawban_store::paths::DataRoot;
use clawban_store::secrets::SecretFile;
use clawban_store::seed::Seed;

use crate::platform::notify::MacNotifier;
use crate::platform::opener::MacOpener;
use crate::platform::sounds::MacSounds;
use crate::platform::zone::SystemZone;

/// 2026-12-10 12:00 UTC, a while after everything on the demo boards.
pub const DEMO_NOW: Timestamp = Timestamp::from_unix(1_796_904_000);

/// The real ones. Agents are started and written to only with a `permit`.
pub fn real(
    root: &DataRoot,
    notifier: Arc<MacNotifier>,
    seed: Seed,
    permit: Option<&Permit>,
) -> Result<Ports, TokenError> {
    let clock = Arc::new(SystemClock);
    let secrets = Arc::new(SecretFile::new(root));
    let runner = Arc::new(SystemRunner::new());
    let runtimes = runtimes::all(root, &runner, &clock, &secrets, seed, permit)?;
    Ok(Ports {
        clock,
        zone: Arc::new(SystemZone),
        secrets,
        notifier,
        sounds: Arc::new(MacSounds),
        opener: Arc::new(MacOpener),
        runtimes,
        canvases: Arc::new(LaterStage),
        clis: Arc::new(LaterStage),
    })
}

/// What no stage has built yet, saying so.
struct LaterStage;

impl CanvasRenderer for LaterStage {
    fn png(&self, _: &CanvasPicture) -> Result<Vec<u8>, PortError> {
        Err(PortError("this build can't draw canvases yet".to_owned()))
    }
}

impl LaterStage {
    fn no_tools() -> PortError {
        PortError("this build can't add Clawban's tools to agent CLIs yet".to_owned())
    }
}

impl CliRegistration for LaterStage {
    fn status(&self, _: AgentCli) -> Result<CliStatus, PortError> {
        Err(Self::no_tools())
    }

    fn register(&self, _: AgentCli) -> Result<(), PortError> {
        Err(Self::no_tools())
    }

    fn unregister(&self, _: AgentCli) -> Result<(), PortError> {
        Err(Self::no_tools())
    }
}
