use clawban_domain::card::agent::{AgentStatus, CardAgent};
use clawban_domain::time::Timestamp;
use serde_json::{Value, json};

use super::*;
use crate::t3::db::sample::SAMPLE_NOW;
use crate::t3::fixture::{TestHome, id};

fn thread(prs: Value) -> String {
    json!({"id": "t-1", "pullRequests": prs}).to_string()
}

fn pr(number: u64, state: &str, source: &str, is_watched: bool) -> Value {
    let mut pr = json!({"number": number, "source": source, "snapshot": {"state": state}});
    if is_watched {
        pr["watch"] = json!({"startedAt": "2026-12-07T13:44:52.223Z", "owedChecks": ["Review"]});
    }
    pr
}

fn watched(number: u64) -> Value {
    pr(number, "open", "created", true)
}

fn provider(tasks: Value) -> String {
    json!({"id": "pt-1", "pendingBackgroundTasks": tasks}).to_string()
}

fn label(thread: &str, providers: &[&str], subagents: &[&str]) -> Option<String> {
    Holds {
        thread: Document::parse(thread).unwrap_or_default(),
        providers: providers
            .iter()
            .filter_map(|p| Document::parse(p))
            .collect(),
        subagents: subagents.iter().map(|title| (*title).to_owned()).collect(),
    }
    .label()
}

#[test]
fn a_watched_pull_request_is_named() {
    let one = label(&thread(json!([watched(25292)])), &[], &[]);
    assert_eq!(one.as_deref(), Some("Watching PR #25292"));
    let some = json!([watched(1), pr(2, "open", "created", false), watched(3)]);
    let some = label(&thread(some), &[], &[]);
    assert_eq!(some.as_deref(), Some("Watching PRs #1, #3"));
}

#[test]
fn merged_dismissed_or_unwatched_pull_requests_do_not_hold() {
    for pr in [
        pr(1, "merged", "created", true),
        pr(1, "open", "stack-dismissed", true),
        pr(1, "open", "created", false),
        json!({"number": 4, "source": "created", "snapshot": {"state": "open"}, "watch": null}),
    ] {
        assert_eq!(label(&thread(json!([pr])), &[], &[]), None, "{pr}");
    }
    assert_eq!(label(&thread(json!([])), &[], &[]), None);
}

#[test]
fn missing_or_broken_payloads_hold_nothing() {
    assert_eq!(label("", &[], &[]), None);
    assert_eq!(label("not json", &["{", "[]"], &[]), None);
    let database = TestHome::new().database();
    assert!(
        database.background_work(&id("mcp:no-such-thread")).is_err(),
        "its home is gone"
    );
    let home = TestHome::new();
    assert_eq!(
        home.database().background_work(&id("mcp:no-such-thread")),
        Ok(None)
    );
}

#[test]
fn awaited_tasks_hold_and_plain_commands_do_not() {
    let plain = provider(json!([
        {"taskId": "a", "kind": "command", "description": "npm run dev"},
        {"taskId": "b", "kind": "monitor", "description": "tail logs"},
    ]));
    assert_eq!(label("", &[&plain], &[]), None);
    let awaited = provider(json!([
        {"taskId": "a", "kind": "command", "description": "npm run dev"},
        {"taskId": "b", "kind": "command", "description": "  Waiting for CI  ", "awaited": true},
    ]));
    assert_eq!(
        label("", &[&awaited], &[]).as_deref(),
        Some("Waiting for CI")
    );
    let nameless = provider(json!([{"taskId": "c", "kind": "monitor", "awaited": true}]));
    let fallback = Some("Background task running".to_owned());
    assert_eq!(label("", &[&nameless], &[]), fallback);
}

#[test]
fn subagent_and_background_tasks_hold() {
    let task = |task: Value| provider(json!([task]));
    let review = task(json!({"taskId": "s", "kind": "subagent", "description": "Review the diff"}));
    assert_eq!(
        label("", &[&review], &[]).as_deref(),
        Some("Review the diff")
    );
    let bare = task(json!({"taskId": "s", "kind": "subagent"}));
    assert_eq!(
        label("", &[&bare], &[]).as_deref(),
        Some("Subagent running")
    );
    let background = task(json!({"taskId": "x", "kind": "background_task"}));
    let background = label("", &[&background], &[]);
    assert_eq!(background.as_deref(), Some("Background task running"));
    let both = label(&thread(json!([watched(9)])), &[&review], &[]);
    assert_eq!(both.as_deref(), Some("Watching PR #9"));
}

#[test]
fn running_subagents_hold() {
    let two = ["Triage findings 11-20", "Triage findings 21-30"];
    let empty = provider(json!([]));
    assert_eq!(
        label("", &[&empty], &two).as_deref(),
        Some("2 subagents: Triage findings 11-20, Triage findings 21-30")
    );
    assert_eq!(
        label("", &[], &["Review"]).as_deref(),
        Some("Subagent: Review")
    );
    assert_eq!(label("", &[], &[""]).as_deref(), Some("Subagent running"));
    assert_eq!(
        label("", &[], &["", " "]).as_deref(),
        Some("2 subagents running")
    );
    let watching = label(&thread(json!([watched(9)])), &[], &two);
    assert_eq!(watching.as_deref(), Some("Watching PR #9"));
    let other = json!([{"taskId": "x", "kind": "background_task", "description": "Other"}]);
    let both = label("", &[&provider(other)], &["Review"]);
    assert_eq!(both.as_deref(), Some("Subagent: Review"));
}

#[test]
fn subagents_block_your_turn() {
    let mut agent = CardAgent::new("t-1", AgentStatus::Completed, Timestamp::from_unix(0));
    assert!(agent.finished_awaiting_user());
    agent.background_work = subagent_label(&["Triage findings 21-30".to_owned()]);
    assert!(!agent.finished_awaiting_user());
    assert!(agent.is_working());
}

#[test]
fn a_subagent_that_stopped_moving_no_longer_holds() {
    let home = TestHome::new();
    home.thread("t", json!({}));
    let subagent = |name: &str, status: &str, at: Timestamp| {
        home.insert(
            "orchestration_v2_projection_subagents",
            json!({"subagent_id": name, "thread_id": "t", "status": status, "started_at": at.to_string(),
                   "updated_at": at.to_string(), "payload_json": {"title": name}}),
        );
    };
    subagent("Crashed", "running", SAMPLE_NOW - Span::hours(13));
    subagent("Done", "completed", SAMPLE_NOW);
    assert_eq!(home.database().background_work(&id("t")), Ok(None));
    subagent("Review", "running", SAMPLE_NOW - Span::minutes(1));
    let work = home.database().background_work(&id("t")).unwrap();
    assert_eq!(work.as_deref(), Some("Subagent: Review"));
}

#[test]
fn only_the_active_provider_counts() {
    let home = TestHome::new();
    home.insert(
        "orchestration_v2_projection_threads",
        json!({"thread_id": "t", "active_provider_thread_id": "new", "payload_json": {}}),
    );
    let task = |name: &str| json!([{"taskId": name, "awaited": true, "description": name}]);
    for name in ["old", "new"] {
        home.insert(
            "orchestration_v2_projection_provider_threads",
            json!({"provider_thread_id": name, "thread_id": "t",
                   "payload_json": {"pendingBackgroundTasks": task(name)}}),
        );
    }
    let work = home.database().background_work(&id("t")).unwrap();
    assert_eq!(work.as_deref(), Some("new"));
}
