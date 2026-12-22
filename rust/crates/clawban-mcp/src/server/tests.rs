use std::io::{Read, Write};
use std::sync::PoisonError;
use std::time::{Instant, SystemTime};

use clawban_domain::time::SystemClock;
use clawban_engine::for_mcp::{DataRoot, PaneRole};
use clawban_engine::tokens;
use serde_json::{Value, json};

use super::*;
use crate::auth::{PaneCaller, PaneKeys};
use crate::testing::{Rig, in_rex, token};
use crate::wiring::Wiring;

/// A clock that stands still, and jumps when told to.
struct Jumping {
    start: Instant,
    by: Mutex<Duration>,
}

impl Jumping {
    fn new() -> Self {
        Self {
            start: SystemClock.instant(),
            by: Mutex::default(),
        }
    }

    fn jump(&self, by: Duration) {
        *self.by.lock().unwrap_or_else(PoisonError::into_inner) += by;
    }
}

impl Clock for Jumping {
    fn now(&self) -> SystemTime {
        SystemClock.now()
    }

    fn instant(&self) -> Instant {
        self.start + *self.by.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Knows two panes' tokens: "card-token" and "soon".
struct Panes(PaneCaller);

impl PaneKeys for Panes {
    fn whose(&self, token: &str) -> tokens::Bearer {
        let PaneCaller { owner, block } = self.0.clone();
        match token {
            "card-token" => tokens::Bearer::Pane { owner, block },
            "soon" => tokens::Bearer::NotYet,
            _ => tokens::Bearer::Nobody,
        }
    }
}

struct Live {
    server: Server,
    clock: Arc<Jumping>,
    rig: Rig,
}

fn live(connections: usize) -> Live {
    let rig = Rig::new();
    let board = rig.board("Alpha");
    rig.captain(board, in_rex("captain"));
    let card = rig.card(board, "Card", "Notes from outside");
    let wiring = Wiring {
        panes: Arc::new(Panes(token(PaneRole::Card, board, Some(card), "card"))),
        audit: rig.log.clone(),
        ..Wiring::default()
    };
    let profile = McpProfile::dev(rig.engine.root(), "/tmp/bridge");
    let limits = Limits {
        connections,
        ..Limits::default()
    };
    let clock = Arc::new(Jumping::new());
    let router = Router::new(rig.engine.clone(), wiring);
    let profile = profile.on_port(0).unwrap();
    let server = Server::start(router, profile, limits, clock.clone()).unwrap();
    assert!(server.trouble().is_none());
    Live { server, clock, rig }
}

impl Live {
    fn connect(&self) -> TcpStream {
        TcpStream::connect((Ipv4Addr::LOCALHOST, self.server.port())).unwrap()
    }

    /// Everything the server answers.
    fn raw(&self, request: &str) -> String {
        let mut stream = self.connect();
        stream.write_all(request.as_bytes()).unwrap();
        answer(&mut stream)
    }

    fn token(&self) -> String {
        self.config().token.unwrap()
    }

    fn config(&self) -> Config {
        let file = std::fs::read(self.server.shared.profile.config_file()).unwrap();
        serde_json::from_slice(&file).unwrap()
    }

    fn host(&self) -> String {
        format!("Host: 127.0.0.1:{}", self.server.port())
    }

    fn get(&self, path: &str, token: &str) -> String {
        let host = self.host();
        self.raw(&format!(
            "GET {path} HTTP/1.1\r\n{host}\r\nAuthorization: Bearer {token}\r\n\r\n"
        ))
    }

    fn post(&self, token: &str, body: &Value) -> String {
        let (host, body) = (self.host(), body.to_string());
        let length = body.len();
        self.raw(&format!(
            "POST /call HTTP/1.1\r\n{host}\r\nAuthorization: Bearer {token}\r\nContent-Length: {length}\r\n\r\n{body}"
        ))
    }
}

fn answer(stream: &mut TcpStream) -> String {
    let mut out = Vec::new();
    // A server that closes over unread bytes resets the connection. What came before still counts.
    let _ = stream.read_to_end(&mut out);
    String::from_utf8(out).unwrap()
}

#[track_caller]
fn assert_status(answer: &str, status: &str) {
    assert!(
        answer.starts_with(&format!("HTTP/1.1 {status}\r\n")),
        "{answer}"
    );
}

fn body(answer: &str) -> Value {
    serde_json::from_str(answer.split_once("\r\n\r\n").unwrap().1).unwrap()
}

#[test]
fn only_a_well_formed_local_request_with_a_token_gets_in() {
    let live = live(64);
    let (host, token) = (live.host(), live.token());
    let auth = format!("Authorization: Bearer {token}");
    let port = live.server.port();
    assert_status(&live.get("/health", &token), "200 OK");
    let cases = [
        (format!("{host}\r\nContent-Length: -1"), "400 Bad Request"),
        (
            format!("{host}\r\nContent-Length: 2\r\nContent-Length: 2"),
            "400 Bad Request",
        ),
        (
            format!("{host}\r\nTransfer-Encoding: chunked"),
            "400 Bad Request",
        ),
        (
            format!("{host}\r\nContent-Length: 9000000"),
            "413 Payload Too Large",
        ),
        (
            format!("{host}\r\nX: {}", "a".repeat(70_000)),
            "400 Bad Request",
        ),
        (
            format!("Host: evil.example:{port}\r\n{host}\r\n{auth}"),
            "400 Bad Request",
        ),
        (
            format!("Host: evil.example:{port}\r\n{auth}"),
            "403 Forbidden",
        ),
        (
            format!("Host: 192.168.1.2:{port}\r\n{auth}"),
            "403 Forbidden",
        ),
        (auth.clone(), "403 Forbidden"),
        (
            format!("{host}\r\nOrigin: https://evil.example\r\nOrigin:\r\n{auth}"),
            "403 Forbidden",
        ),
        (
            format!("{host}\r\nOrigin: http://127.0.0.1:{port}\r\n{auth}"),
            "403 Forbidden",
        ),
        (
            format!("{host}\r\nAuthorization: Bearer wrong"),
            "401 Unauthorized",
        ),
        (
            format!("{host}\r\nAuthorization: Basic {token}"),
            "401 Unauthorized",
        ),
        (host, "401 Unauthorized"),
    ];
    for (headers, status) in cases {
        let answer = live.raw(&format!("GET /health HTTP/1.1\r\n{headers}\r\n\r\n"));
        assert_status(&answer, status);
        assert!(!answer.contains(&token), "{answer}");
    }
}

#[test]
fn it_answers_its_three_endpoints() {
    let live = live(64);
    let token = live.token();
    let health = body(&live.get("/health", &token));
    assert_eq!(health, json!({"ok": true, "pid": std::process::id()}));
    let tools = body(&live.get("/tools?x=1", &token));
    assert_eq!(tools["tools"].as_array().unwrap().len(), 55);
    let call = live.post(
        &token,
        &json!({"name": "clawban_get_board", "arguments": {"board": "alpha"}}),
    );
    assert_status(&call, "200 OK");
    let text = body(&call)["content"][0]["text"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(
        text.contains("Board \"Alpha\"") && text.contains("<untrusted-data-"),
        "{text}"
    );
    assert_status(&live.post(&token, &json!([])), "400 Bad Request");
    assert_status(&live.get("/call", &token), "404 Not Found");
}

#[test]
fn a_panes_token_opens_only_its_panes_part() {
    let live = live(64);
    assert_status(&live.get("/health", "card-token"), "200 OK");
    assert_status(&live.get("/health", "soon"), "503 Service Unavailable");
    let call = |tool: &str, context: Value| {
        let answer = live.post(
            "card-token",
            &json!({"name": tool, "arguments": {}, "context": context}),
        );
        let body = body(&answer);
        (
            body["isError"] == true,
            body["content"][0]["text"].as_str().unwrap().to_owned(),
        )
    };
    let here = || json!({"rexBlockId": "card"});
    assert!(!call("clawban_get_board", here()).0);
    let (is_error, said) = call("clawban_delete_board", here());
    assert!(
        is_error && said.contains("restricted to interactive callers"),
        "{said}"
    );
    assert!(call("clawban_list_boards", here()).0);
    // Leaving out the pane, or naming the captain's, gives nothing.
    for context in [
        json!({}),
        json!({"rexBlockId": "captain"}),
        json!({"t3ThreadId": "x"}),
    ] {
        let (is_error, said) = call("clawban_get_board", context);
        assert!(is_error && said.contains("REX_BLOCK"), "{said}");
    }
    assert_eq!(live.rig.log.take().len(), 5);
}

#[test]
fn one_connection_too_many_is_told_so_at_once() {
    let live = live(2);
    let half = b"GET /health HTTP/1.1\r\n";
    let held: Vec<TcpStream> = (0..2)
        .map(|_| {
            let mut stream = live.connect();
            stream.write_all(half).unwrap();
            stream
        })
        .collect();
    while live.server.shared.lock().open.len() < 2 {
        std::thread::yield_now();
    }
    assert_status(
        &live.get("/health", &live.token()),
        "503 Service Unavailable",
    );
    drop(held);
    while !live.server.shared.lock().open.is_empty() {
        std::thread::yield_now();
    }
    assert_status(&live.get("/health", &live.token()), "200 OK");
}

#[test]
fn a_request_that_stands_still_is_dropped() {
    let live = live(64);
    let mut stream = live.connect();
    stream.write_all(b"GET /health HTTP/1.1\r\n").unwrap();
    while live.server.shared.lock().open.is_empty() {
        std::thread::yield_now();
    }
    // The server may not have read the first bytes yet, and reading them starts the wait anew.
    let ended = std::thread::spawn(move || answer(&mut stream));
    while !ended.is_finished() {
        live.clock.jump(Duration::from_secs(16));
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(ended.join().unwrap(), "");
}

#[test]
fn a_request_in_pieces_is_read() {
    let live = live(64);
    let request = format!(
        "GET /health HTTP/1.1\r\n{}\r\nAuthorization: Bearer {}\r\n\r\n",
        live.host(),
        live.token()
    );
    let mut stream = live.connect();
    for piece in request.as_bytes().chunks(40) {
        stream.write_all(piece).unwrap();
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_status(&answer(&mut stream), "200 OK");
}

#[test]
fn stopping_takes_the_config_away_and_frees_the_port() {
    let live = live(64);
    let port = live.server.port();
    let config = live.config();
    assert_eq!(
        (config.port, config.pid),
        (Some(port), Some(std::process::id()))
    );
    let file = live.server.shared.profile.config_file();
    let idle = live.connect();
    live.server.stop();
    assert!(!file.exists());
    assert!(TcpStream::connect((Ipv4Addr::LOCALHOST, port)).is_err());
    drop(idle);
}

#[test]
fn every_launch_has_a_token_of_its_own() {
    let live = live(64);
    let old = live.token();
    let profile = live.server.shared.profile.clone();
    let router = Router::new(live.rig.engine.clone(), Wiring::default());
    live.server.stop();
    let next = Server::start(router, profile, Limits::default(), live.clock).unwrap();
    let file = std::fs::read(next.shared.profile.config_file()).unwrap();
    let config: Config = serde_json::from_slice(&file).unwrap();
    assert_ne!(config.token.unwrap(), old);
}

#[test]
fn a_dev_server_whose_port_is_taken_goes_elsewhere_and_never_to_the_shipped_apps() {
    let taken = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = taken.local_addr().unwrap().port();
    let dir = tempfile::tempdir().unwrap();
    let profile = McpProfile::dev(&DataRoot::new(dir.path()).unwrap(), "/tmp/bridge");
    let (_listener, got) = listen(&profile.on_port(port).unwrap()).unwrap();
    assert!(got != port && got != 47821);
}

#[test]
fn it_counts_the_tool_calls() {
    let live = live(8);
    let status = |calls| ServerStatus {
        port: live.server.port(),
        calls,
    };
    live.get("/health", &live.token());
    assert_eq!(live.server.status(), status(0));
    live.post(&live.token(), &json!({"name": "clawban_list_boards"}));
    live.post(&live.token(), &json!({"name": "clawban_nope"}));
    live.post("wrong", &json!({"name": "clawban_list_boards"}));
    assert_eq!(live.server.status(), status(2));
}
