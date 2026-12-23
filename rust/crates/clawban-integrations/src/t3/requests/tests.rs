use std::cell::RefCell;

use serde_json::{Value, json};

use super::*;
use crate::t3::ws::WsError;

fn approval() -> Value {
    json!({
        "type": "approval_request", "requestId": "runtime-request:1", "requestKind": "command",
        "prompt": "rm -rf build\nxcodebuild test", "reason": "Claude Code can't rule out a dangerous removal.",
        "options": [{"decision": "decline", "label": "Decline"}, {"decision": "accept", "label": "Approve"}],
    })
}

fn secret() -> Value {
    json!({
        "type": "secret_request", "label": "GRAFANA_TOKEN (read-only)", "title": "GRAFANA_TOKEN (read-only)",
        "reason": "The scan reads the service list.", "placeholder": "glsa_...",
        "url": "https://grafana.example.com/org/serviceaccounts", "secretStatus": "pending",
    })
}

fn question() -> Value {
    json!({
        "type": "user_input_request", "requestId": "req-q",
        "questions": [{"id": "q1", "header": "Which env?", "question": "Deploy to which env?", "multiSelect": false,
                       "options": [{"label": "dev"}, {"label": "prod"}]}],
    })
}

fn row(id: &str, kind: &str, status: &str, payload: &str) -> RequestRow {
    RequestRow {
        id: TranscriptItemId::from(id),
        kind: kind.to_owned(),
        status: status.to_owned(),
        payload: payload.to_owned(),
    }
}

/// The request in `payload`, which waits.
fn request(id: &str, payload: &Value) -> PendingRequest {
    let kind = payload["type"].as_str().unwrap();
    PendingRequest::open(&row(id, kind, "waiting", &payload.to_string())).unwrap()
}

fn as_approval(request: &PendingRequest) -> &Approval {
    match &request.form {
        Form::Approval(approval) => approval,
        other => panic!("{other:?}"),
    }
}

fn as_questions(payload: &Value) -> Questions {
    match request("i", payload).form {
        Form::Questions(questions) => questions,
        other => panic!("{other:?}"),
    }
}

#[test]
fn an_approval() {
    let request = request("item-1", &approval());
    assert_eq!(request.kind, RequestKind::Approval);
    assert_eq!(request.title, "Approve: rm -rf build…");
    let approval = as_approval(&request);
    assert_eq!(approval.request.as_str(), "runtime-request:1");
    assert_eq!(approval.question(), "Run this command?");
    assert_eq!(approval.prompt, "rm -rf build\nxcodebuild test");
    let options: Vec<_> = approval
        .options
        .iter()
        .map(|option| (option.decision.as_str(), option.declines()))
        .collect();
    assert_eq!(options, [("accept", false), ("decline", true)]);
}

#[test]
fn an_approval_without_options_offers_approve_and_decline() {
    let mut payload = approval();
    payload["options"] = Value::Null;
    let request = request("item-1", &payload);
    let labels = as_approval(&request)
        .options
        .iter()
        .map(|o| o.label.as_str());
    assert_eq!(labels.collect::<Vec<_>>(), ["Approve", "Decline"]);
}

#[test]
fn an_approval_without_a_request_id_is_left_to_t3() {
    let mut payload = approval();
    payload["requestId"] = Value::Null;
    let request = request("item-1", &payload);
    assert_eq!(request.form, Form::InT3);
    assert!(!request.can_answer_here());
}

#[test]
fn a_question() {
    let request = request("item-1", &question());
    assert_eq!(request.kind, RequestKind::Question);
    assert_eq!(request.title, "Which env?");
    let form = as_questions(&question());
    assert_eq!(form.request.as_str(), "req-q");
    let labels = form.questions[0].options.iter().map(|o| o.label.as_str());
    assert_eq!(labels.collect::<Vec<_>>(), ["dev", "prod"]);
}

#[test]
fn a_secret() {
    let request = request("turn-item:secret-request:abc", &secret());
    assert_eq!(request.kind, RequestKind::Secret);
    assert_eq!(request.id.as_str(), "turn-item:secret-request:abc");
    assert_eq!(request.title, "GRAFANA_TOKEN (read-only)");
    let Form::Secret(prompt) = request.form else {
        panic!("no secret form");
    };
    assert_eq!(prompt.label, "GRAFANA_TOKEN (read-only)");
    assert_eq!(prompt.placeholder.as_deref(), Some("glsa_..."));
    let url = prompt.url.unwrap();
    assert_eq!(url.host_str(), Some("grafana.example.com"));
}

#[test]
fn a_secrets_page_is_only_ever_a_web_page() {
    assert!(web_page("https://example.com/tokens").is_some());
    for unsafe_page in ["javascript:alert(1)", "file:///etc/passwd", ""] {
        assert_eq!(web_page(unsafe_page), None);
    }
}

#[test]
fn link_requests_are_left_to_t3() {
    let link = json!({"type": "link_request", "url": "https://vps.example", "reason": "", "linkStatus": "pending"});
    let request = request("item-1", &link);
    assert_eq!(request.kind, RequestKind::Link);
    assert_eq!(request.title, "Link: https://vps.example");
    assert_eq!(request.form, Form::InT3);
    assert_eq!(
        PendingRequest::open(&row("x", "assistant_message", "waiting", "{}")),
        None
    );
}

/// `BackgroundWorkTests.testLinkRequestCountsAsWaiting`.
#[test]
fn a_link_request_counts_as_waiting() {
    let title = |payload| request("i", &payload).title;
    let staging = json!({"type": "link_request", "reason": "Open the staging link"});
    assert_eq!(title(staging), "Open the staging link");
    assert_eq!(
        title(json!({"type": "link_request", "reason": ""})),
        "Link needed"
    );
}

/// `SyncTests.testSecretRequestTitle`, `testQuestionFallsBackToFirstQuestion` and `testNothingWaiting`.
#[test]
fn what_a_card_says_about_a_request() {
    let login = "Sample login: open, approve, then type \"done\"";
    let secret = request("i", &json!({"type": "secret_request", "title": login}));
    let waiting = Waiting::of(&[secret]).unwrap();
    assert_eq!((waiting.count, waiting.title.as_str()), (1, login));
    let asked = json!({"type": "user_input_request", "title": null, "questions": [{"question": "Which env?"}]});
    assert_eq!(request("i", &asked).title, "Which env?");
    assert_eq!(Waiting::of(&[]), None);
}

#[test]
fn only_open_requests_count() {
    let mut saved = secret();
    saved["secretStatus"] = "saved".into();
    let rows = [
        row("a", "approval_request", "waiting", &approval().to_string()),
        row(
            "b",
            "approval_request",
            "completed",
            &approval().to_string(),
        ),
        row("c", "secret_request", "waiting", &saved.to_string()),
        row("d", "secret_request", "waiting", &secret().to_string()),
        row("e", "user_input_request", "waiting", "not json"),
    ];
    let open: Vec<_> = rows.iter().filter_map(PendingRequest::open).collect();
    let ids: Vec<_> = open.iter().map(|request| request.id.as_str()).collect();
    assert_eq!(ids, ["a", "d"]);
    let newest = Waiting {
        count: 2,
        title: "GRAFANA_TOKEN (read-only)".to_owned(),
        kind: RequestKind::Secret,
    };
    assert_eq!(Waiting::of(&open), Some(newest));
}

/// Records the answers it is given.
#[derive(Default)]
struct Recorder {
    calls: RefCell<Vec<String>>,
    /// What every call but a message fails with.
    fails: Option<ServerError>,
}

impl Recorder {
    fn record(&self, call: String) -> Result<(), ServerError> {
        self.calls.borrow_mut().push(call);
        self.fails.clone().map_or(Ok(()), Err)
    }
}

impl Responder for Recorder {
    fn decide(
        &self,
        thread: &ThreadId,
        request: &RequestId,
        decision: &str,
        feedback: Option<&str>,
    ) -> Result<(), ServerError> {
        let feedback = feedback.unwrap_or("-");
        self.record(format!("decide {thread} {request} {decision} {feedback}"))
    }

    fn answer(
        &self,
        thread: &ThreadId,
        request: &RequestId,
        answers: &Answers,
    ) -> Result<(), ServerError> {
        let ids: Vec<_> = answers.keys().map(String::as_str).collect();
        self.record(format!("answer {thread} {request} {}", ids.join(",")))
    }

    fn secret(
        &self,
        thread: &ThreadId,
        item: &TranscriptItemId,
        secret: Option<&Redacted<String>>,
    ) -> Result<(), ServerError> {
        let said = secret.map_or("decline".to_owned(), |s| {
            format!("len {}", s.expose().len())
        });
        self.record(format!("secret {thread} {item} {said}"))
    }

    fn message(&self, thread: &ThreadId, text: &str) -> Result<(), ServerError> {
        self.calls
            .borrow_mut()
            .push(format!("message {thread} {text}"));
        Ok(())
    }
}

fn thread() -> ThreadId {
    ThreadId::from("t-1")
}

fn dev() -> Response {
    let dev = Answer::One("dev".to_owned());
    Response::Answers(Answers::from([("q1".to_owned(), dev)]))
}

fn typed(secret: &str) -> Response {
    Response::Secret(Some(Redacted::new(secret.to_owned())))
}

#[test]
fn each_answer_goes_to_its_own_call() {
    let recorder = Recorder::default();
    let send = |request: &PendingRequest, response| {
        respond(&recorder, &thread(), request, &response).unwrap();
    };
    let approval = request("item-1", &approval());
    let decide = |option: usize, feedback: &str| Response::Decision {
        option: as_approval(&approval).options[option].clone(),
        feedback: Some(feedback.to_owned()),
    };
    send(&approval, decide(0, "ignored on approve"));
    send(&approval, decide(1, "  too broad  "));
    send(&approval, decide(1, " "));
    send(&request("item-q", &question()), dev());
    let secret = request("item-s", &secret());
    send(&secret, typed("  tok\n"));
    send(&secret, Response::Secret(None));
    let expected = [
        "decide t-1 runtime-request:1 accept -",
        "decide t-1 runtime-request:1 decline too broad",
        "decide t-1 runtime-request:1 decline -",
        "answer t-1 req-q q1",
        "secret t-1 item-s len 3",
        "secret t-1 item-s decline",
    ];
    assert_eq!(*recorder.calls.borrow(), expected);
}

#[test]
fn an_answer_goes_as_a_message_when_t3_closed_the_session() {
    let gone = "Provider session provider-session:x:thread:mcp%3Aabc:1 was not found.";
    let recorder = Recorder {
        fails: Some(WsError::Refused(gone.to_owned()).into()),
        ..Recorder::default()
    };
    respond(&recorder, &thread(), &request("i", &question()), &dev()).unwrap();
    let expected = [
        "answer t-1 req-q q1",
        "message t-1 My answer to your question \"Deploy to which env?\": dev",
    ];
    assert_eq!(*recorder.calls.borrow(), expected);
}

#[test]
fn other_failures_are_reported_and_send_no_message() {
    let down = ServerError::from(WsError::NotRunning);
    let recorder = Recorder {
        fails: Some(down.clone()),
        ..Recorder::default()
    };
    let sent = respond(&recorder, &thread(), &request("i", &question()), &dev());
    assert_eq!(sent, Err(AnswerError::Server(down)));
    assert_eq!(recorder.calls.borrow().len(), 1);
}

#[test]
fn the_message_lists_every_question_with_its_answer() {
    let questions = as_questions(&json!({
        "type": "user_input_request", "requestId": "r", "questions": [
            {"id": "a", "question": "Which steps?", "multiSelect": true, "options": [{"label": "x"}, {"label": "y"}]},
            {"id": "b", "question": "Drop cut 1?", "multiSelect": false, "options": [{"label": "no"}]},
        ],
    }));
    let answers = Answers::from([
        (
            "a".to_owned(),
            Answer::Many(vec!["x".to_owned(), "y".to_owned()]),
        ),
        ("b".to_owned(), Answer::One("no".to_owned())),
    ]);
    assert_eq!(
        questions.as_message(&answers),
        "My answers to your questions:\n\nQ: Which steps?\nA: x, y\n\nQ: Drop cut 1?\nA: no"
    );
}

#[test]
fn an_empty_secret_and_a_mismatched_answer_are_refused() {
    let recorder = Recorder::default();
    let secret = request("i", &secret());
    let send = |response| respond(&recorder, &thread(), &secret, &response);
    assert_eq!(send(typed("   ")), Err(AnswerError::EmptySecret));
    assert_eq!(send(dev()), Err(AnswerError::OnlyInT3));
    assert!(recorder.calls.borrow().is_empty());
}

#[test]
fn an_answered_request_is_hidden_while_t3_still_lists_it() {
    let (a, q) = (request("a", &approval()), request("q", &question()));
    let mut open = OpenRequests::default();
    assert!(open.update(vec![a.clone(), q.clone()]));
    assert!(!open.update(vec![a.clone(), q.clone()]));
    open.answered(&a.id);
    assert_eq!(open.shown(), std::slice::from_ref(&q));
    assert!(
        !open.update(vec![a.clone(), q.clone()]),
        "T3 hasn't caught up"
    );
    // Once T3 dropped it, a request with the same id is a new one.
    open.update(vec![q.clone()]);
    open.update(vec![a.clone(), q.clone()]);
    assert_eq!(open.shown(), [a, q]);
}

/// The view says [`OpenRequests::answered`] only once [`respond`] succeeded.
#[test]
fn a_failed_answer_keeps_the_request() {
    let a = request("a", &approval());
    let mut open = OpenRequests::default();
    open.update(vec![a.clone()]);
    let recorder = Recorder {
        fails: Some(ServerError::NotConnected),
        ..Recorder::default()
    };
    let decision = Response::Decision {
        option: as_approval(&a).options[0].clone(),
        feedback: None,
    };
    if respond(&recorder, &thread(), &a, &decision).is_ok() {
        open.answered(&a.id);
    }
    assert_eq!(open.shown(), [a]);
}

fn two_questions() -> Value {
    json!({"type": "user_input_request", "requestId": "req-1", "questions": [
        {"id": "q1", "question": "Which app?", "multiSelect": false,
         "options": [{"label": "Replace", "description": "Start over"}, {"label": "Restyle"}]},
        {"id": "q2", "question": "Which data?", "multiSelect": true, "options": [{"label": "Bay"}, {"label": "UVA"}]},
    ]})
}

#[test]
fn a_description_that_only_repeats_the_label_is_dropped() {
    let form = as_questions(
        &json!({"type": "user_input_request", "requestId": "r", "questions": [
            {"id": "q", "question": "Which?", "options": [
                {"label": "A", "description": "A"}, {"label": "B", "description": " Bee "}, {"label": "C", "description": ""}]},
        ]}),
    );
    let options: Vec<_> = form.questions[0]
        .options
        .iter()
        .map(|option| (option.label.as_str(), option.detail.as_deref()))
        .collect();
    assert_eq!(options, [("A", None), ("B", Some("Bee")), ("C", None)]);
}

#[test]
fn collecting_answers() {
    let mut draft = AnswerDraft::new(as_questions(&two_questions()).questions);
    draft.toggle(0, 0);
    draft.toggle(0, 1);
    assert_eq!(draft.entries()[0].picked, BTreeSet::from([1]), "one pick");
    draft.type_text(0, "Something else ");
    assert!(
        draft.entries()[0].picked.is_empty(),
        "typing replaces the pick"
    );
    assert!(!draft.is_complete());
    draft.type_text(1, "  ");
    assert_eq!(draft.answered_count(), 1, "blank is no answer");
    draft.toggle(1, 1);
    draft.toggle(1, 0);
    draft.type_text(1, "Both");
    assert!(draft.is_complete());
    let answers = draft.answers();
    assert_eq!(answers["q1"], Answer::One("Something else".to_owned()));
    let all = ["Bay", "UVA", "Both"].map(str::to_owned);
    assert_eq!(answers["q2"], Answer::Many(all.into()));
    draft.toggle(0, 0);
    let replace = Answer::One("Replace".to_owned());
    assert_eq!(
        draft.answers()["q1"],
        replace,
        "picking replaces typed text"
    );
    draft.toggle(9, 0);
    draft.toggle(0, 9);
    assert_eq!(draft.answers()["q1"], replace);
}
