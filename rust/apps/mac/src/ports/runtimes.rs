//! T3 Code and Rex as they are on this Mac.

use std::path::PathBuf;
use std::sync::Arc;

use clawban_domain::agent_runtime::{AgentRuntime, RuntimeRegistry};
use clawban_domain::ids::{AgentId, RexBlockId};
use clawban_domain::secrets::{Redacted, SecretKey, SecretSource};
use clawban_domain::time::{Clock, SystemClock};
use clawban_engine::outbound::live::Permit;
use clawban_engine::ports::{Openable, Opener};
use clawban_integrations::http::UreqClient;
use clawban_integrations::process::SystemRunner;
use clawban_integrations::rex::audit::AuditLog;
use clawban_integrations::rex::redact::Redactor;
use clawban_integrations::rex::runtime::{PaneTokens, RexParts, RexSettings, TokenOwner};
use clawban_integrations::rex::telemetry::Telemetry;
use clawban_integrations::rex::{RexClient, RexRuntime};
use clawban_integrations::t3::cli::Cli;
use clawban_integrations::t3::db::Database;
use clawban_integrations::t3::paths::T3Paths;
use clawban_integrations::t3::runtime::T3Runtime;
use clawban_integrations::t3::server::{Server, TokenStore};
use clawban_integrations::worktree::Worktrees;
use clawban_store::paths::DataRoot;
use clawban_store::secrets::SecretFile;

use super::guard::Guarded;
use crate::platform::opener::MacOpener;

const REX_APP: &str = "com.superlogical.rex";

pub fn all(
    root: &DataRoot,
    runner: &Arc<SystemRunner>,
    clock: &Arc<SystemClock>,
    secrets: &Arc<SecretFile>,
    permit: Option<&Permit>,
) -> RuntimeRegistry {
    let home = runner.home().to_owned();
    let clock: Arc<dyn Clock> = clock.clone();
    let paths = T3Paths::of_user(&home);
    let t3 = T3Runtime::new(Server {
        database: Arc::new(Database::new(paths.database(), clock.clone())),
        paths,
        http: Arc::new(UreqClient::new()),
        tokens: Arc::new(NotConnected),
        cli: Cli::new(runner.clone()),
        clock: clock.clone(),
        pause: Arc::new(std::thread::sleep),
    });

    let folder = root.path().join("rex");
    let keys = secrets.clone();
    let redactor = Arc::new(Redactor::with_source(move || {
        let all = [
            SecretKey::LinearApiKey,
            SecretKey::LinearOAuthTokens,
            SecretKey::GrafanaToken,
        ];
        all.into_iter().filter_map(|key| keys.get(key)).collect()
    }));
    let rex = RexRuntime::new(RexParts {
        client: RexClient::new(runner.clone(), &home, show_rex),
        programs: runner.clone(),
        worktrees: Worktrees::new(runner.clone(), &home),
        telemetry: Arc::new(Telemetry::new(
            folder.join("states"),
            redactor.clone(),
            clock.clone(),
        )),
        tokens: Arc::new(NoTokens),
        audit: Arc::new(AuditLog::new(folder.join("audit.log"), clock.clone())),
        redactor,
        clock,
        // S16 starts panes, and passes the user's settings then.
        settings: Arc::new(RexSettings::default),
        prompts: folder.join("prompts"),
        home,
    });

    let mut all = RuntimeRegistry::default();
    let runtimes: [Arc<dyn AgentRuntime>; 2] = [Arc::new(t3), Arc::new(rex)];
    for runtime in runtimes {
        all.register(Arc::new(Guarded {
            runtime,
            permit: permit.cloned(),
        }));
    }
    all
}

fn show_rex() {
    // Nothing to say when it isn't there: the pane it was to show is gone too.
    let _ = MacOpener.open(&Openable::App {
        bundle_id: REX_APP.to_owned(),
        url: None,
    });
}

/// Clawban isn't connected to T3's server: nothing keeps its token yet, as the secrets file has no place for one.
struct NotConnected;

impl TokenStore for NotConnected {
    fn load(&self) -> Option<Redacted<String>> {
        None
    }

    fn save(&self, _: &Redacted<String>) -> Result<(), String> {
        Err("this build can't keep it yet".to_owned())
    }
}

/// Tokens let a pane's agent call the MCP server, which S16 brings.
struct NoTokens;

impl PaneTokens for NoTokens {
    fn issue(&self, _: &TokenOwner) -> Result<PathBuf, String> {
        Err("this build has no server for agents to call yet".to_owned())
    }

    fn activate(&self, _: &AgentId, _: &RexBlockId) -> Result<(), String> {
        Err("this build has no server for agents to call yet".to_owned())
    }

    fn revoke(&self, _: &[AgentId]) {}
}
