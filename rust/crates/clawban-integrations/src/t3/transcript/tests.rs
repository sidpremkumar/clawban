use std::collections::HashSet;

use clawban_domain::chat::activity::group;
use clawban_domain::inbox::messages::busy_note;
use clawban_domain::inbox::{InboxItem, InboxKind};
use clawban_domain::time::Timestamp;
use serde::Deserialize;
use serde_json::json;

use super::*;
use crate::t3::db::sample::{Layout, SampleHome};
use crate::t3::db::take_queries;
use crate::t3::db::turn_items::TurnItem;
use crate::t3::fixture::{TestClock, TestHome, TestItem, id};

const FIXTURE: &str =
    include_str!("../../../../../../Tests/ClawbanTests/Fixtures/mate_turn_items.json");
const ATTACHMENTS: &str = "/home/.t3/userdata/attachments";

#[derive(Deserialize)]
struct FixtureRow {
    turn_item_id: String,
    ordinal: i64,
    r#type: String,
    status: String,
    updated_at: String,
    payload_json: String,
}

fn rows() -> Vec<TurnItem> {
    let rows: Vec<FixtureRow> = serde_json::from_str(FIXTURE).unwrap();
    let row = |row: FixtureRow| TurnItem {
        id: TranscriptItemId::new(row.turn_item_id),
        ordinal: row.ordinal,
        kind: row.r#type,
        status: row.status,
        updated_at: row.updated_at,
        payload: row.payload_json,
    };
    rows.into_iter().map(row).collect()
}

fn read(rows: &[TurnItem]) -> Vec<ThreadItem> {
    let read = |row| ThreadItem::read(row, Path::new(ATTACHMENTS));
    rows.iter().filter_map(read).collect()
}

fn items() -> Vec<ThreadItem> {
    let mut items = Vec::new();
    merge(&mut items, read(&rows()));
    items
}

fn row(name: &str, kind: &str, status: &str, payload: serde_json::Value) -> TurnItem {
    TurnItem {
        id: TranscriptItemId::from(name),
        ordinal: 1,
        kind: kind.to_owned(),
        status: status.to_owned(),
        updated_at: "2026-12-07T10:00:00.000Z".to_owned(),
        payload: payload.to_string(),
    }
}

fn item(name: &str, kind: &str, status: &str, payload: serde_json::Value) -> ThreadItem {
    read(&[row(name, kind, status, payload)]).pop().unwrap()
}

fn message(item: &ThreadItem) -> (&str, &[clawban_domain::chat::transcript::Image]) {
    match &item.item.kind {
        ItemKind::Message { text, images, .. } => (text, images),
        other => panic!("{other:?}"),
    }
}

#[test]
fn every_kind_is_read_in_thread_order() {
    let items = items();
    assert_eq!(items.len(), 11);
    assert!(items.is_sorted_by_key(|item| item.ordinal));
    let ids: HashSet<_> = items.iter().map(|item| &item.item.id).collect();
    assert_eq!(ids.len(), items.len());
}

#[test]
fn messages_and_reasoning() {
    let items = items();
    let has = |test: &dyn Fn(&ItemKind) -> bool| items.iter().any(|item| test(&item.item.kind));
    assert!(has(
        &|kind| matches!(kind, ItemKind::Message { is_user: true, text, images, .. }
        if text == "Move the todo items into the backlog." && images.is_empty())
    ));
    assert!(has(
        &|kind| matches!(kind, ItemKind::Message { is_user: false, text, .. }
        if text.starts_with("Moved **3 cards**"))
    ));
    assert!(has(
        &|kind| matches!(kind, ItemKind::Reasoning(text) if text.contains("clawban_get_board"))
    ));
}

#[test]
fn tool_summaries() {
    let items = items();
    let tool = |kind| {
        let mut tools = items.iter().filter_map(|item| match &item.item.kind {
            ItemKind::Tool(tool) => Some(tool),
            _ => None,
        });
        tools.find(|tool| tool.kind == kind).unwrap()
    };
    let command = tool(ToolKind::Command);
    assert_eq!(
        command.summary,
        "Ran `xcodebuild -project Clawban.xcodeproj -scheme Clawban build`"
    );
    assert_eq!(command.output.as_deref(), Some("** BUILD SUCCEEDED **"));
    let edit = tool(ToolKind::Edit);
    assert_eq!(edit.summary, "Edited `Foo.swift`");
    assert!(edit.output.as_ref().unwrap().contains("+let a = 2"));
    let mcp = tool(ToolKind::Mcp);
    assert_eq!(mcp.summary, "Called clawban_board_status");
    assert_eq!(mcp.input.as_deref(), Some(r#"{"board":"Demo"}"#));
    assert_eq!(
        mcp.output.as_deref(),
        Some("Demo: 3 cards, 1 agent running.")
    );
    let search = tool(ToolKind::Search);
    assert_eq!(search.summary, "Searched `TODO`");
    assert_eq!(
        search.output.as_deref(),
        Some("./Sources/Foo.swift\n./Sources/Bar.swift")
    );
}

#[test]
fn an_answered_question_shows_what_was_picked_and_typed() {
    let mut payload = json!({"questions": [
        {"id": "q1", "question": "Session 3 may be stuck. What should happen?",
         "options": [{"label": "Wait 20 more minutes"}, {"label": "Stop session 3"}]},
        {"id": "q2", "question": "Merge when?", "options": [{"label": "Now"}, {"label": "Later"}]},
        {"id": "q3", "question": "Which envs?", "multiSelect": true, "options": [{"label": "dev"}, {"label": "prod"}]},
    ]});
    let text = |payload: &serde_json::Value| {
        let document = Document::parse(&payload.to_string()).unwrap();
        request_text(RequestKind::Question, document.root())
    };
    let unanswered = text(&payload);
    assert!(!unanswered.contains(['✓', '✎']));
    payload["questionAnswer"] = json!({"answers": {"q1": "can maybe we retry?", "q2": "Later", "q3": ["dev", "staging too"]}});
    let expected = "Session 3 may be stuck. What should happen?\n• Wait 20 more minutes\n• Stop session 3\n\
                    ✎ You wrote: can maybe we retry?\n\nMerge when?\n• Now\n✓ Later\n\nWhich envs?\n✓ dev\n• prod\n\
                    ✎ You wrote: staging too";
    assert_eq!(text(&payload), expected);
}

#[test]
fn requests_errors_and_images() {
    let items = items();
    let requests = items.iter().filter_map(|item| match &item.item.kind {
        ItemKind::Request(text) => Some((item.item.status, text)),
        _ => None,
    });
    let (status, text) = requests.into_iter().next().unwrap();
    assert_eq!(status, ItemStatus::Waiting);
    assert!(
        text.contains("Should I move all cards") && text.contains("• Stale only"),
        "{text}"
    );
    assert!(items.iter().any(
        |item| matches!(&item.item.kind, ItemKind::Notice { text, is_error: true }
        if text.starts_with("T3 Code could not confirm"))
    ));

    let mut images = items.iter().filter_map(|item| match &item.item.kind {
        ItemKind::Message { images, .. } if !images.is_empty() => Some(images),
        _ => None,
    });
    let images = images.next().unwrap();
    assert_eq!(images.len(), 1);
    assert_eq!(images[0].name, "screenshot.png");
    assert!(!images[0].sent_as_path);
    let file = "11111111-2222-3333-4444-555555555555-aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee.png";
    assert_eq!(images[0].path, format!("{ATTACHMENTS}/{file}"));
    assert_eq!(
        run_state(Some(AgentStatus::Completed), &items),
        RunState::WaitingForInput
    );
}

#[test]
fn changed_items_are_updated_in_place() {
    let all = rows();
    let mut items = Vec::new();
    assert!(merge(&mut items, read(&all[..3])));
    assert_eq!(items.len(), 3);
    let streamed = |text: &str, streaming: bool, status: &str| {
        let payload = json!({"text": text, "streaming": streaming});
        let mut row = row("stream-1", "assistant_message", status, payload);
        row.ordinal = 99_000_001;
        read(&[row])
    };
    assert!(merge(&mut items, streamed("Hel", true, "running")));
    assert!(merge(
        &mut items,
        streamed("Hello there", false, "completed")
    ));
    assert_eq!(items.len(), 4);
    let last = items.last().unwrap();
    assert!(!last.item.streaming);
    assert_eq!(message(last).0, "Hello there");

    let mut again = streamed("Hello there", false, "completed");
    again.extend(read(&all[..3]));
    assert!(!merge(&mut items, again), "nothing changed");
    merge(&mut items, read(&all[3..]));
    assert!(items.is_sorted_by_key(|item| item.ordinal));
}

#[test]
fn checkpoints_are_left_out() {
    assert!(read(&[row("c", "checkpoint", "completed", json!({}))]).is_empty());
}

#[test]
fn images_sent_as_file_paths_become_images_again() {
    let path = Path::new(ATTACHMENTS).join("image-1.png");
    let text = format!("What's wrong here?\n\n{}", image_marker(&path));
    let sent = item(
        "u",
        "user_message",
        "completed",
        json!({"createdBy": "user", "text": text}),
    );
    let (text, images) = message(&sent);
    assert_eq!(text, "What's wrong here?");
    assert_eq!(images.len(), 1);
    assert_eq!(Path::new(&images[0].path), path);
    assert!(images[0].sent_as_path);
}

#[test]
fn an_image_named_in_the_text_is_shown_once() {
    let record = |context: &str, id: &str, name: &str, mime: &str| {
        json!({"version": 1, "records": [
            {"contextId": context, "kind": "image", "attachmentId": id, "name": name, "mimeType": mime}]})
    };
    let both = item(
        "u1",
        "user_message",
        "completed",
        json!({
            "createdBy": "user",
            "text": "what this part\n![IMG_4901.png](t3-context://v1/image/ctx-1)",
            "context": record("ctx-1", "att-1", "IMG_4901.png", "image/png"),
            "attachments": [{"type": "image", "id": "att-1", "name": "IMG_4901.png", "mimeType": "image/png"}],
        }),
    );
    let (text, images) = message(&both);
    assert_eq!(text, "what this part");
    assert_eq!(images.len(), 1);
    assert_eq!(images[0].name, "IMG_4901.png");

    let named = item(
        "u2",
        "user_message",
        "completed",
        json!({
            "createdBy": "user",
            "text": "check this\n\n![shot.jpg](t3-context://v1/image/ctx-2)",
            "context": record("ctx-2", "att-2", "shot.jpg", "image/jpeg"),
            "attachments": [],
        }),
    );
    let (text, images) = message(&named);
    assert_eq!(text, "check this");
    assert_eq!(images.len(), 1);
    assert_eq!(images[0].path, format!("{ATTACHMENTS}/att-2.jpg"));
}

#[test]
fn a_pages_id_cannot_leave_the_attachments_folder() {
    let folder = Path::new(ATTACHMENTS);
    let page = stored_page(folder, "page-1");
    assert_eq!(page, Some(folder.join("page-1.html")));
    for id in ["../../etc/passwd", "a/b", "a.b", ""] {
        assert_eq!(stored_page(folder, id), None, "{id}");
    }
}

#[test]
fn an_image_id_cannot_leave_the_attachments_folder() {
    let sent = item(
        "u",
        "user_message",
        "completed",
        json!({
            "createdBy": "user", "text": "look",
            "attachments": [{"type": "image", "id": "../../secret", "name": "x.png", "mimeType": "image/png"}],
        }),
    );
    assert!(message(&sent).1.is_empty());
}

#[test]
fn the_run_state() {
    let state = |status| run_state(status, &[]);
    assert_eq!(state(None), RunState::Idle);
    assert_eq!(state(Some(AgentStatus::Running)), RunState::Running);
    assert_eq!(state(Some(AgentStatus::Preparing)), RunState::Running);
    assert_eq!(state(Some(AgentStatus::Completed)), RunState::Done);
    assert_eq!(state(Some(AgentStatus::Interrupted)), RunState::Interrupted);
    let error = item(
        "e",
        "error",
        "failed",
        json!({"failure": {"message": "boom"}}),
    );
    let failed = run_state(Some(AgentStatus::Failed), &[error]);
    assert_eq!(failed, RunState::Failed(Some("boom".to_owned())));
}

#[test]
fn questions_are_pending_only_while_they_wait() {
    let asked = |status| {
        let payload = json!({"requestId": "req-1", "questions": [
            {"id": "q1", "question": "Which app?", "multiSelect": false, "options": [{"label": "Replace"}]},
            {"id": "q2", "question": "Which data?", "multiSelect": true, "options": [{"label": "Bay"}]},
        ]});
        [item("i", "user_input_request", status, payload)]
    };
    let waiting = asked("waiting");
    let form = pending_questions(&waiting).unwrap();
    assert_eq!(form.request.as_str(), "req-1");
    let several: Vec<_> = form
        .questions
        .iter()
        .map(|q| (q.id.as_str(), q.multi_select))
        .collect();
    assert_eq!(several, [("q1", false), ("q2", true)]);
    assert_eq!(pending_questions(&asked("completed")), None);
}

#[test]
fn a_question_without_a_request_id_is_left_to_t3() {
    let payload = json!({"questions": [{"id": "q", "question": "Why?"}]});
    let items = [item("i", "user_input_request", "waiting", payload)];
    assert_eq!(pending_questions(&items), None);
    assert_eq!(pending_request(&items), None);
    let state = run_state(Some(AgentStatus::Running), &items);
    assert_eq!(state, RunState::WaitingForInput);
}

/// `PendingRequestTests.testMateChatDocksApprovalsAndSecrets`.
#[test]
fn a_chat_docks_the_newest_request_that_waits() {
    let approval = item(
        "a",
        "approval_request",
        "waiting",
        json!({"requestId": "r", "prompt": "make"}),
    );
    let docked = pending_request(std::slice::from_ref(&approval)).unwrap();
    assert_eq!(docked.kind, RequestKind::Approval);
    let secret = |status, state| {
        item(
            "s",
            "secret_request",
            status,
            json!({"label": "API key", "secretStatus": state}),
        )
    };
    let asked = secret("waiting", "pending");
    assert_eq!(
        asked.item.kind,
        ItemKind::Request("Asked for API key".to_owned())
    );
    let both = [approval, asked];
    assert_eq!(pending_request(&both).unwrap().id.as_str(), "s");
    let saved = secret("completed", "saved");
    assert_eq!(
        saved.item.kind,
        ItemKind::Request("Asked for API key (saved)".to_owned())
    );
    assert_eq!(pending_request(&[saved]), None);
}

#[test]
fn a_canvas_shows_at_its_latest_call() {
    let drew = |name: &str, tool: &str| {
        item(
            name,
            "dynamic_tool",
            "completed",
            json!({"toolName": tool, "output": "Saved. Canvas id: plan-1. Open it"}),
        )
    };
    let items = [
        drew("a", "mcp__clawban__clawban_canvas_publish"),
        drew("b", "mcp__clawban__clawban_sketch"),
        drew("c", "mcp__clawban__clawban_get_board"),
    ];
    let shown = inline_canvases(&items);
    assert_eq!(
        shown,
        HashMap::from([(TranscriptItemId::from("b"), CanvasId::new("plan-1"))])
    );
}

#[test]
fn a_rendered_page_is_found_wherever_the_result_has_it() {
    let render = json!({"htmlRender": {"attachmentId": "page-1", "title": "Plan", "height": 320}});
    let expected = Page {
        attachment_id: "page-1".to_owned(),
        title: "Plan".to_owned(),
        height: 320,
    };
    for output in [
        render.clone(),
        json!(render.to_string()),
        json!({"structuredContent": render}),
        json!({"content": [{"type": "text", "text": render.to_string()}]}),
    ] {
        let call = item(
            "p",
            "dynamic_tool",
            "completed",
            json!({"toolName": "mcp__t3__html_render", "output": output}),
        );
        let ItemKind::Tool(tool) = call.item.kind else {
            panic!("no tool");
        };
        assert_eq!(tool.page.as_ref(), Some(&expected), "{output}");
    }
}

#[test]
fn a_first_line_says_when_there_is_more() {
    assert_eq!(
        first_line("\n\n  hello world  \nsecond line", 50),
        "hello world …"
    );
    assert_eq!(first_line("short", 50), "short");
    assert_eq!(first_line(&"a".repeat(80), 10), "aaaaaaaaaa…");
}

#[test]
fn long_output_is_cut() {
    assert_eq!(capped(""), None);
    let long = "é".repeat(OUTPUT_CAP + 5);
    let cut = capped(&long).unwrap();
    assert!(cut.ends_with("é\n… (5 more characters)"));
}

#[test]
fn a_reader_gets_only_what_changed() {
    let home = TestHome::new();
    home.run("t", 1, "running", json!({}));
    let say = |name: &str, ordinal, at: &str, text: &str| {
        let payload = json!({"text": text});
        home.item(
            "t",
            TestItem {
                id: name,
                ordinal,
                kind: "assistant_message",
                status: "running",
                at,
                payload,
            },
        );
    };
    say("a", 1, "2026-12-07T10:00:00.000Z", "one");
    say("b", 2, "2026-12-07T10:00:01.000Z", "two");
    let database = home.database();
    let mut reader = TranscriptReader::new(id("t"), Arc::default());
    let mut read = || reader.read(&database, Path::new(ATTACHMENTS)).unwrap();
    let texts = |batch: &Batch| {
        batch
            .items
            .iter()
            .map(|i| message(i).0.to_owned())
            .collect::<Vec<_>>()
    };
    let first = read();
    assert_eq!(texts(&first), ["one", "two"]);
    assert_eq!(first.latest_run, Some(AgentStatus::Running));
    assert!(read().items.is_empty());
    // One more in the same millisecond, and an old item that changed.
    say("c", 3, "2026-12-07T10:00:01.000Z", "three");
    assert_eq!(texts(&read()), ["three"]);
    let table = "orchestration_v2_projection_turn_items";
    home.update(
        table,
        ("turn_item_id", "a"),
        "payload_json",
        r#"{"text":"one, changed"}"#,
    );
    home.update(
        table,
        ("turn_item_id", "a"),
        "updated_at",
        "2026-12-07T10:00:02.000Z",
    );
    assert_eq!(texts(&read()), ["one, changed"]);
}

#[test]
fn a_reader_says_when_nothing_changed() {
    let home = TestHome::new();
    home.run("t", 1, "running", json!({}));
    let say = |thread: &str, name: &str, ordinal| {
        let item = TestItem {
            id: name,
            ordinal,
            kind: "assistant_message",
            status: "completed",
            at: "2026-12-07T10:00:00.000Z",
            payload: json!({"text": name}),
        };
        home.item(thread, item);
    };
    say("t", "a", 1);
    let database = home.database();
    let mut reader = TranscriptReader::new(id("t"), Arc::default());
    let mut read = || {
        let read = reader.read_changes(&database, Path::new(ATTACHMENTS));
        match read.unwrap() {
            Reading::Unchanged => None,
            Reading::Changed(batch) => {
                let texts = batch.items.iter().map(|i| message(i).0.to_owned());
                Some((texts.collect::<Vec<_>>(), batch.latest_run))
            }
        }
    };
    let running = Some(AgentStatus::Running);
    assert_eq!(read(), Some((vec!["a".to_owned()], running)));
    take_queries();
    assert_eq!((read(), read()), (None, None));
    assert_eq!(
        take_queries().len(),
        2,
        "one stamp each, and no row of T3's"
    );

    say("t", "b", 2);
    assert_eq!(read(), Some((vec!["b".to_owned()], running)));
    say("other", "c", 1);
    assert_eq!(read(), None, "another thread's");
    let runs = "orchestration_v2_projection_runs";
    home.update(runs, ("thread_id", "t"), "status", "completed");
    assert_eq!(read(), Some((vec![], Some(AgentStatus::Completed))));
    assert_eq!(read(), None);
}

#[test]
fn the_first_read_of_an_empty_thread_is_a_change() {
    let home = TestHome::new();
    let database = home.database();
    let mut reader = TranscriptReader::new(id("t"), Arc::default());
    let mut read = || reader.read_changes(&database, Path::new(ATTACHMENTS));
    let empty = Batch {
        items: vec![],
        latest_run: None,
    };
    assert_eq!(read(), Ok(Reading::Changed(empty)));
    assert_eq!(read(), Ok(Reading::Unchanged));
}

#[test]
fn the_sample_threads_read_as_a_chat() {
    let home = SampleHome::build(Layout::Current).unwrap();
    let database = Database::new(home.database(), TestClock::sample());
    let read = |thread| {
        let mut reader = TranscriptReader::new(id(thread), Arc::default());
        reader.read(&database, &home.paths().attachments()).unwrap()
    };
    let maps = read("thread-maps");
    assert_eq!(maps.items.len(), 8);
    assert!(pending_questions(&maps.items).is_some());
    let chat: Vec<_> = maps.items.into_iter().map(|item| item.item).collect();
    let groups = group(&chat, &HashSet::new());
    assert!(groups.len() < chat.len(), "tools are grouped");
}

/// Amendment 1: each thing old captains were called reads as "captain".
#[test]
fn old_captain_messages_read_as_the_captains() {
    let home = SampleHome::build(Layout::Current).unwrap();
    let database = Database::new(home.database(), TestClock::sample());
    let mut reader = TranscriptReader::new(id("thread-captain"), Arc::default());
    let captain = reader.read(&database, &home.paths().attachments()).unwrap();
    let texts: Vec<_> = captain.items.iter().map(|item| message(item).0).collect();
    assert!(texts[0].starts_with("You are the **captain** of the Trailhead board."));
    assert_eq!(texts[1], "[Captain] The sharing card is ready for review.");
    // What the user typed stays as it was.
    let typed = item(
        "u",
        "user_message",
        "completed",
        json!({"createdBy": "user", "text": "[Master] hi"}),
    );
    assert_eq!(message(&typed).0, "[Master] hi");
}

#[test]
fn a_registered_token_is_masked_in_an_approval_wherever_it_is_read() {
    let home = TestHome::new();
    let token = "sample-token-1234";
    // Titles end after 120 characters: in the middle of the token.
    let command = format!("curl {} {token} /tiles", "x".repeat(105));
    let approval = TestItem {
        id: "ask",
        ordinal: 1,
        kind: "approval_request",
        status: "waiting",
        at: "2026-12-07T10:00:00.000Z",
        payload: json!({
            "requestId": "request-1", "requestKind": "command", "prompt": command,
            "reason": format!("It sends {token}."),
        }),
    };
    home.item("t", approval);
    let output = TestItem {
        id: "ran",
        ordinal: 2,
        kind: "command_execution",
        status: "completed",
        at: "2026-12-07T10:00:01.000Z",
        payload: json!({
            "input": "env",
            "output": format!("{} {token}", "y".repeat(OUTPUT_CAP - 8)),
        }),
    };
    home.item("t", output);
    let redactor = Arc::new(Redactor::default());
    redactor.register(token);
    let database = home.database();
    let mut reader = TranscriptReader::new(id("t"), redactor.clone());
    let batch = reader.read(&database, Path::new(ATTACHMENTS)).unwrap();
    let requests = database.waiting_requests(&id("t"), &redactor).unwrap();
    assert_eq!(pending_request(&batch.items), Some(&requests[0]));
    let Form::Approval(form) = &requests[0].form else {
        panic!("{requests:?}")
    };
    assert_eq!(
        form.request.as_str(),
        "request-1",
        "it can still be answered"
    );
    assert!(form.prompt.ends_with("[REDACTED] /tiles"), "{form:?}");
    assert_eq!(form.reason.as_deref(), Some("It sends [REDACTED]."));
    let shown = format!("{:?} {requests:?}", batch.items);
    assert!(!shown.contains("sample-t"), "{shown}");
}

#[test]
fn what_clawban_adds_about_the_inbox_stays_out_of_the_users_bubble() {
    let said = |text: String| {
        let payload = json!({"createdBy": "user", "text": text});
        let sent = item("u", "user_message", "completed", payload);
        let (text, images) = message(&sent);
        let names: Vec<_> = images.iter().map(|image| image.name.clone()).collect();
        (text.to_owned(), names)
    };
    let ask = InboxItem::new(
        "ib-1".into(),
        InboxKind::Decision,
        "Skip session 3?",
        "",
        Timestamp::from_unix(0),
    );
    let note = busy_note(&[&ask], &[]);
    assert!(note.contains("- ib-1 [Decision] Skip session 3?"), "{note}");
    let image = image_marker(Path::new("/tmp/shot.png"));
    let (text, images) = said(format!("can we retry it?\n\n{image}{note}"));
    assert_eq!(text, "can we retry it?");
    assert_eq!(images, ["shot.png"]);
    assert_eq!(said("plain".to_owned()).0, "plain");
}
