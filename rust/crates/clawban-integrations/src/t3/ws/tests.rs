use std::net::TcpListener;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::SystemTime;

use clawban_domain::card::agent::AgentStatus;
use clawban_domain::time::SystemClock;
use serde_json::{Value, json};

use super::fake::{FakeServer, Script};
use super::*;
use crate::t3::fixture::{TestClock, id};

#[test]
fn a_request_frame() {
    let sent = request_frame("orchestration.dispatchCommand", &json!({"threadId": "a"}));
    let sent: Value = serde_json::from_str(&sent).unwrap();
    let expected = json!({"_tag": "Request", "id": "1", "tag": "orchestration.dispatchCommand",
                          "payload": {"threadId": "a"}, "headers": []});
    assert_eq!(sent, expected);
}

#[test]
fn reads_replies() {
    let reply = |text: &str| {
        let frames = ServerFrame::parse(text);
        frames.iter().find_map(|frame| frame.reply("1"))
    };
    let done =
        r#"{"_tag":"Exit","requestId":"1","exit":{"_tag":"Success","value":{"sequence":42}}}"#;
    assert_eq!(reply(done), Some(Ok(())));
    assert_eq!(
        reply(&format!(r#"[{{"_tag":"Chunk"}},{done}]"#)),
        Some(Ok(())),
        "several at once"
    );
    let refused = |cause: &str| {
        reply(&format!(
            r#"{{"_tag":"Exit","requestId":"1","exit":{{"_tag":"Failure","cause":{cause}}}}}"#
        ))
    };
    let why = |text: &str| Some(Err(text.to_owned()));
    let fail = r#"[{"_tag":"Fail","error":{"message":"No projection for thread x"}}]"#;
    assert_eq!(refused(fail), why("No projection for thread x"));
    assert_eq!(refused(r#"[{"_tag":"Die","defect":"boom"}]"#), why("boom"));
    assert_eq!(refused("[]"), why("T3 refused the command."));
    let others = r#"{"_tag":"Exit","requestId":"2","exit":{"_tag":"Success"}}"#;
    assert_eq!(reply(others), None);
    assert_eq!(reply(r#"{"_tag":"Pong"}"#), None);
    assert_eq!(reply("not json"), None);
    assert_eq!(reply(r#"{"_tag":"Defect","defect":"boom"}"#), why("boom"));
    assert_eq!(
        reply(r#"{"_tag":"Defect"}"#),
        why("T3 couldn't run the command.")
    );
}

#[test]
fn a_call_waits_for_its_answer() {
    let server = FakeServer::start(vec![
        Box::new(|client| {
            client.send(&json!({"_tag": "Pong"}));
            client.succeed();
        }),
        Box::new(|client| client.refuse("No such thread")),
        // Goes away without an answer.
        Box::new(|client| drop(client.receive())),
    ]);
    let endpoint = server.endpoint();
    let call = || {
        call(
            &endpoint,
            &*TestClock::sample(),
            "sample.call",
            &json!({"n": 1}),
        )
    };
    assert_eq!(call(), Ok(()));
    assert_eq!(call(), Err(WsError::Refused("No such thread".to_owned())));
    assert!(matches!(call(), Err(WsError::Dropped(_))));
    assert_eq!(server.finish().len(), 3);
}

#[test]
fn a_port_nobody_listens_on_means_t3_is_not_running() {
    // The near end of an open connection: nothing listens on its port, and no other test can be given it meanwhile.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let held = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let endpoint = Endpoint {
        port: held.local_addr().unwrap().port(),
        token: Redacted::new("sample-token".to_owned()),
    };
    let refused = call(&endpoint, &*TestClock::sample(), "sample.call", &json!({}));
    assert_eq!(refused, Err(WsError::NotRunning));
}

#[test]
fn a_token_t3_does_not_know_is_refused() {
    let server = FakeServer::accepting(1);
    let endpoint = Endpoint {
        token: Redacted::new("other-token".to_owned()),
        ..server.endpoint()
    };
    let refused = call(&endpoint, &*TestClock::sample(), "sample.call", &json!({}));
    assert_eq!(refused, Err(WsError::TokenRefused));
    assert!(!format!("{endpoint:?}").contains("other-token"));
}

fn thread(name: &str, status: &str) -> Value {
    json!({"id": name, "projectId": "p", "title": "[👑 master]: Trailhead", "status": status, "branch": null,
           "updatedAt": "2026-12-07T17:00:00.000Z", "somethingNew": {"a": 1}})
}

fn snapshot() -> Value {
    let project = json!({"id": "p", "title": "Trailhead", "workspaceRoot": "/a"});
    json!({"kind": "snapshot", "snapshot": {"projects": [project], "threads": [thread("t", "running")]}})
}

/// Tells the time between two tries, but for how long T3 has been silent it stands still: a busy machine isn't a dead T3.
struct NeverLate(Instant);

impl Clock for NeverLate {
    fn now(&self) -> SystemTime {
        SystemClock.now()
    }

    fn instant(&self) -> Instant {
        self.0
    }
}

fn follow_shell(endpoint: FindEndpoint) -> Stream {
    Stream {
        endpoint,
        subscription: Subscription::Shell,
        clock: Arc::new(NeverLate(SystemClock.instant())),
    }
}

/// Follows `stream` until `is_enough` of the events so far.
fn events(stream: &Stream, is_enough: impl Fn(&[Event]) -> bool) -> Vec<Event> {
    let cancel = CancelToken::default();
    let mut events = Vec::new();
    run(
        stream,
        &mut |event| {
            events.push(event);
            if is_enough(&events) {
                cancel.cancel();
            }
        },
        &cancel,
    );
    events
}

#[test]
fn connects_again_after_the_server_drops_and_starts_afresh() {
    let first: Script = Box::new(|client| {
        client.receive().unwrap();
        client.chunk(&json!([snapshot(), {"kind": "synchronized"}]));
        // The connection drops here.
    });
    let second: Script = Box::new(|client| {
        client.receive().unwrap();
        client.chunk(&json!([snapshot()]));
        let update = json!({"kind": "thread.updated", "sequence": 9, "location": "active", "thread": thread("t", "completed")});
        client.chunk(&json!([update, {"kind": "thread.removed", "sequence": 10, "threadId": "t"}]));
        client.receive();
    });
    let server = FakeServer::start(vec![first, second]);
    let endpoint = server.endpoint();
    let stream = follow_shell(Arc::new(move || Ok(endpoint.clone())));
    let is_removed =
        |event: &Event| matches!(event, Event::Shell(ShellMessage::ThreadRemoved { .. }));
    let events = events(&stream, |events| events.iter().any(is_removed));

    let connected = events.iter().filter(|event| **event == Event::Connected);
    assert_eq!(connected.count(), 2);
    let dropped = events
        .iter()
        .position(|event| matches!(event, Event::Disconnected(WsError::Dropped(_))));
    let again = dropped.unwrap() + 1;
    assert_eq!(events[again], Event::Connected);
    let Event::Shell(ShellMessage::Snapshot { snapshot }) = &events[again + 1] else {
        panic!("{events:?}");
    };
    assert_eq!(snapshot.projects[0].title, "Trailhead");
    assert_eq!(snapshot.threads[0].title, "[⚓ captain]: Trailhead");
    let Event::Shell(ShellMessage::ThreadUpdated { sequence, thread }) = &events[again + 2] else {
        panic!("{events:?}");
    };
    assert_eq!((*sequence, thread.status), (9, AgentStatus::Completed));

    let received = server.finish();
    let subscribed: Vec<_> = received
        .iter()
        .filter(|frame| frame["_tag"] == "Request")
        .collect();
    assert_eq!(subscribed.len(), 2);
    assert_eq!(subscribed[1]["tag"], "orchestration.subscribeShell");
}

#[test]
fn looks_for_the_server_again_on_every_try() {
    let server = FakeServer::start(vec![Box::new(|client| {
        client.receive().unwrap();
        client.chunk(&json!([{"kind": "synchronized"}]));
        client.receive();
    })]);
    let endpoint = server.endpoint();
    let tries = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&tries);
    let stream = follow_shell(Arc::new(move || {
        match counted.fetch_add(1, Ordering::Relaxed) {
            0 => Err(WsError::NotRunning),
            _ => Ok(endpoint.clone()),
        }
    }));
    let events = events(&stream, |events| events.len() == 3);
    let expected = [
        Event::Disconnected(WsError::NotRunning),
        Event::Connected,
        Event::Shell(ShellMessage::Synchronized),
    ];
    assert_eq!(events, expected);
    assert_eq!(tries.load(Ordering::Relaxed), 2);
    server.finish();
}

#[test]
fn cancelling_ends_a_quiet_stream() {
    let server = FakeServer::start(vec![Box::new(|client| while client.receive().is_some() {})]);
    let endpoint = server.endpoint();
    let stream = follow_shell(Arc::new(move || Ok(endpoint.clone())));
    assert_eq!(
        events(&stream, |events| !events.is_empty()),
        [Event::Connected]
    );
    server.finish();
}

#[test]
fn thread_messages_are_typed() {
    let server = FakeServer::start(vec![Box::new(|client| {
        let request = client.receive().unwrap();
        assert_eq!(request["tag"], "orchestration.subscribeThread");
        assert_eq!(request["payload"]["threadId"], "t");
        client.chunk(&json!([
            {"kind": "snapshot", "snapshotSequence": 3},
            {"kind": "event", "sequence": 4, "event": {"type": "x"}},
            {"kind": "text-delta", "sequence": 5, "target": "message", "id": "i", "offset": 2, "chunk": "lo"},
            {"kind": "from-the-future"},
            {"kind": "event"},
        ]));
        client.receive();
    })]);
    let endpoint = server.endpoint();
    let stream = Stream {
        subscription: Subscription::Thread(id("t")),
        ..follow_shell(Arc::new(move || Ok(endpoint.clone())))
    };
    let events = events(&stream, |events| events.len() == 6);
    let delta = ThreadMessage::TextDelta {
        id: "i".into(),
        offset: 2,
        chunk: "lo".to_owned(),
    };
    let expected = [
        ThreadMessage::Snapshot,
        ThreadMessage::Event { sequence: 4 },
        delta,
        ThreadMessage::Other,
        ThreadMessage::Other,
    ];
    assert_eq!(events[1..], expected.map(Event::Thread));
    server.finish();
}
