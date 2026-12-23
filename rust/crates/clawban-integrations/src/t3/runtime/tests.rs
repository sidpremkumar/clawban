use std::sync::Arc;

use clawban_domain::board::workspace::{OptionSelection, OptionValue, ThreadModel};
use clawban_domain::card::agent::RequestKind;
use clawban_domain::ids::BoardId;
use clawban_domain::secrets::Redacted;
use serde_json::{Value, json};

use super::*;
use crate::http::fake::FakeHttp;
use crate::process::{FakeRunner, Output};
use crate::t3::cli::Cli;
use crate::t3::db::Database;
use crate::t3::db::sample::{Layout, SampleHome};
use crate::t3::fixture::{TestClock, TestHome, id};
use crate::t3::paths::T3Paths;
use crate::t3::server::TokenStore;

struct NoToken;

impl TokenStore for NoToken {
    fn load(&self) -> Option<Redacted<String>> {
        None
    }

    fn save(&self, _: &Redacted<String>) -> Result<(), String> {
        Err("read only".to_owned())
    }
}

struct Setup {
    runtime: T3Runtime,
    redactor: Arc<Redactor>,
    runner: Arc<FakeRunner>,
    clock: Arc<TestClock>,
}

/// A runtime on `paths` whose CLI prints what `says` returns.
fn setup(paths: T3Paths, says: impl Fn(&[String]) -> Value + Send + Sync + 'static) -> Setup {
    let runner = Arc::new(FakeRunner::new(move |call| {
        let args: Vec<_> = call
            .args
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        Ok(Output {
            status: Some(0),
            stdout: says(&args).to_string().into(),
            stderr: Vec::new(),
        })
    }));
    let clock = TestClock::sample();
    let server = Server {
        database: Arc::new(Database::new(paths.database(), Arc::clone(&clock) as _)),
        paths,
        http: FakeHttp::always(200, "{}"),
        tokens: Arc::new(NoToken),
        cli: Cli::new(Arc::clone(&runner) as _),
        clock: Arc::clone(&clock) as _,
        pause: Arc::new(|_| {}),
    };
    let redactor = Arc::<Redactor>::default();
    Setup {
        runtime: T3Runtime::new(server, redactor.clone()),
        redactor,
        runner,
        clock,
    }
}

fn shows(status: &str, said: &str) -> Value {
    json!({"thread": {"status": status, "title": "T"}, "messages": [{"role": "assistant", "text": said}]})
}

/// A home whose thread `t` has one run with `status`.
fn home(status: &str) -> TestHome {
    let home = TestHome::new();
    home.thread("t", json!({"title": "T"}));
    home.run("t", 1, status, json!({}));
    home
}

fn agent(thread: &str) -> CardAgent {
    CardAgent::new(thread, AgentStatus::Running, Timestamp::from_unix(0))
}

#[test]
fn the_cli_is_asked_only_every_five_minutes() {
    let home = home("completed");
    let t3 = setup(home.paths(), |_| shows("completed", "Done."));
    let read = |after| {
        t3.clock.advance(Span::seconds(after));
        assert_eq!(
            t3.runtime.snapshot(&id("t")).unwrap().status,
            AgentStatus::Completed
        );
        t3.runner.calls().len()
    };
    assert_eq!(read(0), 1, "the first read is checked");
    assert_eq!(read(10), 1);
    assert_eq!(read(190), 1);
    assert_eq!(read(101), 2);
    let counts = ReadCounts {
        database: 2,
        cli: 2,
        disagreements: 0,
    };
    assert_eq!(t3.runtime.read_counts(), counts);
}

#[test]
fn a_thread_nobody_reads_any_more_is_forgotten() {
    let t3 = setup(home("completed").paths(), |_| shows("completed", "Done."));
    let known = |thread| {
        t3.runtime.snapshot(&id(thread)).unwrap();
        t3.runtime.reads().threads.len()
    };
    assert_eq!((known("t"), known("another")), (1, 2));
    t3.clock.advance(CROSS_CHECK_EVERY);
    assert_eq!(known("another"), 1);
}

/// The database has no messages, so the end of a run has to come from the CLI: Clawban quotes what the agent said last.
#[test]
fn the_cli_is_asked_when_the_status_changes() {
    let home = Arc::new(home("running"));
    let database = home.database();
    let t3 = setup(home.paths(), move |_| {
        match database.latest_run_status(&id("t")).unwrap() {
            Some(AgentStatus::Running) => shows("running", "Checking one detail first."),
            _ => shows("completed", "Here's the plan."),
        }
    });
    let read = || {
        t3.clock.advance(Span::seconds(10));
        t3.runtime.status(&agent("t")).unwrap()
    };
    read();
    read();
    assert_eq!(t3.runner.calls().len(), 1);
    home.update(
        "orchestration_v2_projection_runs",
        ("thread_id", "t"),
        "status",
        "completed",
    );
    assert_eq!(read().last_message.as_deref(), Some("Here's the plan."));
    assert_eq!(t3.runner.calls().len(), 2);
    read();
    assert_eq!(t3.runner.calls().len(), 2);
}

#[test]
fn a_lasting_disagreement_does_not_ask_the_cli_every_time() {
    let home = home("completed");
    let t3 = setup(home.paths(), |_| shows("running", ""));
    for _ in 0..3 {
        t3.runtime.snapshot(&id("t")).unwrap();
        t3.clock.advance(Span::seconds(10));
    }
    assert_eq!(t3.runner.calls().len(), 1);
}

#[test]
fn the_cli_is_trusted_when_the_database_cannot_say_or_disagrees() {
    let home = home("completed");
    let t3 = setup(home.paths(), |_| shows("running", ""));
    let read = |thread| t3.runtime.snapshot(&id(thread)).unwrap().status;
    assert_eq!(read("not in the database"), AgentStatus::Running);
    assert_eq!(t3.runtime.read_counts().disagreements, 0);
    assert_eq!(read("t"), AgentStatus::Running);
    assert_eq!(t3.runtime.read_counts().disagreements, 1);
}

#[test]
fn a_status_has_the_open_request_and_background_work() {
    let home = SampleHome::build(Layout::Current).unwrap();
    let t3 = setup(home.paths(), |args| match args.last().map(String::as_str) {
        Some("thread-sharing") => shows("completed", "Shared."),
        _ => shows("waiting", "Which?"),
    });
    let status = |thread| t3.runtime.status(&agent(thread)).unwrap();
    let maps = status("thread-maps");
    assert_eq!(maps.waiting_kind, Some(RequestKind::Question));
    assert_eq!(maps.waiting_request.as_deref(), Some("Storage limit"));
    let sharing = status("thread-sharing");
    assert_eq!(sharing.background_work.as_deref(), Some("Watching PR #42"));
    assert_eq!(sharing.waiting_kind, None);
    assert_eq!(sharing.runtime, RuntimeKind::T3);
}

fn start(use_worktree: bool, model: Option<ThreadModel>) -> StartRequest {
    StartRequest {
        card: None,
        board: BoardId::from_bytes([1; 16]),
        board_name: "Trailhead".to_owned(),
        title: None,
        prompt: "Go".to_owned(),
        base_branch: Some("main".to_owned()),
        branch: Some("sample/go".to_owned()),
        use_worktree,
        start_in: StartIn::T3 {
            project: ProjectId::from("project-trailhead"),
            model,
            options: Vec::new(),
        },
        allow_slash_passthrough: false,
    }
}

#[test]
fn a_new_thread_without_a_model_gets_the_projects() {
    let home = SampleHome::build(Layout::Current).unwrap();
    let t3 = setup(
        home.paths(),
        |_| json!({"threadId": "mcp:new", "link": "https://x/y"}),
    );
    let started = t3.runtime.start(&start(true, None)).unwrap();
    assert_eq!(
        (started.thread, started.link.as_deref()),
        (id("mcp:new"), Some("https://x/y"))
    );
    let codex = ThreadModel {
        provider: "codex".to_owned(),
        model: "gpt-x".to_owned(),
    };
    t3.runtime.start(&start(false, Some(codex))).unwrap();
    let calls = t3.runner.calls();
    let args = |call: usize| -> String {
        let args: Vec<_> = calls[call]
            .args
            .iter()
            .map(|a| a.to_string_lossy())
            .collect();
        args.join(" ")
    };
    assert_eq!(
        args(0),
        "thread start --json --worktree main --branch sample/go --provider claudeAgent --model claude-opus-5-5 \
         --option effort=high project-trailhead -"
    );
    assert_eq!(
        args(1),
        "thread start --json --provider codex --model gpt-x project-trailhead -"
    );
}

#[test]
fn a_chosen_reasoning_level_or_switch_reaches_t3() {
    let home = SampleHome::build(Layout::Current).unwrap();
    let t3 = setup(home.paths(), |_| json!({"threadId": "new"}));
    let args = |model: Option<ThreadModel>, id: &str, value: OptionValue| {
        let mut request = start(false, model);
        if let StartIn::T3 { options, .. } = &mut request.start_in {
            options.push(OptionSelection {
                id: id.to_owned(),
                value,
            });
        }
        t3.runtime.start(&request).unwrap();
        let args = t3.runner.calls().pop().unwrap().args;
        let args: Vec<_> = args.iter().map(|arg| arg.to_string_lossy()).collect();
        args.join(" ")
    };
    let level = |level: &str| OptionValue::Choice(level.to_owned());
    assert_eq!(
        args(None, "effort", level("low")),
        "thread start --json --provider claudeAgent --model claude-opus-5-5 --option effort=low project-trailhead -",
        "in place of the project's own level"
    );
    let codex = ThreadModel {
        provider: "codex".to_owned(),
        model: "gpt-x".to_owned(),
    };
    assert_eq!(
        args(Some(codex), "effort", level("high")),
        "thread start --json --provider codex --model gpt-x --option effort=high project-trailhead -"
    );
    let haiku = ThreadModel {
        provider: "claudeAgent".to_owned(),
        model: "claude-haiku-4-5".to_owned(),
    };
    for (on, says) in [(true, "true"), (false, "false")] {
        let thinking = [OptionSelection {
            id: "thinking".to_owned(),
            value: OptionValue::Switch(on),
        }];
        let project = ProjectId::from("project-trailhead");
        let selection = t3.runtime.selection(&project, Some(&haiku), &thinking);
        assert_eq!(selection.options, thinking, "still a switch, not a choice");
        assert_eq!(
            args(Some(haiku.clone()), "thinking", OptionValue::Switch(on)),
            format!(
                "thread start --json --provider claudeAgent --model claude-haiku-4-5 --option thinking={says} \
                 project-trailhead -"
            )
        );
    }
}

#[test]
fn a_project_without_a_model_gets_the_last_used() {
    let home = TestHome::new();
    let t3 = setup(home.paths(), |args| match args[1].as_str() {
        "list" => json!([{"threadId": "a", "providerInstanceId": "codex", "model": "gpt-x"}]),
        _ => json!({"threadId": "new"}),
    });
    t3.runtime.start(&start(false, None)).unwrap();
    let last = t3.runner.calls().pop().unwrap();
    assert!(last.args.iter().any(|arg| arg == "gpt-x"));
}

#[test]
fn it_is_installed_once_its_command_can_run() {
    let home = TestHome::new();
    let t3 = setup(home.paths(), |_| Value::Null);
    assert!(!t3.runtime.is_installed());
    home.write("bin/t3", "#!/bin/sh\n");
    assert!(!t3.runtime.is_installed());
    let launcher = home.paths().launcher();
    std::fs::set_permissions(launcher, PermissionsExt::from_mode(0o755)).unwrap();
    assert!(t3.runtime.is_installed());
    assert_eq!(t3.runtime.kind(), RuntimeKind::T3);
    assert!(t3.runtime.capabilities().contains(&Capability::SteerSend));
}

#[test]
fn messages_and_settling_go_through() {
    let home = home("completed");
    let t3 = setup(home.paths(), |_| shows("completed", "Done."));
    let messages = t3
        .runtime
        .read(&agent("t"), ReadRequest { limit: 5 })
        .unwrap();
    assert_eq!(messages[0].text, "Done.");
    let message = SendRequest {
        message: "More".to_owned(),
        automated: true,
    };
    t3.runtime.send(&agent("t"), &message).unwrap();
    let sent = t3.runner.calls().pop().unwrap();
    assert_eq!(sent.stdin.as_deref(), Some(b"More".as_slice()));
    let settle = SettleRequest {
        settled: true,
        remove_worktree: false,
    };
    let refused = t3.runtime.settle(&agent("t"), settle).unwrap_err();
    assert!(refused.to_string().contains("isn't connected to T3"));
}

#[test]
fn a_registered_token_in_what_a_card_waits_for_is_masked() {
    let home = SampleHome::build(Layout::Current).unwrap();
    let t3 = setup(home.paths(), |_| shows("waiting", "May I?"));
    let title = || {
        let read = t3.runtime.status(&agent("thread-cleanup")).unwrap();
        read.waiting_request.unwrap()
    };
    assert_eq!(title(), "Approve: rm -rf build/old-photos");
    t3.redactor.register("old-photos");
    assert_eq!(title(), "Approve: rm -rf build/[REDACTED]");
}

#[test]
fn a_registered_token_in_what_an_agent_said_is_masked() {
    let home = home("completed");
    let t3 = setup(home.paths(), |_| shows("completed", "It is sample-key."));
    t3.redactor.register("sample-key");
    let state = t3.runtime.status(&agent("t")).unwrap();
    assert_eq!(state.last_message.unwrap(), "It is [REDACTED].");
    let read = t3.runtime.read(&agent("t"), ReadRequest { limit: 5 });
    assert_eq!(read.unwrap()[0].text, "It is [REDACTED].");
}
