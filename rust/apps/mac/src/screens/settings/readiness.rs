//! What Rex needs on this Mac, one by one.

use crate::shell::after_panic::AfterPanic;
use clawban_kit::ui::counted;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use clawban_domain::agent_runtime::RexCli;
use clawban_engine::services::PANICKED;
use clawban_integrations::process::{ProcessRunner, Tool, version};
use clawban_integrations::rex::RexClient;
use clawban_integrations::rex::client::REMOTE_CONTROL_WARNING;
use clawban_integrations::rex::hooks::{HookInstaller, HookStatus};

use super::services::short;

/// How a thing on the readiness list is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Item {
    Ok(String),
    Warning(String),
    Failing(String),
    /// Not there, and it doesn't have to be.
    Optional(String),
}

/// What Rex needs, one by one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Readiness {
    pub cli: Item,
    pub server: Item,
    pub clove: Item,
    /// Where each coding CLI is, in the order of [`RexCli`].
    pub agents: Vec<(RexCli, Option<String>)>,
    pub hooks: Vec<(RexCli, Result<HookStatus, String>)>,
}

impl AfterPanic for Readiness {
    fn after_panic() -> Self {
        let unknown = || Item::Failing(PANICKED.to_owned());
        Self {
            cli: unknown(),
            server: unknown(),
            clove: unknown(),
            agents: Vec::new(),
            hooks: Vec::new(),
        }
    }
}

impl Readiness {
    /// The same Mac without Rex and its hooks, which the demo shows too.
    pub fn without_rex(self) -> Self {
        Self {
            cli: Item::Failing(NO_REX.to_owned()),
            server: Item::Warning(needs_rex()),
            hooks: ALL_CLIS
                .map(|cli| (cli, Ok(HookStatus::NotInstalled)))
                .into(),
            ..self
        }
    }
}

const NO_REX: &str =
    "Rex CLI not found in trusted directories (~/.local/bin, /opt/homebrew/bin, Rex Server.app).";

pub const ALL_CLIS: [RexCli; 3] = [RexCli::Claude, RexCli::Codex, RexCli::Agy];

/// Where the answers come from.
pub struct Probe<'a> {
    pub runner: Arc<dyn ProcessRunner>,
    pub locate: &'a dyn Fn(Tool) -> Option<PathBuf>,
    pub home: &'a Path,
    /// `None` when Clawban can't tell where its hook program is.
    pub installer: Option<HookInstaller>,
}

impl Probe<'_> {
    pub fn readiness(&self) -> Readiness {
        let runner = &*self.runner;
        let (cli, server) = match (self.locate)(Tool::Rex) {
            None => (Item::Failing(NO_REX.to_owned()), Item::Warning(needs_rex())),
            Some(_) => match version::rex(runner) {
                Ok(found) => (
                    Item::Ok(format!(
                        "v{} (API rev {})",
                        found.version, found.api_revision
                    )),
                    self.server(),
                ),
                Err(why) => (Item::Failing(why.to_string()), Item::Warning(needs_rex())),
            },
        };
        let clove = match (self.locate)(Tool::Clove) {
            None => Item::Optional(
                "Not installed (optional — Rex falls back to git worktree).".to_owned(),
            ),
            Some(_) => match version::clove(runner) {
                Ok(found) => Item::Ok(format!("v{found}")),
                Err(why) => Item::Warning(why.to_string()),
            },
        };
        let find = |cli| {
            let path = (self.locate)(tool(cli));
            let path = path.map(|path| short(&path.to_string_lossy()));
            (cli, path)
        };
        Readiness {
            cli,
            server,
            clove,
            agents: ALL_CLIS.map(find).into(),
            hooks: self.hooks(),
        }
    }

    fn hooks(&self) -> Vec<(RexCli, Result<HookStatus, String>)> {
        let status = |cli| match &self.installer {
            Some(installer) => installer.status(cli).map_err(|why| why.to_string()),
            None => Ok(HookStatus::NotInstalled),
        };
        ALL_CLIS.map(|cli| (cli, status(cli))).into()
    }

    /// Never starts Rex.
    fn server(&self) -> Item {
        let client = RexClient::new(self.runner.clone(), self.home, || {});
        let Ok(found) = client.sessions() else {
            let words = "Rex server not running — open Rex.app or start a Rex agent to launch it.";
            return Item::Warning(words.to_owned());
        };
        let count = counted(found.len(), "session");
        let clients = client.clients().unwrap_or_default();
        if clients.iter().any(|c| c.is_app && c.is_connected) {
            Item::Ok(format!("Running ({count}) · Rex.app connected"))
        } else {
            Item::Warning(format!(
                "Server running ({count}), but Rex.app isn't connected. {REMOTE_CONTROL_WARNING}"
            ))
        }
    }
}

pub const fn tool(cli: RexCli) -> Tool {
    match cli {
        RexCli::Claude => Tool::Claude,
        RexCli::Codex => Tool::Codex,
        RexCli::Agy => Tool::Agy,
    }
}

fn needs_rex() -> String {
    format!(
        "Unavailable until Rex CLI >= rev {} is installed.",
        version::MINIMUM_REX_API
    )
}

#[cfg(test)]
mod tests {
    use clawban_integrations::process::{FakeRunner, Output};
    use clawban_integrations::rex::hooks::ConfigFiles;

    use super::*;

    fn answer(tool: Tool, args: &str) -> Output {
        match (tool, args) {
            (Tool::Rex, "version --json") => {
                Output::ok(r#"{"rex_version":"1.0.2-preview.2","api_revision":37}"#)
            }
            (Tool::Rex, "--autostart=false ls --json") => {
                Output::ok(r#"{"sessions":[{"session_id":"session:abcd","label":"clawban-app"}]}"#)
            }
            (Tool::Rex, "--autostart=false client ls --json") => Output::ok(r#"{"clients":[]}"#),
            (Tool::Clove, "--version") => Output::ok("clove 0.1.48"),
            _ => Output::failed(1, "unexpected"),
        }
    }

    #[test]
    fn all_five_things_are_looked_at_and_codex_hooks_want_trust() {
        let home = tempfile::tempdir().unwrap();
        let installer = HookInstaller::new(
            ConfigFiles::in_home(home.path()),
            "/Applications/Clawban.app/Contents/MacOS/clawban-rex-hook",
            home.path().join("states"),
        );
        assert!(installer.install(RexCli::Codex).unwrap());
        let runner = Arc::new(FakeRunner::new(|run| {
            let args: Vec<_> = run.args.iter().map(|a| a.to_string_lossy()).collect();
            Ok(answer(run.tool, &args.join(" ")))
        }));
        let everything = |tool: Tool| {
            (tool != Tool::Agy).then(|| PathBuf::from("/usr/local/bin").join(tool.name()))
        };
        let probe = Probe {
            runner: runner.clone(),
            locate: &everything,
            home: home.path(),
            installer: Some(installer),
        };

        let found = probe.readiness();
        let ok = |words: &str| Item::Ok(words.to_owned());
        assert_eq!(found.cli, ok("v1.0.2-preview.2 (API rev 37)"));
        let Item::Warning(server) = &found.server else {
            panic!("no app is connected: {:?}", found.server);
        };
        assert!(server.contains("Server running (1 session)"), "{server}");
        assert!(server.contains(REMOTE_CONTROL_WARNING), "{server}");
        assert_eq!(found.clove, ok("v0.1.48"));
        let has: Vec<_> = found
            .agents
            .iter()
            .map(|(_, path)| path.is_some())
            .collect();
        assert_eq!(has, [true, true, false]);
        let hooks: Vec<_> = found
            .hooks
            .into_iter()
            .map(|(_, how)| how.unwrap())
            .collect();
        use HookStatus::{NotInstalled, Untrusted};
        assert_eq!(hooks, [NotInstalled, Untrusted, NotInstalled]);
        assert_eq!(runner.calls().len(), 4);
    }

    #[test]
    fn without_rex_nothing_is_started() {
        let runner = Arc::new(FakeRunner::always(Ok(Output::ok(""))));
        let probe = Probe {
            runner: runner.clone(),
            locate: &|_| None,
            home: Path::new("/nowhere"),
            installer: None,
        };
        let found = probe.readiness();
        assert_eq!(found.cli, Item::Failing(NO_REX.to_owned()));
        assert_eq!(found.server, Item::Warning(needs_rex()));
        assert!(matches!(found.clove, Item::Optional(_)));
        assert!(runner.calls().is_empty());
    }
}
