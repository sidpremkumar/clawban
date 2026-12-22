//! T3 Code and Rex as they are on this Mac.

use std::sync::Arc;

use clawban_domain::agent_runtime::{AgentRuntime, RuntimeRegistry};
use clawban_domain::secrets::{SecretKey, SecretSource};
use clawban_domain::time::{Clock, SystemClock};
use clawban_engine::outbound::live::Permit;
use clawban_engine::ports::{Openable, Opener};
use clawban_engine::tokens::{TokenError, Tokens};
use clawban_integrations::http::UreqClient;
use clawban_integrations::process::SystemRunner;
use clawban_integrations::rex::audit::AuditLog;
use clawban_integrations::rex::redact::Redactor;
use clawban_integrations::rex::runtime::{RexParts, RexSettings};
use clawban_integrations::rex::telemetry::Telemetry;
use clawban_integrations::rex::{RexClient, RexRuntime};
use clawban_integrations::t3::cli::Cli;
use clawban_integrations::t3::db::Database;
use clawban_integrations::t3::paths::T3Paths;
use clawban_integrations::t3::runtime::T3Runtime;
use clawban_integrations::t3::server::Server;
use clawban_integrations::worktree::Worktrees;
use clawban_store::paths::DataRoot;
use clawban_store::secrets::SecretFile;
use clawban_store::seed::Seed;

use super::guard::Guarded;
use crate::platform::opener::MacOpener;

const REX_APP: &str = "com.superlogical.rex";

pub fn all(
    root: &DataRoot,
    runner: &Arc<SystemRunner>,
    clock: &Arc<SystemClock>,
    secrets: &Arc<SecretFile>,
    seed: Seed,
    permit: Option<&Permit>,
) -> Result<RuntimeRegistry, TokenError> {
    let home = runner.home().to_owned();
    let clock: Arc<dyn Clock> = clock.clone();
    let paths = T3Paths::of_user(&home);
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
    let tokens = Arc::new(Tokens::open(root, seed, redactor.clone(), clock.clone())?);

    let t3 = T3Runtime::new(Server {
        database: Arc::new(Database::new(paths.database(), clock.clone())),
        paths,
        http: Arc::new(UreqClient::new()),
        tokens: tokens.clone(),
        cli: Cli::new(runner.clone()),
        clock: clock.clone(),
        pause: Arc::new(std::thread::sleep),
    });

    let rex = RexRuntime::new(RexParts {
        client: RexClient::new(runner.clone(), &home, show_rex),
        programs: runner.clone(),
        worktrees: Worktrees::new(runner.clone(), &home),
        telemetry: Arc::new(Telemetry::new(
            folder.join("states"),
            redactor.clone(),
            clock.clone(),
        )),
        tokens,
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
    Ok(all)
}

fn show_rex() {
    // Nothing to say when it isn't there: the pane it was to show is gone too.
    let _ = MacOpener.open(&Openable::App {
        bundle_id: REX_APP.to_owned(),
        url: None,
    });
}
