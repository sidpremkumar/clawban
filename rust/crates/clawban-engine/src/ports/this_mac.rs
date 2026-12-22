//! T3 Code, Rex, GitHub and Linear as they are for the user of this Mac.

mod lookups;

use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use clawban_domain::agent_runtime::RuntimeRegistry;
use clawban_domain::secrets::{Redacted, SecretKey};
use clawban_domain::time::Clock;
use clawban_integrations::github::Client;
use clawban_integrations::github::cache::PrCache;
use clawban_integrations::github::labels::LabelLists;
use clawban_integrations::grafana::{GrafanaClient, GrafanaError};
use clawban_integrations::http::guarded::GuardedClient;
use clawban_integrations::http::{HttpClient, UreqClient};
use clawban_integrations::linear::{self, LinearApi};
use clawban_integrations::poller::CancelToken;
use clawban_integrations::process::SystemRunner;
use clawban_integrations::rex::audit::AuditLog;
use clawban_integrations::rex::hooks::{ConfigFiles, HookInstaller};
use clawban_integrations::rex::redact::Redactor;
use clawban_integrations::rex::runtime::{RexParts, RexSettings};
use clawban_integrations::rex::telemetry::{RexEvent, Telemetry};
use clawban_integrations::rex::{RexClient, RexRuntime};
use clawban_integrations::t3::cli::Cli;
use clawban_integrations::t3::db::Database;
use clawban_integrations::t3::paths::T3Paths;
use clawban_integrations::t3::runtime::T3Runtime;
use clawban_integrations::t3::server::Server;
use clawban_integrations::theme_sync;
use clawban_integrations::worktree::Worktrees;
use clawban_store::paths::DataRoot;

use super::{Outside, Secrets};
use crate::engine::{Engine, WeakEngine};
use crate::monitor::eyes::Eyes;
use crate::monitor::real_eyes::{RealEyes, RealEyesParts};
use crate::outbound::live::ShippedApp;
use crate::outbound::{Hands, RealHands, RealHandsParts};
use crate::recycle::gauge::{Measure, RealMeasure};
use crate::sync::LinearReader;
use crate::tokens::Tokens;

/// What the app brings.
pub struct ThisMacParts {
    pub root: DataRoot,
    pub runner: Arc<SystemRunner>,
    pub clock: Arc<dyn Clock>,
    pub secrets: Arc<dyn Secrets>,
    /// Opened with `redactor`.
    pub tokens: Arc<Tokens>,
    /// Made with [`ThisMac::redactor_for`].
    pub redactor: Arc<Redactor>,
    /// Brings Rex.app to the front.
    pub show_rex: Arc<dyn Fn() + Send + Sync>,
    /// The shipped app, which going live has to keep out of the way of.
    pub shipped: Arc<dyn ShippedApp>,
    /// The app's build.
    pub build: String,
}

/// The one set of clients for everything outside. Making it reads and starts nothing.
pub struct ThisMac {
    parts: ThisMacParts,
    t3: Server,
    rex: Arc<RexRuntime>,
    rex_client: RexClient,
    telemetry: Arc<Telemetry>,
    audit: Arc<AuditLog>,
    github: Arc<Client>,
    labels: Mutex<LabelLists>,
    linear: Arc<Linear>,
    /// For addresses somebody else chose.
    web: GuardedClient,
    runtimes: RuntimeRegistry,
    /// Whose settings Rex starts panes with, once there is one.
    engine: Arc<Mutex<WeakEngine>>,
}

impl ThisMac {
    /// Knows the user's keys as they are when it is asked.
    pub fn redactor_for(secrets: Arc<dyn Secrets>) -> Arc<Redactor> {
        const ALL: [SecretKey; 3] = [
            SecretKey::LinearApiKey,
            SecretKey::LinearOAuthTokens,
            SecretKey::GrafanaToken,
        ];
        let known = move || ALL.into_iter().filter_map(|key| secrets.get(key)).collect();
        Arc::new(Redactor::with_source(known))
    }

    pub fn new(parts: ThisMacParts) -> Self {
        let (runner, clock) = (&parts.runner, &parts.clock);
        let home = runner.home().to_owned();
        let http: Arc<dyn HttpClient> = Arc::new(UreqClient::new());
        let paths = T3Paths::of_user(&home);
        let t3 = Server {
            database: Arc::new(Database::new(paths.database(), clock.clone())),
            paths,
            http: http.clone(),
            tokens: parts.tokens.clone(),
            cli: Cli::new(runner.clone()),
            clock: clock.clone(),
            pause: Arc::new(std::thread::sleep),
        };

        let folder = parts.root.path().join("rex");
        let states = Telemetry::states_dir_in(parts.root.path());
        let telemetry = Telemetry::new(states, parts.redactor.clone(), clock.clone());
        let telemetry = Arc::new(telemetry);
        let audit = AuditLog::file_in(parts.root.path());
        let audit = Arc::new(AuditLog::new(audit, clock.clone()));
        let engine: Arc<Mutex<WeakEngine>> = Arc::default();
        let asked = engine.clone();
        let show_rex = parts.show_rex.clone();
        let rex_client = RexClient::new(runner.clone(), &home, move || show_rex());
        let rex = Arc::new(RexRuntime::new(RexParts {
            client: rex_client.clone(),
            programs: runner.clone(),
            worktrees: Worktrees::new(runner.clone(), &home),
            telemetry: telemetry.clone(),
            tokens: parts.tokens.clone(),
            audit: audit.clone(),
            redactor: parts.redactor.clone(),
            clock: clock.clone(),
            settings: Arc::new(move || rex_settings(&asked)),
            prompts: folder.join("prompts"),
            home,
        }));

        let mut runtimes = RuntimeRegistry::default();
        runtimes.register(Arc::new(T3Runtime::new(t3.clone(), parts.redactor.clone())));
        runtimes.register(rex.clone());
        Self {
            t3,
            rex,
            rex_client,
            telemetry,
            audit,
            github: Arc::new(Client::new(runner.clone(), clock.clone())),
            labels: Mutex::default(),
            web: GuardedClient::new(),
            linear: Arc::new(Linear {
                secrets: parts.secrets.clone(),
                http,
                clock: clock.clone(),
                made: Mutex::default(),
            }),
            runtimes,
            engine,
            parts,
        }
    }

    /// Installs `program`, the app's `clawban-rex-hook`, in the CLIs. It writes where Clawban reads how panes do, which
    /// is in the data folder.
    pub fn hooks(&self, program: impl Into<PathBuf>) -> HookInstaller {
        let files = ConfigFiles::in_home(self.parts.runner.home());
        HookInstaller::new(
            files,
            program,
            Telemetry::states_dir_in(self.parts.root.path()),
        )
    }

    /// T3 Code and Rex. They act on agents without asking anybody, so what isn't the gate gets them behind a guard.
    pub const fn runtimes(&self) -> &RuntimeRegistry {
        &self.runtimes
    }

    /// The user's Grafana, at the address in the settings.
    fn grafana(&self) -> Result<GrafanaClient, GrafanaError> {
        let engine = self.engine.lock().unwrap_or_else(PoisonError::into_inner);
        let engine = engine.upgrade().ok_or(GrafanaError::NotSetUp)?;
        let address = &engine.settings().grafana.url;
        let (http, clock) = (self.t3.http.clone(), self.parts.clock.clone());
        GrafanaClient::new(address, &*self.parts.secrets, http, clock)
    }

    fn serves(&self, engine: &Engine) {
        let mut served = self.engine.lock().unwrap_or_else(PoisonError::into_inner);
        *served = engine.downgrade();
    }

    /// The runtimes, going by `engine`'s settings each time.
    fn chosen(&self, engine: &Engine) -> impl Fn() -> RuntimeRegistry + Send + Sync + 'static {
        let (all, engine) = (self.runtimes.clone(), engine.downgrade());
        move || {
            let mut runtimes = all.clone();
            runtimes.rex_enabled = is_rex_on(&engine);
            runtimes
        }
    }

    fn chosen_rex(
        &self,
        engine: &Engine,
    ) -> Arc<dyn Fn() -> Option<Arc<RexRuntime>> + Send + Sync> {
        let (rex, engine) = (self.rex.clone(), engine.downgrade());
        Arc::new(move || is_rex_on(&engine).then(|| rex.clone()))
    }
}

fn is_rex_on(engine: &WeakEngine) -> bool {
    engine.upgrade().is_some_and(|e| e.settings().rex.enabled)
}

fn rex_settings(engine: &Mutex<WeakEngine>) -> RexSettings {
    let engine = engine.lock().unwrap_or_else(PoisonError::into_inner);
    let Some(engine) = engine.upgrade() else {
        return RexSettings::default();
    };
    let settings = engine.settings();
    let (clis, args) = (settings.rex.default_cli, &settings.rex.arguments);
    RexSettings {
        captain_cli: clis.captain,
        minion_cli: clis.minion,
        claude_args: args.claude.clone(),
        codex_args: args.codex.clone(),
        agy_args: args.agy.clone(),
    }
}

impl Outside for ThisMac {
    fn eyes(&self, engine: &Engine) -> Arc<dyn Eyes> {
        self.serves(engine);
        Arc::new(RealEyes::new(RealEyesParts {
            runtimes: Arc::new(self.chosen(engine)),
            database: self.t3.database.clone(),
            attachments: self.t3.paths.attachments(),
            tokens: self.parts.tokens.clone(),
            telemetry: self.telemetry.clone(),
            rex: self.chosen_rex(engine),
            github: self.github.clone(),
            pulls: Arc::new(PrCache::new(self.github.clone())),
            runner: self.parts.runner.clone(),
            clock: self.parts.clock.clone(),
        }))
    }

    fn hands(&self, engine: &Engine) -> Arc<dyn Hands> {
        self.serves(engine);
        let linear = self.linear.clone();
        Arc::new(RealHands::new(RealHandsParts {
            runtimes: Arc::new(self.chosen(engine)),
            t3: self.t3.clone(),
            rex: self.chosen_rex(engine),
            github: self.github.clone(),
            programs: self.parts.runner.clone(),
            worktrees: Worktrees::new(self.parts.runner.clone(), self.parts.runner.home()),
            linear: Arc::new(move || linear.client()),
            clock: self.parts.clock.clone(),
        }))
    }

    fn linear(&self) -> Option<LinearReader> {
        self.linear.client().map(LinearReader::new)
    }

    fn measure(&self) -> Option<Arc<dyn Measure>> {
        let projects = self.parts.runner.home().join(".claude/projects");
        let (database, telemetry) = (self.t3.database.clone(), self.telemetry.clone());
        Some(Arc::new(RealMeasure::new(database, telemetry, projects)))
    }

    fn theme_paths(&self) -> Option<theme_sync::Paths> {
        Some(theme_sync::Paths::in_home(self.parts.runner.home()))
    }

    fn shipped(&self) -> Arc<dyn ShippedApp> {
        self.parts.shipped.clone()
    }

    fn redactor(&self) -> Arc<Redactor> {
        self.parts.redactor.clone()
    }

    fn audit(&self) -> Arc<AuditLog> {
        self.audit.clone()
    }

    fn build(&self) -> String {
        self.parts.build.clone()
    }

    fn listen_to_rex(&self, cancel: &CancelToken, on_event: &mut dyn FnMut(&RexEvent)) {
        // The next round of looks catches up on what a gap hid.
        let mut on_gap = || {};
        let mut on_event = |event| on_event(&event);
        self.telemetry
            .listen(&*self.parts.runner, cancel, &mut on_event, &mut on_gap);
    }

    fn github(&self) -> Arc<Client> {
        self.github.clone()
    }
}

/// A connection, and the secret it was made with.
type Made = (Redacted<String>, Arc<dyn LinearApi>);

/// The user's connection to Linear, which comes and goes with their key.
struct Linear {
    secrets: Arc<dyn Secrets>,
    http: Arc<dyn HttpClient>,
    clock: Arc<dyn Clock>,
    /// One client for as long as the secret stays the same, so two calls never refresh the same sign-in at once.
    made: Mutex<Option<Made>>,
}

impl Linear {
    /// A sign-in counts before a key. `None` when the user has neither.
    fn client(&self) -> Option<Arc<dyn LinearApi>> {
        let signed_in = self.secrets.get(SecretKey::LinearOAuthTokens);
        let secret = signed_in.or_else(|| self.secrets.get(SecretKey::LinearApiKey))?;
        let mut made = self.made.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((_, client)) = made.as_ref().filter(|(with, _)| *with == secret) {
            return Some(client.clone());
        }
        let store = self.secrets.clone();
        let save = move |tokens| {
            // It goes on with the new ones in memory. The next launch asks for a new sign-in.
            let _ = store.save(SecretKey::LinearOAuthTokens, Some(&tokens));
        };
        let (http, clock) = (self.http.clone(), self.clock.clone());
        let client = linear::connect(&*self.secrets, http, clock, Box::new(save)).ok()?;
        let client: Arc<dyn LinearApi> = Arc::from(client);
        *made = Some((secret, client.clone()));
        Some(client)
    }
}

#[cfg(test)]
mod tests;
