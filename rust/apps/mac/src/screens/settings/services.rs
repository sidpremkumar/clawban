//! What the Settings window asks of the services outside Clawban: whether a key works, whether T3 and Rex are there, and
//! what only acts when the app is live. Each call takes time, so make them through `look_up`.

use crate::shell::after_panic::AfterPanic;
use std::path::PathBuf;
use std::sync::Arc;

use clawban_domain::agent_runtime::{RexCli, RuntimeKind};
use clawban_domain::board::workspace::ByRole;
use clawban_domain::secrets::{Redacted, SecretKey, SecretSource};
use clawban_domain::time::{Clock, SystemClock};
use clawban_engine::engine::Engine;
use clawban_engine::outbound::{Act, Acted, Answer, Outbound, OutboundError};
use clawban_engine::ports::{AgentCli, Openable, PortError};
use clawban_engine::services::PANICKED;
use clawban_integrations::clove;
use clawban_integrations::grafana::GrafanaClient;
use clawban_integrations::hex::mcp::{HexMcpSetup, McpClient, McpStatus};
use clawban_integrations::hex::{HexClient, HexError, HexProbe};
use clawban_integrations::http::UreqClient;
use clawban_integrations::linear::{self, LinearApi, oauth};
use clawban_integrations::process::SystemRunner;
use clawban_integrations::rex::hooks::{HookError, HookInstaller, HookStatus};
use clawban_integrations::t3::cli::Cli;
use clawban_integrations::t3::db::Database;
use clawban_integrations::t3::paths::T3Paths;
use clawban_integrations::t3::server::{Connection, Server};

use super::fixtures;
use super::outside::{Outside, Refused};
use super::readiness::{Probe, Readiness};
use super::repos::Workspaces;
use super::setup::Tools;

const NOT_READY: &str = "Clawban isn't ready yet.";

/// One secret, as it was typed and before it is saved.
struct Typed {
    key: SecretKey,
    value: Redacted<String>,
}

impl SecretSource for Typed {
    fn get(&self, key: SecretKey) -> Option<Redacted<String>> {
        (key == self.key).then(|| self.value.clone())
    }
}

/// Asks Linear who the user is, with `secrets` in place of what is saved.
fn viewer(secrets: &dyn SecretSource, clock: &Arc<dyn Clock>) -> Result<String, Refused> {
    let http = Arc::new(UreqClient::new());
    // It was made just now, so nothing is refreshed.
    let api: Box<dyn LinearApi> =
        linear::connect(secrets, http, Arc::clone(clock), Box::new(|_| {}))
            .map_err(Refused::because)?;
    api.viewer_name().map_err(Refused::because)
}

/// Whether Clawban can change T3's threads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    /// The CLI isn't there.
    Unavailable,
    Known(Connection),
    /// There is a token, but T3 isn't asked about it unless the app is live.
    NotAsked,
}

impl Control {
    pub const NOT_ASKED: &str = "Connected (not checked in this build)";
}

/// What is known of T3 Code on this Mac.
#[derive(Clone, Debug, PartialEq)]
pub struct T3Facts {
    pub found: Workspaces,
    pub control: Control,
    /// Clawban keeps a token for T3, which "Disconnect" forgets.
    pub has_token: bool,
    /// The token's file can't be read.
    pub trouble: Option<String>,
}

impl AfterPanic for T3Facts {
    fn after_panic() -> Self {
        Self {
            found: Workspaces::after_panic(),
            control: Control::Unavailable,
            has_token: false,
            trouble: Some(PANICKED.to_owned()),
        }
    }
}

/// What is known of Hex on this Mac: the CLI probe and MCP registration per CLI.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HexFacts {
    pub probe: HexProbe,
    pub clis: Vec<(AgentCli, Result<McpStatus, String>)>,
}

impl AfterPanic for HexFacts {
    fn after_panic() -> Self {
        Self {
            probe: HexProbe {
                binary: None,
                version: None,
                status: Err(HexError::CommandFailed(PANICKED.to_owned())),
            },
            clis: Vec::new(),
        }
    }
}

/// A path with the home folder as `~`.
pub fn short(path: &str) -> String {
    let runner = SystemRunner::new();
    let home = runner.home().to_string_lossy();
    match path.strip_prefix(&*home) {
        Some(rest) if rest.starts_with('/') => format!("~{rest}"),
        _ => path.to_owned(),
    }
}

impl Outside {
    pub const fn acts(&self) -> bool {
        matches!(self, Self::Mac { live: true, .. })
    }

    fn clock(&self) -> Arc<dyn Clock> {
        match self {
            Self::Demo => Arc::new(SystemClock),
            Self::Mac { clock, .. } => Arc::clone(clock),
        }
    }

    /// Tries an API key and saves it when it works. Says who it belongs to.
    pub fn try_linear_key(&self, engine: &Engine, key: &str) -> Result<String, Refused> {
        let value = Redacted::new(key.trim().to_owned());
        let name = match self {
            Self::Demo => fixtures::VIEWER.to_owned(),
            Self::Mac { .. } => {
                let typed = Typed {
                    key: SecretKey::LinearApiKey,
                    value: value.clone(),
                };
                viewer(&typed, &self.clock())?
            }
        };
        let secrets = &engine.ports().secrets;
        secrets
            .save(SecretKey::LinearApiKey, Some(&value))
            .map_err(Refused::because)?;
        Ok(name)
    }

    /// Signs in through the browser. The tokens aren't saved yet: the user may have called it off meanwhile.
    pub fn sign_in(&self, engine: &Engine) -> Result<(Redacted<String>, String), Refused> {
        if !self.acts() {
            let would_have = "open Linear's sign-in page in your browser and save the sign-in";
            return Err(Refused::dry_run(would_have));
        }
        // An unreadable file of keys couldn't take the sign-in, so say so before the user signs in.
        let secrets = &engine.ports().secrets;
        secrets
            .read(SecretKey::LinearOAuthTokens)
            .map_err(Refused::because)?;
        let clock = self.clock();
        let opener = engine.ports().opener.clone();
        let open = move |page: &url::Url| {
            // Without a browser the sign-in ends at its time limit, which says so.
            let _ = opener.open(&Openable::Url(page.to_string()));
        };
        let tokens =
            oauth::sign_in(&UreqClient::new(), &*clock, &open).map_err(Refused::because)?;
        let value = tokens.to_saved();
        let typed = Typed {
            key: SecretKey::LinearOAuthTokens,
            value: value.clone(),
        };
        let name = viewer(&typed, &clock)?;
        Ok((value, name))
    }

    /// Tries a Grafana, and saves `token` when it works. Without one the saved token is used.
    pub fn try_grafana(
        &self,
        engine: &Engine,
        address: &str,
        token: &str,
    ) -> Result<String, Refused> {
        let secrets = &engine.ports().secrets;
        let typed = Some(token.trim()).filter(|token| !token.is_empty());
        let typed = typed.map(|token| Typed {
            key: SecretKey::GrafanaToken,
            value: Redacted::new(token.to_owned()),
        });
        let said = match self {
            Self::Demo => fixtures::GRAFANA.to_owned(),
            Self::Mac { .. } => {
                let source: &dyn SecretSource = match &typed {
                    Some(typed) => typed,
                    None => secrets.as_ref(),
                };
                let http = Arc::new(UreqClient::new());
                let client = GrafanaClient::new(address, source, http, self.clock());
                let client = client.map_err(Refused::because)?;
                let organisation = client.check().map_err(Refused::because)?;
                let sources = client.datasources().map_err(Refused::because)?;
                let usable = sources.iter().filter(|source| source.is_allowed()).count();
                format!("Connected to {organisation}: {usable} queryable datasource(s)")
            }
        };
        if let Some(typed) = &typed {
            secrets
                .save(typed.key, Some(&typed.value))
                .map_err(Refused::because)?;
        }
        Ok(said)
    }

    pub fn t3_facts(&self, engine: &Engine) -> T3Facts {
        let found = self.workspaces();
        if matches!(self, Self::Demo) {
            return T3Facts {
                found,
                control: Control::Known(Connection::Connected),
                has_token: true,
                trouble: None,
            };
        }
        let token = engine.tokens().map_or(Ok(None), |tokens| tokens.t3_token());
        let control = if found.is_installed {
            self.t3_control(engine)
        } else {
            Control::Unavailable
        };
        T3Facts {
            found,
            control,
            has_token: matches!(token, Ok(Some(_))),
            trouble: token.err().map(|why| why.to_string()),
        }
    }

    /// Whether T3 takes Clawban's token, for a Mac that has T3.
    pub fn t3_control(&self, engine: &Engine) -> Control {
        let token = engine.tokens().map_or(Ok(None), |tokens| tokens.t3_token());
        match token {
            Ok(None) => Control::Known(Connection::NotConnected),
            Err(_) => Control::Known(Connection::TokenRejected),
            Ok(Some(_)) if self.acts() => match self.t3_server(engine) {
                Some(server) => Control::Known(server.check()),
                None => Control::Known(Connection::NotConnected),
            },
            Ok(Some(_)) => Control::NotAsked,
        }
    }

    /// The organisation the saved Grafana answers for.
    pub fn grafana_organisation(&self, engine: &Engine, address: &str) -> Result<String, Refused> {
        let http = Arc::new(UreqClient::new());
        let secrets = engine.ports().secrets.as_ref();
        let client = GrafanaClient::new(address, secrets, http, self.clock());
        client
            .map_err(Refused::because)?
            .check()
            .map_err(Refused::because)
    }

    /// T3's server, to ask whether it takes the token.
    fn t3_server(&self, engine: &Engine) -> Option<Server> {
        let runner = Arc::new(SystemRunner::new());
        let paths = T3Paths::of_user(runner.home());
        let clock = self.clock();
        Some(Server {
            database: Arc::new(Database::new(paths.database(), Arc::clone(&clock))),
            paths,
            http: Arc::new(UreqClient::new()),
            tokens: engine.tokens()?.clone(),
            cli: Cli::new(runner),
            clock,
            pause: Arc::new(std::thread::sleep),
        })
    }

    /// Acts through the gate, which asks for leave at that moment and writes the act down. The demo never gets there.
    pub(super) fn through<T, E>(
        &self,
        engine: &Engine,
        would_have: impl Into<String>,
        act: impl FnOnce(&Outbound) -> Acted<T, E>,
    ) -> Result<T, Refused>
    where
        OutboundError<E>: ToString,
    {
        let desk = engine.services().filter(|_| !matches!(self, Self::Demo));
        let answer = match desk {
            Some(desk) => act(&desk.tools.out).map_err(Refused::because)?,
            None if self.acts() => return Err(Refused::because(NOT_READY)),
            None => Answer::DryRun,
        };
        answer.done().ok_or_else(|| Refused::dry_run(would_have))
    }

    /// Has T3 give Clawban a token.
    pub fn connect_t3(&self, engine: &Engine) -> Result<(), Refused> {
        let would_have = "have T3 Code make Clawban a token to settle and rename threads with";
        self.through(engine, would_have, Outbound::connect_to_t3)
    }

    /// Forgets T3's token. Nothing is sent: T3 honours it until the user revokes it there.
    pub fn disconnect_t3(&self, engine: &Engine) -> Result<(), Refused> {
        if matches!(self, Self::Demo) {
            return Err(Refused::dry_run("forget the token T3 Code gave Clawban"));
        }
        let forgotten = engine.tokens().map(|tokens| tokens.forget_t3());
        forgotten.unwrap_or(Ok(())).map_err(Refused::because)
    }

    /// Which agent tools are on this Mac. Only looks for their files.
    pub fn tools(&self, engine: &Engine) -> Tools {
        if matches!(self, Self::Demo) {
            return Tools {
                t3: true,
                rex: true,
            };
        }
        let runtimes = engine.runtimes();
        let is_there = |kind| {
            let runtime = runtimes.registered(kind);
            runtime.is_some_and(|runtime| runtime.is_installed())
        };
        Tools {
            t3: is_there(RuntimeKind::T3),
            rex: is_there(RuntimeKind::Rex),
        }
    }

    /// Looks at everything Rex needs. Only for when Rex is on: it runs `rex` and `clove`.
    pub fn readiness(&self) -> Readiness {
        if matches!(self, Self::Demo) {
            return fixtures::readiness();
        }
        let runner = Arc::new(SystemRunner::new());
        let probe = Probe {
            home: runner.home(),
            locate: &|tool| runner.locate(tool),
            runner: runner.clone(),
            installer: self.installer(),
        };
        probe.readiness()
    }

    fn installer(&self) -> Option<HookInstaller> {
        let Self::Mac { lookups, .. } = self else {
            return None;
        };
        let app = std::env::current_exe().ok()?;
        let program = app.with_file_name("clawban-rex-hook");
        lookups.as_ref()?.rex_hooks(&program)
    }

    /// Whether a CLI tells Clawban how its agents are doing. Reads its settings files.
    pub fn hook_status(&self, cli: RexCli) -> Option<Result<HookStatus, HookError>> {
        Some(self.installer()?.status(cli))
    }

    /// Adds Clawban's hook to a CLI's own settings, or takes it out.
    pub fn set_hook(&self, engine: &Engine, cli: RexCli, install: bool) -> Result<(), Refused> {
        let would_have = Act::SetRexHook { cli, install }.to_string();
        let Some(installer) = self.installer() else {
            return Err(if self.acts() {
                Refused::because("Can't tell where Clawban's hook program is.")
            } else {
                Refused::dry_run(would_have)
            });
        };
        self.through(engine, would_have, |out| {
            out.set_rex_hook(&installer, cli, install)
        })
    }

    /// Adds Clawban's MCP tools to an agent CLI's own settings, or takes them out.
    pub fn set_tools(&self, engine: &Engine, cli: AgentCli, add: bool) -> Result<(), Refused> {
        let would_have = Act::SetTools { cli, add }.to_string();
        let clis = &engine.ports().clis;
        self.through(engine, would_have, |out| {
            out.set_tools(clis.as_ref(), cli, add)
        })
    }

    /// The repos Clove manages, by their real paths.
    pub fn clove_repos(&self) -> Result<Vec<PathBuf>, Refused> {
        if matches!(self, Self::Demo) {
            return Ok(Vec::new());
        }
        let runner = SystemRunner::new();
        let found = clove::initialized_repos(&runner, runner.home()).map_err(Refused::because)?;
        Ok(found.into_iter().collect())
    }

    /// Probes Hex CLI installation, version, and running status.
    pub fn probe_hex(&self) -> HexProbe {
        if matches!(self, Self::Demo) {
            return super::hex::demo_probe();
        }
        let runner = Arc::new(SystemRunner::new());
        HexClient::new(runner.clone(), runner).probe()
    }

    /// Probes Hex and checks `hex mcp` registration in Claude Code, Codex and Antigravity.
    pub fn hex_facts(&self) -> HexFacts {
        if matches!(self, Self::Demo) {
            return super::hex::demo_facts();
        }
        let runner = Arc::new(SystemRunner::new());
        let probe = HexClient::new(runner.clone(), runner.clone()).probe();
        let clis = if probe.binary.is_some() {
            let home = runner.home().to_owned();
            let setup = HexMcpSetup::new(home, runner.clone(), runner);
            AgentCli::ALL
                .into_iter()
                .map(|cli| {
                    let client = match cli {
                        AgentCli::Claude => McpClient::Claude,
                        AgentCli::Codex => McpClient::Codex,
                        AgentCli::Agy => McpClient::Agy,
                    };
                    let status = setup.status(client).map_err(|why| why.to_string());
                    (cli, status)
                })
                .collect()
        } else {
            Vec::new()
        };
        HexFacts { probe, clis }
    }

    /// Registers or removes `hex mcp` in an agent CLI's settings, gated by live mode.
    pub fn set_hex_mcp(&self, engine: &Engine, cli: AgentCli, add: bool) -> Result<(), Refused> {
        let would_have = Act::SetHexMcp { cli, add }.to_string();
        let runner = Arc::new(SystemRunner::new());
        let home = runner.home().to_owned();
        let setup = HexMcpSetup::new(home, runner.clone(), runner);
        self.through(engine, would_have, |out| out.set_hex_mcp(&setup, cli, add))
    }

    /// Starts dictation recording in Hex.
    pub fn start_hex_dictation(&self) -> Result<(), String> {
        if matches!(self, Self::Demo) {
            return Ok(());
        }
        let runner = Arc::new(SystemRunner::new());
        HexClient::new(runner.clone(), runner)
            .start_dictation()
            .map_err(|why| why.to_string())
    }

    /// Stops dictation recording in Hex and returns the transcript text.
    pub fn stop_hex_dictation(&self) -> Result<String, String> {
        if matches!(self, Self::Demo) {
            return Ok("Add a regression test for the retry loop.".to_owned());
        }
        let runner = Arc::new(SystemRunner::new());
        HexClient::new(runner.clone(), runner)
            .stop_dictation_and_transcribe()
            .map_err(|why| why.to_string())
    }

    /// Cancels an active dictation recording in Hex.
    pub fn cancel_hex_dictation(&self) -> Result<(), String> {
        if matches!(self, Self::Demo) {
            return Ok(());
        }
        let runner = Arc::new(SystemRunner::new());
        HexClient::new(runner.clone(), runner)
            .cancel_dictation()
            .map_err(|why| why.to_string())
    }
}

/// What is saved for a service: whether it is there, or why it can't be read.
pub fn has(engine: &Engine, key: SecretKey) -> Result<bool, PortError> {
    engine
        .ports()
        .secrets
        .read(key)
        .map(|found| found.is_some())
}

/// The kinds of T3 threads that have a model of their own.
pub const ROLES: [(&str, &str); 3] = [
    ("captain", "Captains"),
    ("minion", "Minions"),
    ("agent", "Card agents"),
];

/// The part of `roles` with this id.
pub fn role_mut<'r, T>(roles: &'r mut ByRole<T>, id: &str) -> &'r mut Option<T> {
    match id {
        "captain" => &mut roles.captain,
        "minion" => &mut roles.minion,
        _ => &mut roles.agent,
    }
}
