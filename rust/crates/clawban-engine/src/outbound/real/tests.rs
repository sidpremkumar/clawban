//! What T3's server hears of each act, from the gate through the real hands. The server is a fake that speaks T3's
//! protocol, and the threads are in a sample of T3's database.

use std::sync::Mutex;

use clawban_domain::agent_runtime::{RexCli, RuntimeRegistry};
use clawban_domain::board::workspace::ThreadModel;
use clawban_domain::pr::action::{Context, expand};
use clawban_domain::secrets::Redacted;
use clawban_integrations::http::UreqClient;
use clawban_integrations::process::{FakeRunner, Output, ProcessRunner, Tool};
use clawban_integrations::rex::hooks::{ConfigFiles, HookInstaller};
use clawban_integrations::t3::cli::Cli;
use clawban_integrations::t3::command::{Answer as Said, RequestId, RunId};
use clawban_integrations::t3::db::Database;
use clawban_integrations::t3::db::sample::{Layout, SampleHome};
use clawban_integrations::t3::models::{ModelSelection, OptionSelection, OptionValue};
use clawban_integrations::t3::requests::{
    Approval, ApprovalOption, Form, Question, Questions, RequestKind, SecretPrompt,
};
use clawban_integrations::t3::server::{ServerError, TokenStore};
use clawban_integrations::t3::ws::fake::{FakeServer, TOKEN};
use rusqlite::Connection;
use serde_json::{Value, json};

use super::*;
use crate::outbound::live::{Origin, Permit};
use crate::outbound::{Answer, Asker, Outbound, OutboundError};
use crate::ports::CliStatus;
use crate::ports::fakes::{FakeClis, Fakes};
use crate::testing::T0;

#[derive(Default)]
struct Token(Mutex<Option<String>>);

impl TokenStore for Token {
    fn load(&self) -> Option<Redacted<String>> {
        self.0.lock().unwrap().clone().map(Redacted::new)
    }

    fn save(&self, token: &Redacted<String>) -> Result<(), String> {
        *self.0.lock().unwrap() = Some(token.expose().clone());
        Ok(())
    }
}

/// Thread "t" with run "t-1" at work and "t-2" and "t-3" queued behind it, and the way to it.
struct Desk {
    _home: SampleHome,
    out: Outbound,
    server: FakeServer,
    cli: Arc<FakeRunner>,
}

impl Desk {
    /// T3's server hears `calls` calls.
    fn new(calls: usize) -> Self {
        Self::with(calls, Some(TOKEN))
    }

    fn with(calls: usize, token: Option<&str>) -> Self {
        let home = SampleHome::build(Layout::Current).unwrap();
        let db = Connection::open(home.database()).unwrap();
        let table = "orchestration_v2_projection";
        db.execute_batch(&format!(
            r#"INSERT INTO {table}_threads (thread_id, payload_json) VALUES ('t', '{{}}');
               INSERT INTO {table}_messages (message_id, payload_json) VALUES ('m-2', '{{"text":"Look"}}');
               INSERT INTO {table}_messages (message_id, payload_json) VALUES ('m-3', '{{"text":"Wait"}}');
               INSERT INTO {table}_runs (run_id, thread_id, ordinal, status, payload_json) VALUES
                 ('t-1', 't', 1, 'running', '{{}}'),
                 ('t-2', 't', 2, 'queued', '{{"userMessageId":"m-2","queuePosition":2}}'),
                 ('t-3', 't', 3, 'queued', '{{"userMessageId":"m-3","queuePosition":3}}');"#
        ))
        .unwrap();
        let db = Mutex::new(db);
        let server = FakeServer::accepting(calls);
        let runtime = json!({"host": "127.0.0.1", "port": server.port()});
        std::fs::write(home.paths().server_runtime(), runtime.to_string()).unwrap();

        let clock = Fakes::at(T0).clock;
        let cli = Arc::new(FakeRunner::always(Ok(Output {
            status: Some(0),
            stdout: TOKEN.into(),
            stderr: Vec::new(),
        })));
        let runner: Arc<dyn ProcessRunner> = cli.clone();
        let hands = RealHands::new(RealHandsParts {
            runtimes: Arc::new(RuntimeRegistry::default),
            t3: Server {
                paths: home.paths(),
                http: Arc::new(UreqClient::new()),
                tokens: Arc::new(Token(Mutex::new(token.map(str::to_owned)))),
                database: Arc::new(Database::new(home.database(), clock.clone())),
                cli: Cli::new(runner.clone()),
                clock: clock.clone(),
                // T3 stops the turn and starts the next one while Clawban waits.
                pause: Arc::new(move |_| {
                    let done = "UPDATE orchestration_v2_projection_runs SET status = 'completed'";
                    db.lock().unwrap().execute(done, []).unwrap();
                }),
            },
            rex: Arc::new(|| None),
            github: Arc::new(Client::new(runner.clone(), clock.clone())),
            worktrees: Worktrees::new(runner.clone(), "/nowhere"),
            programs: runner,
            linear: Arc::new(|| None),
            clock: clock.clone(),
        });
        let app = Arc::new(crate::outbound::fakes::FakeApp::default());
        let permit = Permit::ask(Arc::new(|| Origin::Own), app).unwrap();
        Self {
            _home: home,
            out: Outbound::live(Arc::new(hands), permit, clock),
            server,
            cli,
        }
    }

    /// Does it, and returns what T3 heard: the payload of each call, without the ids Clawban makes up.
    fn hears(self, act: &ThreadAct) -> Vec<Value> {
        let done = self.out.change_thread(&"t".into(), act, Asker::User);
        assert_eq!(done, Ok(Answer::Done(())));
        self.heard()
    }

    fn hears_answer(self, form: Form, response: &Response) -> Vec<Value> {
        let request = PendingRequest {
            id: "item-1".into(),
            kind: RequestKind::Question,
            title: "A request".to_owned(),
            form,
        };
        let done = self.out.answer(&"t".into(), &request, response);
        assert_eq!(done, Ok(Answer::Done(())));
        self.heard()
    }

    fn heard(self) -> Vec<Value> {
        let frames = self.server.finish().into_iter();
        // The others say that an answer arrived.
        let calls = frames.filter(|frame| frame["_tag"] == "Request");
        let payload = |mut call: Value| {
            let mut payload = call["payload"].take();
            let fields = payload.as_object_mut().unwrap();
            fields.remove("commandId");
            fields.remove("messageId");
            payload
        };
        calls.map(payload).collect()
    }
}

fn kinds(heard: &[Value]) -> Vec<&str> {
    let kinds = heard.iter().map(|call| call["type"].as_str().unwrap());
    kinds.collect()
}

fn send_now(how: Push) -> ThreadAct {
    let message = "Stop that".to_owned();
    ThreadAct::SendNow { message, how }
}

fn push(how: Push) -> ThreadAct {
    let run = RunId::new("t-3");
    ThreadAct::Push { run, how }
}

#[test]
fn stop_ends_the_running_turn_and_holds_the_queue() {
    let heard = Desk::new(1).hears(&ThreadAct::Stop);
    assert_eq!(
        heard,
        [
            json!({"type": "run.interrupt", "threadId": "t", "runId": "t-1",
                "reason": "Stopped by the user", "holdQueue": true})
        ]
    );
}

#[test]
fn a_message_sent_now_steers_the_running_turn() {
    let heard = Desk::new(1).hears(&send_now(Push::Steer));
    assert_eq!(kinds(&heard), ["message.dispatch"]);
    assert_eq!(
        (
            &heard[0]["threadId"],
            &heard[0]["text"],
            &heard[0]["deliveryIntent"]
        ),
        (&json!("t"), &json!("Stop that"), &json!("steer"))
    );
}

#[test]
fn a_message_sent_in_place_of_the_turn_goes_through_the_cli() {
    let desk = Desk::new(0);
    let cli = desk.cli.clone();
    assert_eq!(desk.hears(&send_now(Push::Interrupt)), [] as [Value; 0]);
    let calls = cli.calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].tool, Tool::T3);
}

#[test]
fn a_queued_message_is_steered_in() {
    let heard = Desk::new(1).hears(&push(Push::Steer));
    assert_eq!(
        heard,
        [
            json!({"type": "queued-message.promote-to-steer", "threadId": "t",
                "queuedRunId": "t-3", "targetRunId": "t-1"})
        ]
    );
}

#[test]
fn a_queued_message_takes_the_turns_place() {
    let heard = Desk::new(2).hears(&push(Push::Interrupt));
    assert_eq!(kinds(&heard), ["queued-run.reorder", "run.interrupt"]);
    assert_eq!(
        (&heard[0]["runId"], &heard[0]["beforeRunId"]),
        (&json!("t-3"), &json!("t-2"))
    );
    assert_eq!(heard[1]["runId"], "t-1");
    assert_eq!(heard[1].get("holdQueue"), None, "the queue goes on");
}

#[test]
fn a_queued_message_is_cancelled() {
    let heard = Desk::new(1).hears(&ThreadAct::CancelQueued(RunId::new("t-2")));
    assert_eq!(
        heard,
        [json!({"type": "queued-run.cancel", "threadId": "t", "runId": "t-2"})]
    );
}

#[test]
fn a_model_is_set_with_its_options_and_across_providers_the_provider_is_switched() {
    let act = |from: &str| ThreadAct::SetModel {
        selection: ModelSelection {
            model: ThreadModel {
                provider: "codex".to_owned(),
                model: "gpt-6".to_owned(),
            },
            options: vec![OptionSelection {
                id: "effort".to_owned(),
                value: OptionValue::Choice("high".to_owned()),
            }],
        },
        from: Some(from.to_owned()),
    };
    let selection = json!({"instanceId": "codex", "model": "gpt-6",
                           "options": [{"id": "effort", "value": "high"}]});
    for (from, kind) in [
        ("codex", "thread.model-selection.set"),
        ("claudeAgent", "provider.switch"),
    ] {
        assert_eq!(
            Desk::new(1).hears(&act(from)),
            [json!({"type": kind, "threadId": "t", "modelSelection": selection})]
        );
    }
}

#[test]
fn a_question_is_answered() {
    let questions = Form::Questions(Questions {
        request: RequestId::new("request-1"),
        questions: vec![Question {
            id: "q1".to_owned(),
            text: "Undo or ask?".to_owned(),
            options: vec![],
            multi_select: false,
        }],
    });
    let answers = [("q1".to_owned(), Said::One("Undo".to_owned()))];
    let heard = Desk::new(1).hears_answer(questions, &Response::Answers(answers.into()));
    assert_eq!(
        heard,
        [
            json!({"type": "runtime-request.respond", "threadId": "t", "requestId": "request-1",
                "answers": {"q1": "Undo"}})
        ]
    );
}

#[test]
fn an_approval_is_decided_with_what_to_do_instead() {
    let decline = ApprovalOption {
        decision: "decline".to_owned(),
        label: "Decline".to_owned(),
        warning: None,
    };
    let approval = Form::Approval(Approval {
        request: RequestId::new("request-1"),
        about: "command".to_owned(),
        prompt: "rm -rf build".to_owned(),
        reason: None,
        options: vec![decline.clone()],
    });
    let response = Response::Decision {
        option: decline,
        feedback: Some("Use cargo clean".to_owned()),
    };
    let heard = Desk::new(1).hears_answer(approval, &response);
    assert_eq!(
        heard,
        [
            json!({"type": "runtime-request.respond", "threadId": "t", "requestId": "request-1",
                "decision": "decline", "feedback": "Use cargo clean"})
        ]
    );
}

#[test]
fn a_secret_is_handed_over() {
    let prompt = Form::Secret(SecretPrompt {
        label: "MAP_TOKEN".to_owned(),
        reason: String::new(),
        placeholder: None,
        url: None,
    });
    let secret = Response::Secret(Some(Redacted::new("sample-secret\n".to_owned())));
    let heard = Desk::new(1).hears_answer(prompt, &secret);
    assert_eq!(
        heard,
        [json!({"threadId": "t", "turnItemId": "item-1",
                "answer": {"type": "save", "secret": "sample-secret"}})]
    );
}

#[test]
fn clawban_connects_to_t3_before_its_first_act() {
    let desk = Desk::with(1, None);
    let cli = desk.cli.clone();
    assert_eq!(kinds(&desk.hears(&ThreadAct::Stop)), ["run.interrupt"]);
    assert_eq!(cli.calls().len(), 1, "it asked for a token");
}

#[test]
fn an_agent_cant_have_clawban_connect_to_t3() {
    let not_connected = || {
        Err(OutboundError::Failed(ThreadError::T3(
            ServerError::NotConnected,
        )))
    };
    let desk = Desk::with(0, None);
    let tried = |act| desk.out.change_thread(&"t".into(), &act, Asker::Tool);
    assert_eq!(tried(send_now(Push::Steer)), not_connected());
    assert!(desk.cli.calls().is_empty(), "nobody asked for a token");
    // With a token it works as for the user.
    let desk = Desk::new(1);
    let act = send_now(Push::Steer);
    let done = desk.out.change_thread(&"t".into(), &act, Asker::Tool);
    assert_eq!(done, Ok(Answer::Done(())));
    assert_eq!(kinds(&desk.heard()), ["message.dispatch"]);
}

#[test]
fn rexs_hooks_are_only_installed_and_removed_with_leave() {
    let home = tempfile::tempdir().unwrap();
    let files = ConfigFiles::in_home(home.path());
    let installer = HookInstaller::new(files, "/Apps/clawban-rex-hook", "/data/states");
    let is_there = || installer.plan_install(RexCli::Claude).unwrap().is_empty();

    let dry = Outbound::dry_run(Fakes::at(T0).clock);
    let answer = dry.set_rex_hook(&installer, RexCli::Claude, true);
    assert_eq!(answer.unwrap(), Answer::DryRun);
    assert!(!is_there() && home.path().read_dir().unwrap().next().is_none());

    let desk = Desk::new(0);
    for install in [true, false] {
        let answer = desk.out.set_rex_hook(&installer, RexCli::Claude, install);
        assert_eq!(answer.unwrap(), Answer::Done(()));
        assert_eq!(is_there(), install);
    }
    for (out, count) in [(&dry, 1), (&desk.out, 2)] {
        let entries = out.entries();
        assert_eq!(entries.len(), count);
        let says = entries[0].act.to_string();
        assert_eq!(says, "install Clawban's hooks in Claude Code");
    }
}

#[test]
fn clawbans_tools_are_only_added_to_a_cli_and_taken_out_with_leave() {
    let clis = FakeClis::installed(&[AgentCli::Codex]);
    let cli = AgentCli::Codex;
    let dry = Outbound::dry_run(Fakes::at(T0).clock);
    assert_eq!(dry.set_tools(&clis, cli, true), Ok(Answer::DryRun));
    assert_eq!(clis.status(cli), Ok(CliStatus::NotRegistered));

    let desk = Desk::new(0);
    for (add, status) in [
        (true, CliStatus::Registered),
        (false, CliStatus::NotRegistered),
    ] {
        assert_eq!(desk.out.set_tools(&clis, cli, add), Ok(Answer::Done(())));
        assert_eq!(clis.status(cli), Ok(status));
    }
    let said = |out: &Outbound| -> Vec<_> {
        let entries = out.entries().into_iter();
        entries.map(|entry| entry.act.to_string()).collect()
    };
    let (add, remove) = (
        "add Clawban's tools to Codex",
        "remove Clawban's tools from Codex",
    );
    assert_eq!(said(&dry), [add]);
    assert_eq!(said(&desk.out), [add, remove]);
}

#[test]
fn a_repo_only_gets_clove_and_loses_worktrees_with_leave() {
    let folder = tempfile::tempdir().unwrap();
    let repo = folder.path();
    let tree = repo.join(".claude/worktrees/fix-map");
    std::fs::create_dir_all(&tree).unwrap();
    let (dry, desk) = (Outbound::dry_run(Fakes::at(T0).clock), Desk::new(0));
    let settings = repo.join("t3.json");
    assert_eq!(dry.set_clove(repo, true).unwrap(), Answer::DryRun);
    assert!(!settings.exists());
    assert_eq!(desk.out.set_clove(repo, true).unwrap(), Answer::Done(()));
    assert!(settings.exists());
    assert_eq!(desk.out.set_clove(repo, false).unwrap(), Answer::Done(()));
    assert!(!settings.exists());

    let tracked = [(tree.display().to_string(), None)].into();
    let worktrees = Worktrees::new(desk.cli.clone(), repo.to_owned());
    let picked = worktrees.discover(repo, &tracked, &[]);
    assert_eq!(picked.len(), 1);
    let asked = desk.cli.calls().len();
    let sweep = Sweep {
        repo,
        picked: &picked,
        approve_clove_steps: false,
    };
    assert_eq!(dry.sweep(sweep).unwrap(), Answer::DryRun);
    assert_eq!(desk.cli.calls().len(), asked, "nothing was even looked at");
    // It is checked once more, and this is no worktree of the repo.
    let swept = desk.out.sweep(sweep).unwrap().done().unwrap();
    assert!(swept.removed.is_empty() && tree.exists());
    assert_eq!(swept.skipped.len() + swept.failed.len(), 1);
    for (out, count) in [(&dry, 2), (&desk.out, 3)] {
        let entries = out.entries();
        assert_eq!(entries.len(), count);
        let last = entries.last().unwrap().act.to_string();
        assert_eq!(last, format!("remove the worktrees {}", picked[0].name()));
    }
}

#[test]
fn a_github_act_goes_through_gh_and_a_review_command_through_the_shell() {
    let desk = Desk::new(0);
    let pr = PrId::parse("acme/trailhead#4").unwrap();
    let context = Context {
        pr: pr.clone(),
        head: String::new(),
        base: String::new(),
        title: String::new(),
    };
    let command = expand("review {number}", &context);
    let body = "Nice".to_owned();
    for act in [
        GitHubAct::Comment {
            pr: pr.clone(),
            body,
        },
        GitHubAct::RunAction { pr, command },
    ] {
        desk.out.change_github(&act).unwrap();
    }
    let tools: Vec<_> = desk.cli.calls().iter().map(|call| call.tool).collect();
    assert_eq!(tools, [Tool::Gh, Tool::Zsh]);
}

#[test]
fn labels_are_put_on_and_taken_off_a_pull_request() {
    let desk = Desk::new(0);
    let (link, labels) = (
        "https://github.com/acme/trailhead/pull/4",
        ["bug".to_owned(), "maps".to_owned()],
    );
    desk.out.add_labels(link, &labels).unwrap();
    desk.out.remove_labels(link, &labels).unwrap();
    let calls = desk.cli.calls();
    let asked: Vec<Vec<_>> = calls
        .iter()
        .map(|call| call.args.iter().map(|arg| arg.to_str().unwrap()).collect())
        .collect();
    let edit = |change| ["pr", "edit", link, change, "bug,maps"];
    assert_eq!(asked, [edit("--add-label"), edit("--remove-label")]);
    let says: Vec<_> = desk
        .out
        .entries()
        .iter()
        .map(|e| e.act.to_string())
        .collect();
    assert_eq!(
        says,
        [
            format!("label {link} with bug, maps"),
            format!("take bug, maps off {link}")
        ]
    );
}
