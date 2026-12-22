//! The engine's ports as this app has them: AppKit, the user's keys and the installed runtimes.

mod guard;
pub mod runtimes;

use std::sync::Arc;

use clawban_domain::time::SystemClock;
use clawban_engine::outbound::live::{Permit, ShippedApp};
use clawban_engine::ports::{
    AgentCli, AtOnce, CliRegistration, CliStatus, Later, OnThread, Outside, PortError, Ports,
    ThisMac, ThisMacParts,
};
use clawban_engine::tokens::{TokenError, Tokens};
use clawban_integrations::process::SystemRunner;
use clawban_store::paths::DataRoot;
use clawban_store::secrets::SecretFile;
use clawban_store::seed::Seed;

use crate::identity::Identity;
use crate::platform::notify::MacNotifier;
use crate::platform::opener::MacOpener;
use crate::platform::sounds::MacSounds;
use crate::platform::zone::SystemZone;
use crate::screens::canvases::render::OffScreen;

/// The real ones. Agents are started and written to only with a `permit`. `seed` makes the tokens agents show, so it has to
/// be random.
pub fn real(
    root: &DataRoot,
    notifier: Arc<MacNotifier>,
    permit: Option<&Permit>,
    shipped: Arc<dyn ShippedApp>,
    seed: Seed,
) -> Result<Ports, TokenError> {
    let clock = Arc::new(SystemClock);
    let secrets = Arc::new(SecretFile::new(root));
    let redactor = ThisMac::redactor_for(secrets.clone());
    let tokens = Arc::new(Tokens::open(root, seed, redactor.clone(), clock.clone())?);
    let mac = Arc::new(ThisMac::new(ThisMacParts {
        root: root.clone(),
        runner: Arc::new(SystemRunner::new()),
        clock: clock.clone(),
        secrets: secrets.clone(),
        tokens: tokens.clone(),
        redactor,
        show_rex: Arc::new(runtimes::show_rex),
        shipped,
        build: build(),
    }));
    Ok(Ports {
        clock,
        zone: Arc::new(SystemZone),
        secrets,
        notifier,
        sounds: Arc::new(MacSounds),
        opener: Arc::new(MacOpener),
        runtimes: runtimes::guarded(&mac, permit),
        canvases: Arc::new(OffScreen::new(mac.clone())),
        clis: Arc::new(LaterStage),
        tokens: Some(tokens),
        lookups: mac.clone(),
        later: later(),
        outside: works_outside().then_some(mac as Arc<dyn Outside>),
    })
}

/// Whether the services look at this Mac's agents. Never in a test, nor in a run without a window.
fn works_outside() -> bool {
    !cfg!(test) && !rune::is_headless()
}

/// How the canvases' pages are read. Without a window nothing tells the app that one was, so there it is done at once.
pub fn later() -> Arc<dyn Later> {
    if cfg!(test) || rune::is_headless() {
        Arc::new(AtOnce)
    } else {
        Arc::new(OnThread)
    }
}

/// Which build this is. One without a bundle is always the same.
fn build() -> String {
    let exe = std::env::current_exe().ok();
    let identity = exe.and_then(|exe| Identity::of(&exe).ok());
    identity.map_or_else(|| "development".to_owned(), |identity| identity.build)
}

/// What no stage has built yet, saying so.
struct LaterStage;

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
