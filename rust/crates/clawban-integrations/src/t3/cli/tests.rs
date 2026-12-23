use std::ffi::OsStr;

use clawban_domain::pr::PrState;
use serde_json::{Value, json};

use super::*;
use crate::process::{FakeRunner, Output};
use crate::t3::fixture::id;
use crate::t3::models::OptionValue;

fn output(status: i32, stdout: &str, stderr: &str) -> Output {
    Output {
        status: Some(status),
        stdout: stdout.into(),
        stderr: stderr.into(),
    }
}

fn cli(answer: Result<Output, ProcessError>) -> (Arc<FakeRunner>, Cli) {
    let runner = Arc::new(FakeRunner::always(answer));
    (Arc::clone(&runner), Cli::new(runner))
}

fn says(json: &Value) -> Cli {
    cli(Ok(output(0, &json.to_string(), ""))).1
}

/// The error of a call that ends with `output`.
fn failure(output: Output) -> CliError {
    cli(Ok(output)).1.send(&id("t"), "hi").unwrap_err()
}

fn start_thread(title: Option<&str>, base: Option<&str>, branch: Option<&str>) -> StartThread {
    StartThread {
        project: ProjectId::from("proj-1"),
        title: title.map(str::to_owned),
        prompt: "Fix it".to_owned(),
        base_branch: base.map(str::to_owned),
        branch: branch.map(str::to_owned),
        model: ThreadModel {
            provider: "antigravity".to_owned(),
            model: "gemini-4-neon".to_owned(),
        }
        .into(),
    }
}

#[test]
fn starting_a_thread_passes_the_model_and_its_options() {
    let plain = start_thread(
        Some("[🦞 App] Fix bug"),
        Some("main"),
        Some("clawban/fix-bug"),
    );
    let expected = [
        "thread",
        "start",
        "--json",
        "--title",
        "[🦞 App] Fix bug",
        "--worktree",
        "main",
        "--branch",
        "clawban/fix-bug",
        "--provider",
        "antigravity",
        "--model",
        "gemini-4-neon",
        "proj-1",
        "-",
    ];
    assert_eq!(plain.args(), expected);

    let mut bare = start_thread(None, None, None);
    let level = OptionValue::Choice("xhigh".to_owned());
    bare.model.set_option("thought_level", level);
    bare.model.set_option("fastMode", OptionValue::Switch(true));
    bare.model
        .set_option("thinking", OptionValue::Switch(false));
    let expected = [
        "thread",
        "start",
        "--json",
        "--provider",
        "antigravity",
        "--model",
        "gemini-4-neon",
        "--option",
        "thought_level=xhigh",
        "--option",
        "fastMode=true",
        "--option",
        "thinking=false",
        "proj-1",
        "-",
    ];
    assert_eq!(bare.args(), expected);

    let (runner, cli) = cli(Ok(output(
        0,
        r#"{"threadId":"mcp:a","link":"https://x/y"}"#,
        "",
    )));
    let started = cli.start(&plain).unwrap();
    assert_eq!(
        (started.id, started.link.as_deref()),
        (id("mcp:a"), Some("https://x/y"))
    );
    let call = &runner.calls()[0];
    assert_eq!(call.tool, Tool::T3);
    assert_eq!(
        call.stdin.as_deref(),
        Some(b"Fix it".as_slice()),
        "not on the command line"
    );
}

#[test]
fn a_started_threads_id_keeps_its_prefix() {
    let uuid = "3f2b8c1e-0a4d-4c6b-9e57-1d2a3b4c5d6e";
    let prefixed = format!("mcp:{uuid}");
    let started = |output: &str| started_thread(output).map(|thread| thread.id.to_string());
    let json = json!({"thread": {"id": "inner"}, "threadId": prefixed}).to_string();
    assert_eq!(started(&json), Some(prefixed.clone()));
    assert_eq!(
        started(&json!({"thread": {"id": "inner"}}).to_string()).as_deref(),
        Some("inner")
    );
    assert_eq!(
        started(&format!("Started thread {prefixed} ok")),
        Some(prefixed)
    );
    assert_eq!(started(&format!("id {uuid}")).as_deref(), Some(uuid));
    assert_eq!(started("nothing"), None);
}

#[test]
fn the_last_used_model_is_the_newest_threads_that_has_one() {
    let list = r#"[{"threadId":"a"},{"threadId":"b","providerInstanceId":"codex","model":"gpt-x"},{"threadId":"c","providerInstanceId":"claudeAgent","model":"m"}]"#;
    let codex = ThreadModel {
        provider: "codex".to_owned(),
        model: "gpt-x".to_owned(),
    };
    assert_eq!(last_used_model(list), Some(codex));
    assert_eq!(last_used_model("[]"), None);
    assert_eq!(last_used_model("garbage"), None);
}

#[test]
fn reads_a_list_of_threads() {
    let list = json!([
        {"threadId": "mcp:AAA-1", "projectId": "proj-1", "title": "[🦞 Trailhead] Fix login", "status": "running",
         "link": "https://app.t3.codes/threads/mcp:AAA-1", "settled": false, "parentThreadId": null,
         "pullRequests": [{"number": 7, "repository": "acme/trailhead", "state": "open",
                           "url": "https://github.com/acme/trailhead/pull/7"}, {"number": 8}],
         "createdAt": "2026-12-01T10:00:00.000Z", "updatedAt": "2026-12-02T11:30:00.500Z"},
        {"threadId": "bbb", "title": "  ", "status": "something-new", "parentThreadId": "mcp:AAA-1", "settled": true},
        {"threadId": "ccc", "title": "[👑 master]: Trailhead", "status": "idle"},
        {"title": "no id"},
        {"threadId": ""},
    ]);
    let threads = thread_list(&list.to_string()).unwrap();
    let ids: Vec<_> = threads.iter().map(|thread| thread.id.as_str()).collect();
    assert_eq!(ids, ["mcp:AAA-1", "bbb", "ccc"]);
    let a = &threads[0];
    assert_eq!(a.title, "[🦞 Trailhead] Fix login");
    assert_eq!(
        (a.status, a.settled, &a.parent),
        (AgentStatus::Running, Some(false), &None)
    );
    assert_eq!(a.project, Some(ProjectId::from("proj-1")));
    assert_eq!(
        a.link.as_deref(),
        Some("https://app.t3.codes/threads/mcp:AAA-1")
    );
    assert_eq!(a.pull_requests.len(), 1, "one has no address");
    assert_eq!(
        (a.pull_requests[0].number, a.pull_requests[0].state),
        (7, Some(PrState::Open))
    );
    assert_eq!(a.created_at, "2026-12-01T10:00:00Z".parse().ok());
    assert!(a.updated_at.is_some());
    let b = &threads[1];
    assert_eq!(
        (b.title.as_str(), b.status, b.settled),
        ("Untitled", AgentStatus::Unknown, Some(true))
    );
    assert_eq!((&b.project, &b.parent), (&None, &Some(id("mcp:AAA-1"))));
    assert_eq!(threads[2].title, "[⚓ captain]: Trailhead");
    assert_eq!(thread_list("not json"), None);
    assert_eq!(thread_list(r#"{"threadId": "x"}"#), None);
}

#[test]
fn lists_every_project_newest_first_and_keeps_the_errors() {
    let runner = FakeRunner::new(|call| {
        let at = |seconds: i64| Timestamp::from_unix(seconds).to_string();
        let json = match call.args[3].to_str().unwrap() {
            "p1" => {
                json!([{"threadId": "old", "updatedAt": at(10)}, {"threadId": "new", "updatedAt": at(30)}])
            }
            "p2" => {
                json!([{"threadId": "mid", "updatedAt": at(20), "projectId": "explicit"}, {"threadId": "undated"}])
            }
            _ => return Ok(output(1, "", "")),
        };
        Ok(output(0, &json.to_string(), ""))
    });
    let cli = Cli::new(Arc::new(runner));
    let project = |id: &str, title: &str| T3Project {
        id: ProjectId::from(id),
        title: title.to_owned(),
        workspace_root: "/a".to_owned(),
    };
    let projects = [
        project("p1", "One"),
        project("p2", "Two"),
        project("p3", "Broken"),
    ];
    let listing = cli.all_threads(&projects);
    let threads: Vec<_> = listing
        .threads
        .iter()
        .map(|t| (t.id.as_str(), t.project.as_ref().unwrap().as_str()))
        .collect();
    assert_eq!(
        threads,
        [
            ("new", "p1"),
            ("mid", "explicit"),
            ("old", "p1"),
            ("undated", "p2")
        ]
    );
    let failed = CliError::Failed("t3 exited with 1".to_owned());
    assert_eq!(listing.errors, [("Broken".to_owned(), failed)]);
    assert_eq!(cli.all_threads(&[]), ThreadListing::default());
}

#[test]
fn reads_a_conversation() {
    let cli = says(&json!({
        "thread": {"title": "Clawban master: Trailhead", "status": "completed", "pendingRequestCount": 2,
                   "branch": "b", "settled": true, "providerInstanceId": "codex", "model": "gpt-x"},
        "messages": [
            {"role": "user", "text": "[Master] Go on.", "createdAt": "2026-12-07T10:00:00.000Z"},
            {"role": "assistant", "text": "[Master] is what they said."},
            {"role": "user", "text": "Thanks"},
        ],
    }));
    let (thread, messages) = cli.conversation(&id("t"), 3, &Redactor::default()).unwrap();
    assert_eq!(thread.title.as_deref(), Some("[⚓ captain]: Trailhead"));
    assert_eq!(
        (thread.status, thread.pending_request_count),
        (AgentStatus::Completed, 2)
    );
    assert_eq!(
        thread.last_message.as_deref(),
        Some("[Master] is what they said.")
    );
    assert_eq!(thread.model.unwrap().model.model, "gpt-x");
    let texts: Vec<_> = messages
        .iter()
        .map(|m| (m.by_agent, m.text.as_str()))
        .collect();
    let expected = [
        (false, "[Captain] Go on."),
        (true, "[Master] is what they said."),
        (false, "Thanks"),
    ];
    assert_eq!(texts, expected);
    assert_eq!(messages[0].at, "2026-12-07T10:00:00Z".parse().ok());
}

#[test]
fn a_conversation_comes_without_registered_secrets() {
    let said = "The key is sample-key.";
    let cli = says(&json!({
        "thread": {"status": "completed"},
        "messages": [{"role": "user", "text": said}, {"role": "assistant", "text": said}],
    }));
    let redactor = Redactor::default();
    redactor.register("sample-key");
    let (thread, messages) = cli.conversation(&id("t"), 3, &redactor).unwrap();
    let texts = messages.iter().map(|m| &m.text);
    for text in texts.chain(&thread.last_message) {
        assert_eq!(text, "The key is [REDACTED].");
    }
    assert_eq!(messages.len(), 2);
}

#[test]
fn a_thread_that_is_gone_is_missing() {
    let (_, cli) = cli(Ok(output(1, "", "Thread t was not found")));
    let (thread, messages) = cli.conversation(&id("t"), 3, &Redactor::default()).unwrap();
    assert_eq!(thread.status, AgentStatus::Missing);
    assert!(messages.is_empty());
}

#[test]
fn errors_say_what_to_do() {
    let (_, missing) = cli(Err(ProcessError::NotInstalled(Tool::T3)));
    let error = missing.send(&id("t"), "hi").unwrap_err();
    assert_eq!(
        error.to_string(),
        "T3 Code's CLI isn't installed at ~/.t3/bin/t3. Open T3 Code once to install it."
    );
    assert_eq!(failure(output(1, "no", " bad \n")).to_string(), "bad");
    assert_eq!(failure(output(1, "no", "")).to_string(), "no");
    assert_eq!(failure(output(3, "", "")).to_string(), "t3 exited with 3");
    let down = failure(output(1, "", "connect ECONNREFUSED"));
    assert_eq!(down.to_string(), "connect ECONNREFUSED Is T3 Code running?");
    let odd = says(&json!([]))
        .conversation(&id("t"), 1, &Redactor::default())
        .unwrap_err();
    assert_eq!(odd.to_string(), "Unexpected output from t3 thread show: []");
}

#[test]
fn a_token_never_gets_into_an_error() {
    let (runner, issues) = cli(Ok(output(0, "sample-token\n", "")));
    assert_eq!(issues.issue_token().unwrap().expose(), "sample-token");
    let call = &runner.calls()[0];
    assert!(
        call.args
            .iter()
            .any(|arg| arg == OsStr::new("orchestration:operate"))
    );

    for odd in ["", "two words"] {
        let error = cli(Ok(output(0, odd, ""))).1.issue_token().unwrap_err();
        assert_eq!(error, CliError::NoToken);
    }
    let late = ProcessError::TimedOut {
        tool: Tool::T3,
        after: TIMEOUT,
        partial: Box::new(output(0, "sample-token", "")),
    };
    let error = cli(Err(late)).1.issue_token().unwrap_err();
    assert!(!format!("{error:?} {error}").contains("sample-token"));
}

#[test]
fn a_listed_thread_becomes_one_a_card_can_be_made_from() {
    let listed = ThreadSummary {
        id: id("mcp:th-1"),
        title: "Fix the map".to_owned(),
        status: AgentStatus::Running,
        link: Some("t3-thread://th-1".to_owned()),
        project: Some("proj-1".into()),
        pull_requests: vec![],
        settled: None,
        created_at: Some(Timestamp::from_unix(1)),
        updated_at: Some(Timestamp::from_unix(2)),
        parent: Some(id("th-0")),
    };
    let expected = threads::ThreadSummary {
        id: id("mcp:th-1"),
        title: "Fix the map".to_owned(),
        status: AgentStatus::Running,
        link: Some("t3-thread://th-1".to_owned()),
        created_at: Some(Timestamp::from_unix(1)),
        updated_at: Some(Timestamp::from_unix(2)),
        project_id: Some("proj-1".into()),
        pull_requests: vec![],
        settled: false,
        parent: Some(id("th-0")),
    };
    assert_eq!(threads::ThreadSummary::from(listed.clone()), expected);

    let settled = ThreadSummary {
        settled: Some(true),
        ..listed
    };
    assert!(threads::ThreadSummary::from(settled).settled);
}
