//! From a data folder to boards on the screen: the folder, its lock, the store or an import into it, the engine, and the
//! services. Nothing here touches the window, so each step can be tested on its own.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use clawban_domain::secrets::SecretKey;
use clawban_domain::time::{Clock, SystemClock, Timestamp};
use clawban_engine::demo::{self, DemoError};
use clawban_engine::engine::{Engine, StartError};
use clawban_engine::outbound::live::{InstalledApp, LiveRefused, Permit, ShippedApp};
use clawban_engine::ports::Ports;
use clawban_engine::ports::fakes::Fakes;
use clawban_engine::services::{Care, Config, PANICKED, StartServicesError};
use clawban_engine::tokens::TokenError;
use clawban_integrations::process::SystemRunner;
use clawban_store::import_v1::{self, ImportError};
use clawban_store::lock::{LockError, LockedRoot};
use clawban_store::paths::{DataRoot, RootError};
use clawban_store::secrets::{SecretError, SecretFile};
use clawban_store::seed::Seed;
use clawban_store::settings::prefs::PrefsExporter;
use clawban_store::store::{OpenError, Store};
use clawban_store::takeover::{self, Takeover, TakeoverError};
use clawban_store::workspace::Origin;

use crate::platform::notify::MacNotifier;
use crate::platform::preferences::SwiftPreferences;
use crate::ports;
use crate::profile::Profile;
use crate::screens::canvases::render::OffScreen;
use crate::services::{self, Running};
use crate::shell::after_panic::AfterPanic;

/// Why there are no boards to show.
#[derive(Debug, thiserror::Error)]
pub enum StartupError {
    #[error(transparent)]
    Folder(#[from] RootError),
    #[error(transparent)]
    Lock(#[from] LockError),
    #[error(transparent)]
    Boards(#[from] OpenError),
    /// Going on would look like the user had no keys.
    #[error(transparent)]
    Secrets(#[from] SecretError),
    /// Going on would lose T3's connection, and what lets running agents call Clawban.
    #[error(transparent)]
    Tokens(#[from] TokenError),
    #[error(transparent)]
    Engine(#[from] StartError),
    #[error(transparent)]
    Services(#[from] StartServicesError),
    #[error(transparent)]
    Demo(#[from] DemoError),
    /// The Swift app has the folder this one is to take over.
    #[error("the earlier Clawban is still open. Quit it, then try again")]
    SwiftAppRuns,
    /// It panicked.
    #[error("{PANICKED}")]
    Broke,
    #[error(transparent)]
    Takeover(#[from] TakeoverError),
    #[error("can't tell where the app is: {0}")]
    Bridge(#[source] std::io::Error),
}

impl AfterPanic for StartupError {
    fn after_panic() -> Self {
        Self::Broke
    }
}

/// Why nothing was imported.
#[derive(Debug, thiserror::Error)]
pub enum ImportRefused {
    #[error(
        "that is the folder the installed Clawban uses. Copy it somewhere else first and choose the copy's store.json"
    )]
    Original,
    #[error(transparent)]
    Import(#[from] ImportError),
}

/// Where the boards are and how they are opened.
#[derive(Clone)]
pub struct Place {
    pub profile: Profile,
    pub root: DataRoot,
    pub live: bool,
    /// What the engine is given to reach the outside with.
    pub ports: PortsFor,
    pub clock: Arc<dyn Clock>,
    /// The installed Clawban, which may be watching the agents on boards imported from it.
    pub shipped: Arc<dyn ShippedApp>,
    /// Where the Swift app's preferences come from. Only a release asks, once.
    pub preferences: Arc<dyn PrefsExporter + Send + Sync>,
}

/// For the installed app itself: it holds the folder's lock, so no other copy runs on these boards.
struct NoOther;

impl ShippedApp for NoOther {
    fn holds_its_lock(&self) -> bool {
        false
    }

    fn is_running(&self) -> bool {
        false
    }
}

#[derive(Clone)]
pub enum PortsFor {
    ThisMac,
    /// Nothing outside the app, with a clock that stands still.
    Demo(Box<Fakes>),
}

/// The boards as they are open.
pub struct Session {
    pub engine: Engine,
    /// `None` once they are stopped.
    pub services: Option<Running>,
    /// Hears which engine to ask. The demo posts nothing.
    pub notifier: Option<Arc<MacNotifier>>,
    /// Why the app isn't live although it was asked to be.
    pub not_live: Option<String>,
    /// What the Swift app's boards became, when they were taken over just now.
    pub took_over: Option<Takeover>,
    /// The Swift app's data as it was before, if this app ever took it over.
    pub backup: Option<PathBuf>,
}

impl Session {
    /// Stops the services and saves what is left.
    pub fn stop(&mut self) {
        if let Some(services) = self.services.take() {
            services.stop();
        }
        // An engine that can't save has told the user while it ran.
        let _ = self.engine.save_now();
    }
}

/// What is in the data folder.
pub enum Found {
    /// No boards yet. The lock keeps other copies out until there are.
    Nothing(LockedRoot),
    /// The Swift app's, which wait to be taken over.
    Swift(LockedRoot),
    Boards(Box<Session>),
}

impl Place {
    /// The installed app's, in the folder the Swift app used. Nothing moves it elsewhere.
    pub fn release(home: &Path) -> Result<Self, RootError> {
        Ok(Self {
            profile: Profile::Release,
            root: DataRoot::of_the_shipped_app(home)?,
            live: true,
            ports: PortsFor::ThisMac,
            clock: Arc::new(SystemClock),
            shipped: Arc::new(NoOther),
            preferences: preferences(),
        })
    }

    /// A dev build's.
    pub fn real(
        home_override: Option<PathBuf>,
        home: &Path,
        live: bool,
    ) -> Result<Self, RootError> {
        Ok(Self {
            profile: Profile::Dev,
            root: DataRoot::for_dev(home_override, home)?,
            live,
            ports: PortsFor::ThisMac,
            clock: Arc::new(SystemClock),
            shipped: shipped(home),
            preferences: preferences(),
        })
    }

    pub fn demo(folder: &Path) -> Result<Self, RootError> {
        let fakes = Fakes::at(demo::NOW);
        Ok(Self {
            profile: Profile::Dev,
            // macOS keeps temporary folders behind a link.
            root: DataRoot::new(folder.canonicalize()?.join("Clawban"))?,
            live: false,
            clock: fakes.clock.clone(),
            ports: PortsFor::Demo(Box::new(fakes)),
            shipped: shipped(folder),
            preferences: preferences(),
        })
    }

    /// Looks after what runs before there is an engine, which has its own.
    pub fn care(&self) -> Arc<Care> {
        Arc::new(Care::new(&self.root, self.clock.clone(), Arc::default()))
    }

    pub const fn is_demo(&self) -> bool {
        matches!(self.ports, PortsFor::Demo(_))
    }

    fn now(&self) -> Timestamp {
        Timestamp::from(self.clock.now())
    }

    /// Takes the folder and opens the boards in it, if there are any.
    pub fn open(&self) -> Result<Found, StartupError> {
        let is_due = self.profile == Profile::Release && takeover::is_due(&self.root);
        let locked = match LockedRoot::acquire(self.root.clone()) {
            // Only the Swift app opens a folder without a workspace and leaves it like that.
            Err(LockError::Held { .. }) if is_due => return Err(StartupError::SwiftAppRuns),
            locked => locked?,
        };
        if is_due {
            Ok(Found::Swift(locked))
        } else if self.root.workspace().exists() {
            Ok(Found::Boards(Box::new(self.start(locked)?)))
        } else if self.is_demo() {
            demo::fill(&locked)?;
            Ok(Found::Boards(Box::new(self.start(locked)?)))
        } else {
            Ok(Found::Nothing(locked))
        }
    }

    /// Backs up the Swift app's data, imports it and opens it. What fails leaves that data as it was.
    pub fn take_over(&self, locked: LockedRoot) -> Result<Session, StartupError> {
        let seeds = [random()?, random()?];
        let done = takeover::run(&locked, self.preferences.as_ref(), self.now(), seeds)?;
        let mut session = self.start(locked)?;
        session.took_over = Some(done);
        Ok(session)
    }

    /// Opens the store, empty when there is none, with an engine and its services on it.
    pub fn start(&self, locked: LockedRoot) -> Result<Session, StartupError> {
        if !self.is_demo() {
            // Any key does: the file is read as a whole.
            SecretFile::new(&self.root).read(SecretKey::LinearApiKey)?;
        }
        let (store, _) = Store::open(locked, self.clock.as_ref())?;
        let permit = self
            .live
            .then(|| self.permit(store.snapshot().origin))
            .transpose();
        let (permit, not_live) = match permit {
            Ok(permit) => (permit, None),
            Err(why) => (None, Some(why.to_string())),
        };
        let notifier: Option<Arc<MacNotifier>> = (!self.is_demo()).then(Arc::default);
        let ports = match (&self.ports, &notifier) {
            (PortsFor::Demo(fakes), _) => Ports {
                // Pictures are drawn here and reach nothing outside.
                canvases: Arc::new(OffScreen::new(fakes.lookups.clone())),
                later: ports::later(),
                ..fakes.ports()
            },
            (PortsFor::ThisMac, notifier) => ports::real(
                &self.root,
                &self.profile.mcp(&self.root).map_err(StartupError::Bridge)?,
                notifier.clone().unwrap_or_default(),
                permit.as_ref(),
                Arc::clone(&self.shipped),
                random()?,
            )?,
        };
        let engine = if self.is_demo() {
            Engine::with_seed(store, ports, Seed::fixed([7; 16]))?
        } else {
            Engine::new(store, ports)?
        };
        if let Some(notifier) = &notifier {
            notifier.asks(engine.clone());
        }
        let live = permit.is_some();
        let (services, not_live) = match services::start(&engine, Config { live }, self.profile) {
            // The installed app was opened in this very moment.
            Err(StartServicesError::Refused(why)) => {
                let services = services::start(&engine, Config { live: false }, self.profile)?;
                (services, Some(why.to_string()))
            }
            started => (started?, not_live),
        };
        Ok(Session {
            engine,
            services: Some(services),
            notifier,
            not_live,
            took_over: None,
            backup: takeover::backup(&self.root),
        })
    }

    /// Leave to act on agents, which imported boards don't get while the installed app watches the same ones. The boards
    /// open either way, and the user is told why.
    fn permit(&self, origin: Origin) -> Result<Permit, LiveRefused> {
        Permit::ask(Arc::new(move || origin), Arc::clone(&self.shipped))
    }

    /// Imports a copy of the Swift app's store, which is only read. The lock comes back either way.
    pub fn import(&self, locked: &LockedRoot, store: &Path) -> Result<(), ImportRefused> {
        // Boards the installed app is writing to aren't a copy.
        if matches!(DataRoot::new(store), Err(RootError::ShippedApp)) {
            return Err(ImportRefused::Original);
        }
        let seed = Seed::random().map_err(|why| ImportError::Read(std::io::Error::other(why)))?;
        import_v1::import(locked, store, self.now(), seed, Origin::ImportedFromReal)?;
        Ok(())
    }
}

fn random() -> Result<Seed, StartupError> {
    Ok(Seed::random().map_err(StartError::from)?)
}

fn preferences() -> Arc<dyn PrefsExporter + Send + Sync> {
    Arc::new(SwiftPreferences(Arc::new(SystemRunner::new())))
}

fn shipped(home: &Path) -> Arc<dyn ShippedApp> {
    let support = home.join("Library/Application Support");
    Arc::new(InstalledApp::new(&support, Arc::new(SystemRunner::new())))
}
