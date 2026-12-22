//! The MCP server agents talk to Clawban through, on a dev build's own port and in its own folder. The shipped app's
//! profile isn't used here.

use std::sync::{Arc, Mutex, PoisonError};

use clawban_domain::board::link::DeepLink;
use clawban_domain::ids::{BoardId, RexBlockId};
use clawban_engine::engine::Engine;
use clawban_engine::services::Config;
use clawban_integrations::rex::audit::{AuditLog, Entry};
use clawban_integrations::rex::redact::Redactor;
use clawban_mcp::authz::Denial;
use clawban_mcp::profile::ProfileError;
use clawban_mcp::wiring::{Audit, Secrets, Window};
use clawban_mcp::{McpProfile, ServeError, ServerStatus, Wiring};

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

type Opener = Box<dyn Fn(DeepLink) + Send>;

/// The app's window, as far as agents have to do with it: what is on show, and something to put there.
#[derive(Default)]
pub struct AppWindow(Mutex<Seen>);

#[derive(Default)]
struct Seen {
    board: Option<BoardId>,
    opener: Option<Opener>,
    /// A link that came before the window could open any.
    waiting: Option<DeepLink>,
}

impl AppWindow {
    fn seen(&self) -> std::sync::MutexGuard<'_, Seen> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// `board` is on show from now on.
    pub fn shows(&self, board: Option<BoardId>) {
        self.seen().board = board;
    }

    /// What agents open goes to `opener` from now on, and it must not wait for the window: it is called on the server's
    /// threads.
    pub fn opens_with(&self, opener: impl Fn(DeepLink) + Send + 'static) {
        let mut seen = self.seen();
        if let Some(link) = seen.waiting.take() {
            opener(link);
        }
        seen.opener = Some(Box::new(opener));
    }
}

impl Window for AppWindow {
    fn open(&self, link: DeepLink) {
        let mut seen = self.seen();
        match &seen.opener {
            Some(open) => open(link),
            None => seen.waiting = Some(link),
        }
    }

    fn board(&self) -> Option<BoardId> {
        self.seen().board
    }
}

impl std::fmt::Debug for AppWindow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let board = self.seen().board;
        f.debug_struct("AppWindow")
            .field("board", &board)
            .finish_non_exhaustive()
    }
}

/// The server as it runs. Without one the app works, but no agent reaches it.
#[derive(Debug)]
pub struct Server {
    running: Result<clawban_mcp::Server, Trouble>,
    window: Arc<AppWindow>,
}

impl Server {
    /// Its port and how much it was used, or why it doesn't run.
    pub fn status(&self) -> Result<ServerStatus, String> {
        let server = self.running.as_ref();
        server.map(|s| s.status()).map_err(ToString::to_string)
    }

    pub fn window(&self) -> &AppWindow {
        &self.window
    }

    pub fn stop(self) {
        if let Ok(server) = self.running {
            server.stop();
        }
    }
}

struct Denials {
    log: Arc<AuditLog>,
    redactor: Arc<Redactor>,
}

impl Audit for Denials {
    fn denied(&self, denial: &Denial) {
        let who = denial.caller.who;
        let entry = Entry::new("auth_deny")
            .role(who.role())
            // It is the caller's word, and can be anything.
            .tool(&self.redactor.redact(&denial.tool))
            .reason(denial.reason.as_str());
        // A pane without a token is the caller's word too.
        let block = denial.caller.block.as_ref();
        let block = block.map(|b| RexBlockId::from(self.redactor.redact(b.as_str()).as_str()));
        let entry = entry.caller(denial.caller.agent.as_ref(), block.as_ref());
        let on = |board: BoardId| entry.clone().on(board, who.card());
        self.log
            .record(who.board().map_or_else(|| entry.clone(), on));
    }
}

/// What keeps the server's token out of logs and of what Rex shows.
struct Hidden(Arc<Redactor>);

impl Secrets for Hidden {
    fn register(&self, secret: &str) {
        self.0.register(secret);
    }

    fn unregister(&self, secret: &str) {
        self.0.unregister(secret);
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

fn serve(engine: &Engine, window: Arc<AppWindow>) -> Result<clawban_mcp::Server, Trouble> {
    let root = engine.root();
    let bridge = std::env::current_exe()?.with_file_name("clawban-mcp-bridge");
    let mut profile = McpProfile::dev(root, bridge);
    if cfg!(test) {
        // Tests run side by side, and beside a dev build.
        profile = profile.on_port(0)?;
    }
    let outside = engine.ports().outside.as_ref();
    let redactor = outside.map(|o| o.redactor()).unwrap_or_default();
    let mut wiring = Wiring {
        audit: Arc::new(Denials {
            log: audit_log(engine),
            redactor: redactor.clone(),
        }),
        secrets: Arc::new(Hidden(redactor)),
        home: std::env::home_dir(),
        window: Some(window),
        ..Wiring::default()
    };
    if let Some(tokens) = engine.tokens() {
        wiring.panes = tokens;
    }
    Ok(clawban_mcp::serve(engine, profile, wiring)?)
}

pub fn start(engine: &Engine, _config: Config) -> Server {
    let window = Arc::<AppWindow>::default();
    let server = serve(engine, window.clone());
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
    Server {
        running: server,
        window,
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read as _, Write as _};
    use std::net::TcpStream;
    use std::os::unix::fs::PermissionsExt as _;

    use clawban_engine::demo;
    use clawban_engine::outbound::live::InstalledApp;
    use clawban_engine::ports::fakes::{FakeSecrets, Fakes};
    use clawban_engine::ports::{Outside as _, ThisMac, ThisMacParts};
    use clawban_engine::tokens::Tokens;
    use clawban_integrations::process::SystemRunner;
    use clawban_integrations::rex::runtime::{PaneRole, PaneTokens as _, TokenOwner};
    use clawban_store::paths::DataRoot;
    use clawban_store::seed::Seed;

    use clawban_mcp::authz::{Caller, Reason, Who};

    use super::*;
    use crate::shell::command::Command;
    use crate::shell::route::Route;
    use crate::shell::state::Phase;
    use crate::testing::{Rig, demo_engine};

    fn ask(port: u16, token: &str, request: &str, body: &str) -> String {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        let length = body.len();
        let head = format!(
            "{request} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {token}\r\nContent-Length: {length}\r\n\r\n"
        );
        stream.write_all((head + body).as_bytes()).unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).unwrap();
        answer
    }

    fn call(port: u16, token: &str, tool: &str, context: &str) -> String {
        let body = format!(r#"{{"name":"{tool}","arguments":{{}},"context":{context}}}"#);
        ask(port, token, "POST /call", &body)
    }

    #[test]
    fn it_serves_the_demos_boards_from_the_demos_folder() {
        let demo = demo_engine();
        let server = start(&demo.engine, Config { live: false });
        let port = server.running.as_ref().unwrap().port();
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
        assert_eq!(server.status(), Ok(ServerStatus { port, calls: 1 }));
        server.stop();
        assert!(!file.exists());
    }

    #[test]
    fn a_server_that_doesnt_run_says_why() {
        let why = std::io::Error::other("no such folder");
        let status = Server {
            running: Err(Trouble::Bridge(why)),
            window: Arc::default(),
        }
        .status();
        assert_eq!(
            status,
            Err("can't tell where the app is: no such folder".to_owned())
        );
    }

    #[test]
    fn agents_open_their_card_in_the_window_and_see_which_board_is_on_show() {
        let mut rig = Rig::new();
        let config = std::fs::read(rig.app().place.root.path().join("mcp.json")).unwrap();
        let config: serde_json::Value = serde_json::from_slice(&config).unwrap();
        let port = config["port"].as_u64().unwrap().try_into().unwrap();
        let token = config["token"].as_str().unwrap().to_owned();
        let (heard, links) = std::sync::mpsc::channel();
        let Phase::Ready(session) = &rig.app().phase else {
            panic!("the demo has boards");
        };
        let window = session.services.as_ref().unwrap().window();
        window.opens_with(move |link| heard.send(link).unwrap());

        let chores = rig.board("Chores");
        rig.run(Command::OpenBoard(chores));
        let listed = call(port, &token, "clawban_list_boards", "{}");
        assert_eq!(listed.matches("selected_in_app").count(), 1, "{listed}");
        call(port, &token, "clawban_open", "{}");
        assert_eq!(links.try_recv(), Ok(DeepLink::Board(chores)));

        let view = rig.app().view().unwrap();
        let card = view.workspace().cards.iter().find(|card| {
            let agent = card.agent.as_ref();
            card.board_id != chores && agent.is_some_and(|a| a.is_clawban_launched_t3())
        });
        let card = card.unwrap();
        let thread = &card.agent.as_ref().unwrap().thread_id;
        let context = format!(r#"{{"t3ThreadId":"{thread}"}}"#);
        call(port, &token, "clawban_open", &context);
        let link = links.try_recv().unwrap();
        assert_eq!(link, DeepLink::Card(card.id));
        rig.update(|app, tx| app.open_for_agent(link, tx));
        let app = rig.app();
        assert_eq!(app.pointed_card().map(|spot| spot.card), Some(card.id));
        assert_eq!(
            (app.selected, app.card),
            (Some(card.board_id), Some(card.id))
        );
        assert_eq!(app.panel_route(), Some(Route::Card));
    }

    #[test]
    fn a_link_waits_for_the_window() {
        let window = AppWindow::default();
        let (heard, links) = std::sync::mpsc::channel();
        let link = |n| DeepLink::Board(BoardId::from_bytes([n; 16]));
        window.open(link(1));
        window.open(link(2));
        window.opens_with(move |link| heard.send(link).unwrap());
        window.open(link(3));
        assert_eq!(links.try_iter().collect::<Vec<_>>(), [link(2), link(3)]);
    }

    #[test]
    fn a_denial_names_the_pane_as_the_caller_does_without_secrets() {
        let demo = demo_engine();
        let log = Arc::new(AuditLog::new(
            AuditLog::file_in(demo.root.path()),
            demo.engine.ports().clock.clone(),
        ));
        let redactor = Arc::<Redactor>::default();
        redactor.register("a-secret-of-the-users");
        let denials = Denials { log, redactor };
        denials.denied(&Denial {
            caller: Caller {
                who: Who::User,
                agent: Some("cb_1".into()),
                block: Some("block:a-secret-of-the-users".into()),
                is_confined: false,
            },
            tool: "clawban_delete_board".to_owned(),
            reason: Reason::InteractiveOnly,
        });
        let text = std::fs::read_to_string(AuditLog::file_in(demo.root.path())).unwrap();
        let line: serde_json::Value = serde_json::from_str(text.trim()).unwrap();
        assert_eq!(line["agent_id"], "cb_1");
        assert!(line["block_id"].as_str().unwrap().starts_with("block:"));
        assert!(!text.contains("a-secret-of-the-users"), "{text}");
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
        let running = server.running.as_ref().unwrap();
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

    #[test]
    fn the_servers_token_is_kept_out_of_logs_while_it_works() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().canonicalize().unwrap();
        let mut fakes = Fakes::at(demo::NOW);
        let mac = Arc::new(this_mac(&DataRoot::new(&folder).unwrap(), &fakes));
        fakes.outside = Some(mac.clone());
        let engine = demo::empty(&folder, &fakes).unwrap();
        let server = start(&engine, Config { live: false });
        let config = std::fs::read(folder.join("mcp.json")).unwrap();
        let config: serde_json::Value = serde_json::from_slice(&config).unwrap();
        let token = config["token"].as_str().unwrap();
        let line = format!("said {token} aloud");
        assert!(!mac.redactor().redact(&line).contains(token));
        server.stop();
        assert!(mac.redactor().redact(&line).contains(token));
    }

    #[test]
    fn a_panes_token_outlives_the_app_and_one_that_never_started_does_not() {
        let demo = demo_engine();
        let root = &demo.root;
        let board = demo.engine.view().workspace().boards[0].id;
        let owner = |agent: &str| TokenOwner {
            role: PaneRole::Minion,
            board,
            card: None,
            agent: agent.into(),
        };
        let launch = |seed: u8| {
            let seed = Seed::fixed([seed; 16]);
            let clock = Fakes::at(demo::NOW).clock;
            let tokens = Tokens::open(root, seed, Arc::default(), clock).unwrap();
            let tokens = Arc::new(tokens);
            let profile = McpProfile::dev(root, "/tmp/bridge").on_port(0).unwrap();
            let wiring = Wiring {
                panes: tokens.clone(),
                ..Wiring::default()
            };
            let server = clawban_mcp::serve(&demo.engine, profile, wiring).unwrap();
            (tokens, server)
        };
        let health = |server: &clawban_mcp::Server, token: &str| {
            let answer = ask(server.port(), token, "GET /health", "");
            answer.split(' ').nth(1).unwrap().to_owned()
        };

        let (tokens, server) = launch(1);
        let [runs, waits] = ["cb_runs", "cb_waits"].map(|agent| tokens.issue(&owner(agent)));
        let (runs, waits) = (runs.unwrap(), waits.unwrap());
        for file in [&runs, &root.path().join("tokens/registry.json")] {
            let mode = std::fs::metadata(file).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600, "{file:?}");
        }
        let running = std::fs::read_to_string(&runs).unwrap();
        let waiting = std::fs::read_to_string(&waits).unwrap();
        assert_eq!(health(&server, &running), "503");
        tokens
            .activate(&"cb_runs".into(), &"block:1".into())
            .unwrap();
        assert_eq!(health(&server, &running), "200");
        assert_eq!(health(&server, &waiting), "503");
        server.stop();

        let (_tokens, server) = launch(2);
        assert_eq!(health(&server, &running), "200");
        assert_eq!(health(&server, &waiting), "401");
        assert!(!waits.exists());
        server.stop();
    }
}
