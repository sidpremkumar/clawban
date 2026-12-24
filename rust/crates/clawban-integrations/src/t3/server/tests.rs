use std::sync::Mutex;

use serde_json::{Value, json};

use super::*;
use crate::http::fake::FakeHttp;
use crate::process::{FakeRunner, Output};
use crate::t3::command::{Answer, ProviderSessionId, RunId};
use crate::t3::fixture::{TestClock, TestHome, id};
use crate::t3::models::{OptionSelection, OptionValue};
use crate::t3::ws::fake::{FakeServer, TOKEN};
use clawban_domain::board::workspace::ThreadModel;

#[derive(Default)]
struct Tokens(Mutex<Option<String>>);

impl TokenStore for Tokens {
    fn load(&self) -> Option<Redacted<String>> {
        self.0.lock().unwrap().clone().map(Redacted::new)
    }

    fn save(&self, token: &Redacted<String>) -> Result<(), String> {
        *self.0.lock().unwrap() = Some(token.expose().clone());
        Ok(())
    }
}

/// The server's client for `home`, with a token unless `token` is false. Its CLI answers every call with the token.
fn client(home: &TestHome, token: bool) -> (Server, Arc<FakeRunner>) {
    let said = Output {
        status: Some(0),
        stdout: TOKEN.into(),
        stderr: Vec::new(),
    };
    let runner = Arc::new(FakeRunner::always(Ok(said)));
    let clock = TestClock::sample();
    let server = Server {
        paths: home.paths(),
        http: FakeHttp::always(200, "{}"),
        tokens: Arc::new(Tokens(Mutex::new(token.then(|| TOKEN.to_owned())))),
        database: Arc::new(home.database()),
        cli: Cli::new(Arc::clone(&runner) as _),
        clock,
        pause: Arc::new(|_| {}),
    };
    (server, runner)
}

fn runs_at(home: &TestHome, server: &FakeServer) {
    let runtime = json!({"host": "0.0.0.0", "port": server.port()});
    home.write("userdata/server-runtime.json", &runtime.to_string());
}

/// The commands among `frames`, without the ids T3 knows them by.
fn commands(frames: Vec<Value>) -> Vec<Value> {
    let command = |frame: Value| {
        let mut payload = frame["payload"].clone();
        let id = payload.as_object_mut().unwrap().remove("commandId");
        assert_eq!(id.unwrap().as_str().unwrap().len(), 36);
        payload
    };
    let dispatched = |frame: &Value| frame["tag"] == "orchestration.dispatchCommand";
    frames.into_iter().filter(dispatched).map(command).collect()
}

fn sent(command: &Command) -> Value {
    serde_json::to_value(command).unwrap()
}

#[test]
fn a_message_sent_now_steers_the_running_turn() {
    let command = Command::send_now(id("th-1"), "m1".to_owned(), "Stop".to_owned());
    let expected = json!({
        "type": "message.dispatch", "threadId": "th-1", "messageId": "m1", "text": "Stop", "attachments": [],
        "createdBy": "agent", "creationSource": "mcp", "deliveryIntent": "steer",
        "dispatchMode": {"type": "queue_after_active"},
    });
    assert_eq!(sent(&command), expected);
}

#[test]
fn settle_and_unsettle_commands() {
    let settle = sent(&Command::settle(id("th-1"), true));
    assert_eq!(settle, json!({"type": "thread.settle", "threadId": "th-1"}));
    let unsettle = sent(&Command::settle(id("th-1"), false));
    let expected = json!({"type": "thread.unsettle", "threadId": "th-1", "reason": "user"});
    assert_eq!(unsettle, expected);
}

#[test]
fn title_commands() {
    let title = "[🦞 Work] Fix it";
    let set = Command::SetTitle {
        thread: id("th-1"),
        title: title.to_owned(),
    };
    let expected = json!({"type": "thread.metadata.update", "threadId": "th-1", "title": title});
    assert_eq!(sent(&set), expected);
    let regenerate = sent(&Command::regenerate_title(id("th-1")));
    let expected =
        json!({"type": "thread.metadata.update", "threadId": "th-1", "regenerateTitle": true});
    assert_eq!(regenerate, expected);
}

#[test]
fn a_model_from_another_provider_is_a_switch() {
    let selection = |provider: &str, model: &str| {
        ModelSelection::from(ThreadModel {
            provider: provider.to_owned(),
            model: model.to_owned(),
        })
    };
    let mut same = selection("antigravity", "gemini-4-neon");
    same.options.push(OptionSelection {
        id: "thought_level".to_owned(),
        value: OptionValue::Choice("xhigh".to_owned()),
    });
    let same = sent(&Command::set_model(id("th-1"), same, Some("antigravity")));
    let expected = json!({"type": "thread.model-selection.set", "threadId": "th-1", "modelSelection": {
        "instanceId": "antigravity", "model": "gemini-4-neon", "options": [{"id": "thought_level", "value": "xhigh"}]}});
    assert_eq!(same, expected);
    let other = selection("claudeAgent", "claude-opus-5-5");
    let other = sent(&Command::set_model(id("th-1"), other, Some("antigravity")));
    let expected = json!({"type": "provider.switch", "threadId": "th-1", "modelSelection": {
        "instanceId": "claudeAgent", "model": "claude-opus-5-5"}});
    assert_eq!(other, expected);
}

#[test]
fn answer_and_decision_commands() {
    let one = Answer::One("A".to_owned());
    let many = Answer::Many(vec!["B".to_owned()]);
    let answer = Command::Answer {
        thread: id("th"),
        request: RequestId::new("req-1"),
        answers: Answers::from([("q1".to_owned(), one), ("q2".to_owned(), many)]),
    };
    let expected = json!({"type": "runtime-request.respond", "threadId": "th", "requestId": "req-1",
                          "answers": {"q1": "A", "q2": ["B"]}});
    assert_eq!(sent(&answer), expected);
    let decide = |decision: &str, feedback: Option<&str>| {
        sent(&Command::Decide {
            thread: id("t-1"),
            request: RequestId::new("r-1"),
            decision: decision.to_owned(),
            feedback: feedback.map(str::to_owned),
        })
    };
    let expected = json!({"type": "runtime-request.respond", "threadId": "t-1", "requestId": "r-1",
                          "decision": "decline", "feedback": "use make"});
    assert_eq!(decide("decline", Some("use make")), expected);
    assert_eq!(decide("accept", None).get("feedback"), None);
}

#[test]
fn a_command_gets_an_id_and_a_frame() {
    let home = TestHome::new();
    let t3 = FakeServer::accepting(1);
    runs_at(&home, &t3);
    let (server, _) = client(&home, true);
    server.set_title(&id("t"), "New name").unwrap();
    let frames = t3.finish();
    assert_eq!(
        (&frames[0]["_tag"], &frames[0]["id"]),
        (&json!("Request"), &json!("1"))
    );
    assert_eq!(frames[0]["headers"], json!([]));
    let expected = json!({"type": "thread.metadata.update", "threadId": "t", "title": "New name"});
    assert_eq!(commands(frames), [expected]);
}

#[test]
fn clawban_only_talks_to_this_mac() {
    let lan = r#"{"host":"0.0.0.0","port":3773,"origin":"http://192.168.1.5:3773"}"#;
    assert_eq!(port(lan), Some(3773), "the host is never used");
    assert_eq!(port(r#"{"origin":"http://127.0.0.1:4000"}"#), Some(4000));
    for unknown in ["", "{}", r#"{"port":70000}"#] {
        assert_eq!(port(unknown), None);
    }
    let home = TestHome::new();
    home.write("userdata/server-runtime.json", lan);
    let (mut server, _) = client(&home, true);
    let http = FakeHttp::always(200, "{}");
    server.http = Arc::clone(&http) as _;
    server.check();
    let request = &http.requests()[0];
    assert_eq!(
        request.url.as_str(),
        "http://127.0.0.1:3773/api/auth/session"
    );
    let token = format!("Bearer {TOKEN}");
    assert_eq!(request.sent_header("Authorization"), Some(token.as_str()));
}

#[test]
fn the_connection_as_the_session_describes_it() {
    let read = |json: &str| Connection::from_session(json.as_bytes());
    let full = r#"{"authenticated":true,"scopes":["orchestration:read","orchestration:operate"]}"#;
    assert_eq!(read(full), Connection::Connected);
    assert_eq!(
        read(r#"{"authenticated":false}"#),
        Connection::TokenRejected
    );
    let read_only = read(r#"{"authenticated":true,"scopes":["orchestration:read"]}"#);
    assert_eq!(read_only, Connection::ReadOnly);
    assert_eq!(read_only.label(), "Token can't operate threads");
    assert_eq!(read("<html>"), Connection::UnexpectedAnswer);

    let home = TestHome::new();
    assert_eq!(client(&home, false).0.check(), Connection::NotConnected);
    assert_eq!(client(&home, true).0.check(), Connection::NotRunning);
}

#[test]
fn an_error_never_echoes_the_secret() {
    let secret = Redacted::new("s3cr3t".to_owned());
    let refused = |text: &str| ServerError::from(WsError::Refused(text.to_owned()));
    let clean = |text: &str| refused(text).without(Some(&secret)).to_string();
    assert_eq!(clean("bad token s3cr3t here"), "bad token ••• here");
    assert_eq!(
        clean("This secret was already answered."),
        "This secret was already answered."
    );
    assert_eq!(refused("x").without(None), refused("x"));

    let home = TestHome::new();
    let t3 = FakeServer::start(vec![Box::new(|client| {
        client.refuse("bad token s3cr3t here")
    })]);
    runs_at(&home, &t3);
    let (server, _) = client(&home, true);
    let error = Responder::secret(&server, &id("t"), &"item".into(), Some(&secret)).unwrap_err();
    assert_eq!(error.to_string(), "bad token ••• here");
}

#[test]
fn a_secret_goes_to_its_own_method() {
    let home = TestHome::new();
    let t3 = FakeServer::accepting(2);
    runs_at(&home, &t3);
    let (server, _) = client(&home, true);
    let secret = Redacted::new("s3cr3t".to_owned());
    let answer = |secret| Responder::secret(&server, &id("t-1"), &"item".into(), secret).unwrap();
    answer(Some(&secret));
    answer(None);
    let frames = t3.finish();
    assert_eq!(frames[0]["tag"], "secrets.answerRequest");
    let expected = json!({"threadId": "t-1", "turnItemId": "item", "answer": {"type": "save", "secret": "s3cr3t"}});
    assert_eq!(frames[0]["payload"], expected);
    assert_eq!(frames[1]["payload"]["answer"], json!({"type": "decline"}));
}

#[test]
fn answering_connects_first_and_other_changes_do_not() {
    let home = TestHome::new();
    let t3 = FakeServer::accepting(1);
    runs_at(&home, &t3);
    let (server, runner) = client(&home, false);
    let not_connected = server.set_title(&id("t"), "x").unwrap_err();
    assert_eq!(
        not_connected.to_string(),
        "Clawban isn't connected to T3. Connect it in Settings → T3 Code."
    );
    assert!(runner.calls().is_empty());
    let request = RequestId::new("r");
    server.decide(&id("t"), &request, "accept", None).unwrap();
    assert_eq!(runner.calls().len(), 1, "it asked the CLI for a token");
    assert_eq!(server.tokens.load().unwrap().expose(), TOKEN);
    assert_eq!(commands(t3.finish()).len(), 1);
}

#[test]
fn a_running_thread_is_not_settled() {
    let home = TestHome::new();
    home.thread("busy", json!({}));
    home.run("busy", 1, "running", json!({}));
    home.thread("done", json!({}));
    home.run("done", 1, "completed", json!({}));
    let t3 = FakeServer::accepting(2);
    runs_at(&home, &t3);
    let (server, _) = client(&home, true);
    let busy = server.set_settled(&id("busy"), true).unwrap_err();
    assert_eq!(
        busy.to_string(),
        "T3 thread busy is still running. Settle it once the agent has finished."
    );
    server.set_settled(&id("done"), true).unwrap();
    server.set_settled(&id("busy"), false).unwrap();
    let kinds: Vec<_> = commands(t3.finish())
        .iter()
        .map(|c| c["type"].clone())
        .collect();
    assert_eq!(kinds, ["thread.settle", "thread.unsettle"]);
}

#[test]
fn restarting_detaches_every_live_session() {
    let home = TestHome::new();
    for (name, status) in [("a", "ready"), ("b", "ready"), ("c", "stopped")] {
        home.insert(
            "orchestration_v2_projection_provider_sessions",
            json!({"provider_session_id": name, "thread_id": "t", "status": status}),
        );
    }
    let t3 = FakeServer::accepting(2);
    runs_at(&home, &t3);
    let (server, _) = client(&home, true);
    assert_eq!(server.restart_session(&id("t")), Ok(2));
    let detach = |name| {
        sent(&Command::detach_session(
            id("t"),
            ProviderSessionId::new(name),
        ))
    };
    assert_eq!(commands(t3.finish()), [detach("a"), detach("b")]);
}

/// A thread with a running turn and two messages queued behind it.
fn busy() -> TestHome {
    let home = TestHome::new();
    home.thread("t", json!({}));
    home.run("t", 1, "running", json!({}));
    for (ordinal, text) in [(2, "first"), (3, "second")] {
        let message = format!("m-{ordinal}");
        home.insert(
            "orchestration_v2_projection_messages",
            json!({"message_id": message, "payload_json": {"text": text}}),
        );
        home.run(
            "t",
            ordinal,
            "queued",
            json!({"userMessageId": message, "queuePosition": ordinal}),
        );
    }
    home
}

fn set_status(home: &TestHome, run: &str, status: &str) {
    home.update(
        "orchestration_v2_projection_runs",
        ("run_id", run),
        "status",
        status,
    );
}

/// [`busy`] and a client whose pauses each run `change` on it.
fn busy_client(change: impl Fn(&TestHome) + Send + Sync + 'static) -> (Arc<TestHome>, Server) {
    let home = Arc::new(busy());
    let (mut server, _) = client(&home, true);
    let changed = Arc::clone(&home);
    server.pause = Arc::new(move |_| change(&changed));
    (home, server)
}

#[test]
fn an_interrupt_starts_the_message_if_t3_does_not() {
    let (home, server) = busy_client(|home| set_status(home, "t-run-1", "interrupted"));
    let t3 = FakeServer::accepting(3);
    runs_at(&home, &t3);
    let run = RunId::new("t-run-3");
    server.push(Push::Interrupt, &id("t"), &run).unwrap();
    let kinds: Vec<_> = commands(t3.finish())
        .iter()
        .map(|c| c["type"].clone())
        .collect();
    assert_eq!(
        kinds,
        ["queued-run.reorder", "run.interrupt", "queued-run.start"]
    );
}

#[test]
fn a_steer_needs_one_command_and_a_started_message_none() {
    let (home, server) = busy_client(|_| {});
    let t3 = FakeServer::accepting(1);
    runs_at(&home, &t3);
    let second = RunId::new("t-run-3");
    server.push(Push::Steer, &id("t"), &second).unwrap();
    assert_eq!(
        commands(t3.finish())[0]["type"],
        "queued-message.promote-to-steer"
    );
    set_status(&home, "t-run-3", "completed");
    let gone = server.push(Push::Steer, &id("t"), &second);
    assert_eq!(gone, Err(ServerError::NotQueued));
}

#[test]
fn a_turn_that_does_not_stop_is_reported() {
    let (home, server) = busy_client(|_| {});
    let t3 = FakeServer::accepting(1);
    runs_at(&home, &t3);
    let first = RunId::new("t-run-2");
    let stuck = server.push(Push::Interrupt, &id("t"), &first);
    assert_eq!(stuck, Err(ServerError::NotStopped));
    t3.finish();
}

#[test]
fn sending_past_the_queue() {
    let (home, server) = busy_client(|home| set_status(home, "t-run-3", "running"));
    let t3 = FakeServer::accepting(2);
    runs_at(&home, &t3);
    server.send_interrupting(&id("t"), "second").unwrap();
    let kinds: Vec<_> = commands(t3.finish())
        .iter()
        .map(|c| c["type"].clone())
        .collect();
    assert_eq!(
        kinds,
        ["queued-run.reorder", "run.interrupt"],
        "T3 started it itself"
    );

    let idle = TestHome::new();
    client(&idle, true)
        .0
        .send_interrupting(&id("t"), "hi")
        .unwrap();
}

#[test]
fn stopping_an_idle_thread_does_nothing() {
    let home = TestHome::new();
    assert_eq!(client(&home, true).0.stop(&id("t")), Ok(()));
    let home = busy();
    let t3 = FakeServer::accepting(1);
    runs_at(&home, &t3);
    client(&home, true).0.stop(&id("t")).unwrap();
    let stopped = commands(t3.finish()).pop().unwrap();
    assert_eq!(
        (&stopped["runId"], &stopped["holdQueue"]),
        (&json!("t-run-1"), &json!(true))
    );
}

#[test]
fn which_errors_mean_the_session_is_gone() {
    let refused = |text: &str| ServerError::from(WsError::Refused(text.to_owned()));
    assert!(refused("Provider session x was not found.").is_session_gone());
    assert!(!refused("Thread x was not found.").is_session_gone());
}

#[test]
fn a_run_moved_to_the_back_of_the_queue_has_nothing_after_it() {
    let command = Command::ReorderQueued {
        thread: id("t"),
        run: RunId::new("q"),
        before: None,
    };
    // T3 wants the field, even empty.
    let expected =
        json!({"type": "queued-run.reorder", "threadId": "t", "runId": "q", "beforeRunId": null});
    assert_eq!(sent(&command), expected);
}

#[test]
fn the_server_answers_only_where_it_says_it_listens() {
    let home = TestHome::new();
    let paths = home.paths();
    let up = FakeHttp::always(200, "{}");
    assert!(!answers(&paths, &*up), "T3 never ran");
    home.write("userdata/server-runtime.json", r#"{"port": 3773}"#);
    assert!(answers(&paths, &*up));
    let gone = FakeHttp::new(|_| Err(crate::http::HttpError::TimedOut));
    assert!(!answers(&paths, &*gone), "it has quit");
}
