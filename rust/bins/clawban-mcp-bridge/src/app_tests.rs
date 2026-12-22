use std::cell::{Cell, RefCell};
use std::io::{Read as _, Write as _};
use std::net::{Ipv4Addr, TcpListener};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};

use serde_json::json;

use super::*;
use crate::config::{Build, Env};
use crate::rpc::{Bridge, context};

/// An app that gives these answers, one for each request.
struct FakeApp {
    port: u16,
    heard: Receiver<String>,
}

const OK: &str = r#"{"ok":true}"#;

fn app(answers: &[(u16, &str)]) -> FakeApp {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let (tell, heard) = channel();
    let answers: Vec<_> = answers.iter().map(|(s, b)| (*s, (*b).to_owned())).collect();
    std::thread::spawn(move || {
        for (status, body) in answers {
            let (mut stream, _) = listener.accept().unwrap();
            let mut bytes = Vec::new();
            let mut chunk = [0; 4096];
            let request = loop {
                let count = stream.read(&mut chunk).unwrap();
                bytes.extend_from_slice(&chunk[..count]);
                let text = String::from_utf8_lossy(&bytes).into_owned();
                if count == 0 || is_whole(&text) {
                    break text;
                }
            };
            let _ = tell.send(request);
            // 0 hangs up without a word.
            if status != 0 {
                let length = body.len();
                let head = format!(
                    "HTTP/1.1 {status} X\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n"
                );
                stream.write_all((head + &body).as_bytes()).unwrap();
            }
        }
    });
    FakeApp { port, heard }
}

fn is_whole(request: &str) -> bool {
    let Some((head, body)) = request.split_once("\r\n\r\n") else {
        return false;
    };
    let lines = head.lines().map(str::to_lowercase);
    let mut length = lines.filter_map(|l| l.strip_prefix("content-length: ")?.parse().ok());
    body.len() >= length.next().unwrap_or(0)
}

/// Writes down how long it was told to wait, and does something the first time.
#[derive(Default)]
struct Waits {
    all: RefCell<Vec<u128>>,
    first: RefCell<Option<Box<dyn FnOnce()>>>,
}

impl Pause for Waits {
    fn pause(&self, time: Duration) {
        self.all.borrow_mut().push(time.as_millis());
        if let Some(first) = self.first.borrow_mut().take() {
            first();
        }
    }
}

#[derive(Default)]
struct Launches(Cell<usize>);

impl Launcher for Launches {
    fn launch(&self) -> Result<(), LaunchError> {
        self.0.set(self.0.get() + 1);
        Ok(())
    }
}

struct Place {
    dir: tempfile::TempDir,
    env: Env,
    waits: Waits,
    launches: Launches,
}

fn place(config: &str) -> Place {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("mcp.json"), config).unwrap();
    let env = Env {
        root: Some(dir.path().to_owned()),
        thread: Some("t-1".into()),
        block: Some(String::new()),
        ..Env::default()
    };
    Place {
        dir,
        env,
        waits: Waits::default(),
        launches: Launches::default(),
    }
}

fn config(port: u16, token: &str) -> String {
    json!({"port": port, "token": token}).to_string()
}

impl Place {
    fn file(&self) -> PathBuf {
        self.dir.path().join("mcp.json")
    }

    fn scoped(mut self) -> Self {
        let file = self.dir.path().join("own");
        std::fs::write(&file, "own").unwrap();
        self.env.token_file = Some(file);
        self
    }

    fn bridge(&self) -> Bridge<'_> {
        let finder = Finder::new(Build::Dev, &self.env).unwrap();
        Bridge {
            app: App::new(finder, &self.launches, &self.waits),
            context: context(&self.env),
        }
    }
}

fn list(bridge: &mut Bridge<'_>) -> Value {
    bridge
        .answers(br#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#)
        .remove(0)
}

const CALL_X: &[u8] =
    br#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"x","arguments":{"a":1}}}"#;

fn call_text(bridge: &mut Bridge<'_>) -> (bool, String) {
    let answer = bridge.answers(CALL_X).remove(0);
    let result = &answer["result"];
    (
        result["isError"] == true,
        result["content"][0]["text"].as_str().unwrap().to_owned(),
    )
}

const DONE: &str = r#"{"content":[{"type":"text","text":"done"}],"isError":false}"#;
const TOOLS: &str = r#"{"tools":[{"name":"x"}]}"#;

#[test]
fn it_speaks_json_rpc() {
    let place = place("");
    let mut bridge = place.bridge();
    let mut ask = |line: &str| bridge.answers(line.as_bytes());
    let hello =
        ask(r#"{"id":"a","method":"initialize","params":{"protocolVersion":"2024-11-05"}}"#);
    assert_eq!(hello[0]["id"], "a");
    let hello = &hello[0]["result"];
    assert_eq!(hello["protocolVersion"], "2024-11-05");
    assert_eq!(
        hello["serverInfo"],
        json!({"name": "clawban", "version": "0.1.0"})
    );
    assert!(
        hello["instructions"]
            .as_str()
            .unwrap()
            .starts_with("Clawban is the user's kanban app.")
    );
    assert_eq!(
        ask(r#"{"id":1,"method":"initialize"}"#)[0]["result"]["protocolVersion"],
        "2025-06-18"
    );
    assert_eq!(
        ask(r#" {"id":1,"method":"ping"} "#),
        [json!({"jsonrpc": "2.0", "id": 1, "result": {}})]
    );
    let nothing: [Value; 0] = [];
    for quiet in [
        "",
        "\n",
        r#"{"method":"notifications/initialized"}"#,
        r#"{"id":null,"method":"ping"}"#,
        "[]",
    ] {
        assert_eq!(ask(quiet), nothing, "{quiet}");
    }
    let batch = ask(r#"[{"id":1,"method":"ping"},{"method":"x"},{"id":2,"method":"ping"}]"#);
    assert_eq!(batch.len(), 2);
    for (line, code) in [
        ("{", -32700),
        ("5", -32600),
        ("[1]", -32600),
        (r#"{"id":1,"method":"nope"}"#, -32601),
        (r#"{"id":1,"method":"tools/call","params":{}}"#, -32602),
    ] {
        assert_eq!(ask(line)[0]["error"]["code"], code, "{line}");
    }
    assert_eq!(bridge.answers(b"\xff\xfe")[0]["error"]["code"], -32700);
}

#[test]
fn a_list_and_a_call_reach_the_app() {
    let app = app(&[(200, OK), (200, TOOLS), (200, DONE)]);
    let place = place(&config(app.port, "main"));
    let mut bridge = place.bridge();
    assert_eq!(
        list(&mut bridge)["result"],
        json!({"tools": [{"name": "x"}]})
    );
    assert_eq!(call_text(&mut bridge), (false, "done".into()));
    let heard: Vec<String> = app.heard.iter().collect();
    assert!(heard[0].starts_with("GET /health ") && heard[1].starts_with("GET /tools "));
    assert!(
        heard
            .iter()
            .all(|r| r.to_lowercase().contains("authorization: bearer main"))
    );
    let (head, body) = heard[2].split_once("\r\n\r\n").unwrap();
    assert!(head.starts_with("POST /call "));
    // An empty REX_BLOCK isn't passed on.
    let body: Value = serde_json::from_str(body).unwrap();
    assert_eq!(
        body,
        json!({"name": "x", "arguments": {"a": 1}, "context": {"t3ThreadId": "t-1"}})
    );
}

#[test]
fn an_app_that_restarted_is_found_again() {
    let old = app(&[(200, OK), (200, TOOLS), (401, "{}")]);
    let place = place(&config(old.port, "old"));
    let mut bridge = place.bridge();
    list(&mut bridge);
    let new = app(&[(200, OK), (200, DONE)]);
    std::fs::write(place.file(), config(new.port, "new")).unwrap();
    assert_eq!(call_text(&mut bridge), (false, "done".into()));
    assert!(
        new.heard
            .iter()
            .all(|r| r.to_lowercase().contains("bearer new"))
    );

    // And one that is gone altogether.
    let next = app(&[(200, OK), (200, TOOLS)]);
    std::fs::write(place.file(), config(next.port, "next")).unwrap();
    assert!(list(&mut bridge)["error"].is_null());
}

#[test]
fn a_call_that_may_have_been_done_isnt_sent_twice() {
    let app = app(&[(200, OK), (0, ""), (200, OK), (200, DONE)]);
    let place = place(&config(app.port, "main"));
    let (is_error, said) = call_text(&mut place.bridge());
    assert!(is_error && said.contains("may have been done"), "{said}");
    assert_eq!(app.heard.try_iter().count(), 2);
}

#[test]
fn a_token_of_its_own_never_gives_way_to_the_main_one() {
    let app = app(&[
        (200, OK),
        (200, TOOLS),
        (401, r#"{"error":"no"}"#),
        (200, OK),
        (200, TOOLS),
    ]);
    let place = place(&config(app.port, "main")).scoped();
    let mut bridge = place.bridge();
    list(&mut bridge);
    let said = list(&mut bridge)["error"]["message"].clone();
    assert_eq!(said, "Clawban returned HTTP 401: no");
    // At the first contact too.
    let app2 = self::app(&[(401, "{}"), (200, OK)]);
    std::fs::write(place.file(), config(app2.port, "main")).unwrap();
    let said = list(&mut place.bridge())["error"]["message"].clone();
    assert_eq!(
        said,
        "Clawban returned HTTP 401: Scoped Clawban token was rejected; refusing fallback to mcp.json."
    );
    let heard: Vec<String> = app.heard.try_iter().chain(app2.heard.try_iter()).collect();
    assert_eq!(heard.len(), 4);
    assert!(
        heard
            .iter()
            .all(|r| r.to_lowercase().contains("bearer own\r\n"))
    );

    // Without its file, the app isn't even asked.
    std::fs::remove_file(place.dir.path().join("own")).unwrap();
    let said = list(&mut place.bridge())["error"]["message"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(said.contains("refusing fallback to mcp.json"), "{said}");
    assert_eq!(app2.heard.try_iter().count(), 0);
}

#[test]
fn a_token_that_isnt_ready_is_waited_for() {
    let not_yet = (503, r#"{"error":"pending"}"#);
    let app = app(&[not_yet, not_yet, (200, OK), not_yet, (200, TOOLS)]);
    let place = place(&config(app.port, "main")).scoped();
    assert!(list(&mut place.bridge())["error"].is_null());
    assert_eq!(*place.waits.all.borrow(), [150, 200, 150]);

    let never = self::app(&[not_yet; 7]);
    let place = self::place(&config(never.port, "main")).scoped();
    let said = list(&mut place.bridge())["error"]["message"].clone();
    assert_eq!(
        said,
        "Clawban returned HTTP 503: Scoped agent token stayed pending after bounded retry."
    );
    assert_eq!(*place.waits.all.borrow(), [150, 200, 250, 300, 400, 500]);
}

#[test]
fn only_the_shipped_app_is_launched() {
    for file in [
        "",
        r#"{"profile":"dev"}"#,
        r#"{"port":1,"token":"t","profile":"dev"}"#,
    ] {
        let place = place(file);
        let (is_error, said) = call_text(&mut place.bridge());
        assert!(
            is_error && said.starts_with("Clawban isn't running"),
            "{said}"
        );
        assert_eq!(
            (place.launches.0.get(), place.waits.all.borrow().len()),
            (0, 0)
        );
    }

    let place = place(r#"{"profile":"release"}"#);
    let app = app(&[(200, OK), (200, TOOLS)]);
    let (file, text) = (place.file(), config(app.port, "main"));
    *place.waits.first.borrow_mut() = Some(Box::new(move || std::fs::write(file, text).unwrap()));
    assert!(list(&mut place.bridge())["error"].is_null());
    assert_eq!(
        (place.launches.0.get(), place.waits.all.borrow().len()),
        (1, 1)
    );

    let place = self::place(r#"{"profile":"release"}"#);
    let said = list(&mut place.bridge())["error"]["message"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(said.contains("within 12 s"), "{said}");
    assert_eq!(place.waits.all.borrow().iter().sum::<u128>(), 12_000);
}

#[test]
fn the_real_launcher_asks_the_user_instead() {
    let place = place(r#"{"profile":"release"}"#);
    let finder = Finder::new(Build::Dev, &place.env).unwrap();
    let mut app = App::new(finder, &AskTheUser, &place.waits);
    let answer = app.ask(Request::Get("/tools", LIST));
    assert_eq!(answer, Err(AppError::Launch(LaunchError)));
}
