//! The MCP server agents talk to Clawban through, on a dev build's own port and in its own folder. The shipped app's
//! profile isn't used here.

use std::sync::Arc;

use clawban_domain::ids::BoardId;
use clawban_engine::engine::Engine;
use clawban_engine::services::Config;
use clawban_integrations::rex::audit::{AuditLog, Entry};
use clawban_mcp::authz::Denial;
use clawban_mcp::profile::ProfileError;
use clawban_mcp::wiring::Audit;
use clawban_mcp::{McpProfile, ServeError, Wiring};

/// Why agents can't reach Clawban.
#[derive(Debug, thiserror::Error)]
enum Trouble {
    #[error(transparent)]
    Profile(#[from] ProfileError),
    #[error(transparent)]
    Serve(#[from] ServeError),
    #[error("can't tell where the app is: {0}")]
    Bridge(#[from] std::io::Error),
}

/// The server as it runs. Without one the app works, but no agent reaches it.
#[derive(Debug)]
pub struct Server(Result<clawban_mcp::Server, Trouble>);

impl Server {
    pub fn stop(self) {
        if let Ok(server) = self.0 {
            server.stop();
        }
    }
}

struct Denials(Arc<AuditLog>);

impl Audit for Denials {
    fn denied(&self, denial: &Denial) {
        let who = denial.caller.who;
        let entry = Entry::new("auth_deny")
            .role(who.role())
            .tool(&denial.tool)
            .reason(denial.reason.as_str());
        let on = |board: BoardId| entry.clone().on(board, who.card());
        self.0.record(who.board().map_or_else(|| entry.clone(), on));
    }
}

/// The one Rex's side writes to. Without an outside nothing else writes to it.
fn audit_log(engine: &Engine) -> Arc<AuditLog> {
    let ports = engine.ports();
    ports.outside.as_ref().map_or_else(
        || {
            let file = AuditLog::file_in(engine.root().path());
            Arc::new(AuditLog::new(file, ports.clock.clone()))
        },
        |outside| outside.audit(),
    )
}

fn serve(engine: &Engine) -> Result<clawban_mcp::Server, Trouble> {
    let root = engine.root();
    let bridge = std::env::current_exe()?.with_file_name("clawban-mcp-bridge");
    let mut profile = McpProfile::dev(root, bridge);
    if cfg!(test) {
        // Tests run side by side, and beside a dev build.
        profile = profile.on_port(0)?;
    }
    let wiring = Wiring {
        audit: Arc::new(Denials(audit_log(engine))),
        ..Wiring::default()
    };
    Ok(clawban_mcp::serve(engine, profile, wiring)?)
}

pub fn start(engine: &Engine, _config: Config) -> Server {
    let server = serve(engine);
    if !cfg!(test) {
        let root = engine.root().path().display();
        match server.as_ref().map(|s| (s.port(), s.trouble())) {
            Ok((port, None)) => {
                eprintln!("MCP server on 127.0.0.1:{port}. For the bridge: CLAWBAN_HOME='{root}'");
            }
            Ok((_, Some(why))) => eprintln!("The MCP bridge can't find this Clawban: {why}"),
            Err(why) => eprintln!("No MCP server: {why}"),
        }
    }
    Server(server)
}

#[cfg(test)]
mod tests {
    use std::io::{Read as _, Write as _};
    use std::net::TcpStream;

    use clawban_engine::demo;
    use clawban_engine::outbound::live::InstalledApp;
    use clawban_engine::ports::fakes::{FakeSecrets, Fakes};
    use clawban_engine::ports::{Outside as _, ThisMac, ThisMacParts};
    use clawban_engine::tokens::Tokens;
    use clawban_integrations::process::SystemRunner;
    use clawban_store::paths::DataRoot;
    use clawban_store::seed::Seed;

    use super::*;
    use crate::testing::demo_engine;

    fn call(port: u16, token: &str, tool: &str, context: &str) -> String {
        let body = format!(r#"{{"name":"{tool}","arguments":{{}},"context":{context}}}"#);
        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        let length = body.len();
        let head = format!(
            "POST /call HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {token}\r\nContent-Length: {length}\r\n\r\n"
        );
        stream.write_all((head + &body).as_bytes()).unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).unwrap();
        answer
    }

    #[test]
    fn it_serves_the_demos_boards_from_the_demos_folder() {
        let demo = demo_engine();
        let server = start(&demo.engine, Config { live: false });
        let port = server.0.as_ref().unwrap().port();
        assert_ne!(port, 47821);
        let file = demo.root.path().join("mcp.json");
        let config = std::fs::read(&file).unwrap();
        let config: serde_json::Value = serde_json::from_slice(&config).unwrap();
        assert_eq!(
            (&config["port"], &config["profile"]),
            (&port.into(), &"dev".into())
        );
        let bridge = config["bridge"].as_str().unwrap();
        assert!(bridge.ends_with("/clawban-mcp-bridge"), "{bridge}");
        let token = config["token"].as_str().unwrap();
        let answer = call(port, token, "clawban_list_boards", "{}");
        assert!(answer.contains("Trailhead"), "{answer}");
        server.stop();
        assert!(!file.exists());
    }

    #[test]
    fn a_denial_is_written_to_the_log() {
        let demo = demo_engine();
        let view = demo.engine.view();
        let agents = view.workspace().cards.iter().find_map(|card| {
            let agent = card.agent.as_ref().filter(|a| a.is_clawban_launched_t3())?;
            Some((card.board_id, agent.thread_id.to_string()))
        });
        let (board, thread) = agents.unwrap();
        let server = start(&demo.engine, Config { live: false });
        let running = server.0.as_ref().unwrap();
        let config = std::fs::read(demo.root.path().join("mcp.json")).unwrap();
        let config: serde_json::Value = serde_json::from_slice(&config).unwrap();
        let context = format!(r#"{{"t3ThreadId":"{thread}"}}"#);
        let token = config["token"].as_str().unwrap();
        let answer = call(running.port(), token, "clawban_delete_board", &context);
        assert!(
            answer.contains("restricted to interactive callers"),
            "{answer}"
        );
        server.stop();
        let log = std::fs::read_to_string(AuditLog::file_in(demo.root.path())).unwrap();
        let line: serde_json::Value = serde_json::from_str(log.trim()).unwrap();
        assert_eq!(line["event"], "auth_deny");
        assert_eq!(line["reason"], "interactive_only");
        assert_eq!(line["board_id"], board.to_string());
        assert!(!log.contains(token));
    }

    /// The clients are made here and asked nothing.
    fn this_mac(root: &DataRoot, fakes: &Fakes) -> ThisMac {
        let clock = fakes.clock.clone();
        let runner = Arc::new(SystemRunner::new());
        let secrets = Arc::new(FakeSecrets::default());
        let redactor = ThisMac::redactor_for(secrets.clone());
        let seed = Seed::fixed([1; 16]);
        let tokens = Tokens::open(root, seed, redactor.clone(), clock.clone()).unwrap();
        ThisMac::new(ThisMacParts {
            root: root.clone(),
            runner: runner.clone(),
            clock,
            secrets,
            tokens: Arc::new(tokens),
            redactor,
            show_rex: Arc::new(|| {}),
            shipped: Arc::new(InstalledApp::new(root.path(), runner)),
            build: "1".to_owned(),
        })
    }

    #[test]
    fn denials_go_to_the_log_rex_writes_to() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().canonicalize().unwrap();
        let mut fakes = Fakes::at(demo::NOW);
        let mac = Arc::new(this_mac(&DataRoot::new(&folder).unwrap(), &fakes));
        fakes.outside = Some(mac.clone());
        let engine = demo::empty(&folder, &fakes).unwrap();
        // The engine's own tests show that Rex holds the same one.
        assert!(Arc::ptr_eq(&audit_log(&engine), &mac.audit()));
    }
}
