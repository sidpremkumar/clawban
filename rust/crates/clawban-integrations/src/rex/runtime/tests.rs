use std::fs;
use std::sync::Mutex;

use clawban_domain::board::workspace::RexWorkspace;
use clawban_domain::time::Timestamp;
use clawban_rex_protocol::state::file_name;

use super::*;
use crate::process::{FakeRunner, Invocation, Output};
use crate::rex::testing::TestClock;
use crate::worktree::testing::{Machine, open};

const SESSION: &str = "session:01a2726e-b61e-7e66-9b31-597c4e9d9d77";
const WINDOW: &str = "window:01a2726e-b62f-72e9-a4b5-76d02c01e3ab";
const BLOCK: &str = "block:01a2726e-b61e-7f43-9f7e-50d7a73c0b42";
const BOARD: &str = "ABCDEF12-0000-4000-8000-000000000000";
const PROGRAM: &str = "/opt/homebrew/bin/claude";

/// What Rex does, and everything that happened.
#[derive(Default)]
struct Rex {
    log: Vec<String>,
    /// The session of the board is there already.
    has_session: bool,
    is_closed: bool,
    /// The pane is still there the first time somebody looks after closing it.
    lingers: bool,
    extra_pane: bool,
    is_down: bool,
    /// What Rex answers about the session once the pane is closed, instead of what is in it.
    after_close: Option<Output>,
    exit_code: Option<i32>,
    /// A program in the worktree besides the agent.
    has_visitor: bool,
}

struct World {
    machine: Machine,
    worktree: PathBuf,
    rex: Arc<Mutex<Rex>>,
    runtime: RexRuntime,
    runner: Arc<FakeRunner>,
}

struct Tokens {
    folder: PathBuf,
    rex: Arc<Mutex<Rex>>,
    fails_to_issue: bool,
    fails_to_activate: bool,
}

impl PaneTokens for Tokens {
    fn issue(&self, owner: &TokenOwner) -> Result<PathBuf, String> {
        let role = owner.role.name();
        self.rex.lock().unwrap().log.push(format!("issue {role}"));
        match self.fails_to_issue {
            true => Err("Couldn't write the token.".to_owned()),
            false => Ok(self.folder.join(format!("{}.token", owner.agent))),
        }
    }

    fn activate(&self, _: &AgentId, _: &RexBlockId) -> Result<(), String> {
        self.rex.lock().unwrap().log.push("activate".to_owned());
        match self.fails_to_activate {
            true => Err("Couldn't write the token.".to_owned()),
            false => Ok(()),
        }
    }

    fn revoke(&self, agents: &[AgentId]) {
        let count = agents.len();
        self.rex.lock().unwrap().log.push(format!("revoke {count}"));
    }
}

struct Everything;

impl Programs for Everything {
    fn locate(&self, tool: Tool) -> Option<PathBuf> {
        (tool != Tool::Codex).then(|| PROGRAM.into())
    }
}

impl World {
    fn new() -> Self {
        Self::with(false, false)
    }

    fn with(fails_to_issue: bool, fails_to_activate: bool) -> Self {
        let machine = Machine::new();
        let worktree = machine.folder("app.clove/task");
        let rex = Arc::new(Mutex::new(Rex::default()));
        let runner = {
            let (rex, says, worktree) = (rex.clone(), machine.says.clone(), worktree.clone());
            Arc::new(FakeRunner::new(move |call| {
                let mut rex = rex.lock().unwrap();
                if call.tool == Tool::Rex {
                    return Ok(rex.answer(call));
                }
                let mut says = says.lock().unwrap().clone();
                if call.tool == Tool::Lsof {
                    rex.log.push("check".to_owned());
                    let agent = if rex.is_closed {
                        String::new()
                    } else {
                        open(555, "claude", &worktree)
                    };
                    let visitor = if rex.has_visitor {
                        open(888, "zsh", &worktree)
                    } else {
                        String::new()
                    };
                    says.lsof = Some(agent + &visitor);
                }
                let args = call.args_text();
                if call.tool == Tool::Clove && args[2] == "new" {
                    return Ok(Output::ok(format!(
                        r#"{{"path":"{}"}}"#,
                        worktree.display()
                    )));
                }
                if call.tool == Tool::Clove && args[2] == "rm" {
                    rex.log.push(args[2..args.len() - 2].join(" "));
                }
                Ok(says.answer(call))
            }))
        };
        let data = machine.folder("data");
        private_files_folder(&data.join("states"));
        let clock = Arc::new(TestClock::new());
        let redactor: Arc<Redactor> = Arc::default();
        let mut runtime = RexRuntime::new(RexParts {
            client: RexClient::new(runner.clone(), "/Users/alice", || {}),
            programs: Arc::new(Everything),
            worktrees: Worktrees::new(runner.clone(), "/Users/alice"),
            telemetry: Arc::new(Telemetry::new(
                data.join("states"),
                redactor.clone(),
                clock.clone(),
            )),
            tokens: Arc::new(Tokens {
                folder: data.join("tokens"),
                rex: rex.clone(),
                fails_to_issue,
                fails_to_activate,
            }),
            audit: Arc::new(AuditLog::new(data.join("logs/audit.log"), clock.clone())),
            redactor,
            clock,
            settings: Arc::new(RexSettings::default),
            prompts: data.join("prompts"),
            home: "/Users/alice".into(),
        });
        runtime.exit_poll = Duration::from_millis(1);
        Self {
            machine,
            worktree,
            rex,
            runtime,
            runner,
        }
    }

    fn workspace(&self) -> RexWorkspace {
        RexWorkspace {
            repo_path: self.machine.repo.to_string_lossy().into_owned(),
            repo_title: "app".to_owned(),
            base_branch: "main".to_owned(),
            auto_move_cards: true,
            move_to_review_on_finish: false,
            project_folder: false,
            use_clove: true,
            approve_clove_steps: false,
            auto_remove_clean_worktree: false,
            session_name: None,
            models: None,
        }
    }

    fn request(&self) -> StartRequest {
        StartRequest {
            card: Some(CardId::from_bytes([1; 16])),
            board: BOARD.parse().unwrap(),
            board_name: "Web App".to_owned(),
            title: Some("Fix login".to_owned()),
            prompt: "Fix the login.".to_owned(),
            base_branch: None,
            branch: Some("clawban/task".to_owned()),
            use_worktree: true,
            start_in: StartIn::Rex {
                workspace: self.workspace(),
                cli: RexCli::Claude,
                model: None,
            },
            allow_slash_passthrough: false,
        }
    }

    fn start(&self) -> CardAgent {
        let started = self.runtime.start(&self.request()).unwrap();
        self.take_log();
        let now = Timestamp::from_unix(0);
        CardAgent {
            branch: started.branch,
            worktree_path: started.worktree_path,
            runtime: Some(started.runtime),
            rex: started.rex,
            ..CardAgent::new(started.thread, AgentStatus::Running, now)
        }
    }

    fn take_log(&self) -> Vec<String> {
        std::mem::take(&mut self.rex.lock().unwrap().log)
    }

    /// What the hook would write.
    fn hook(&self, agent: &CardAgent, state: &str, rest: &str) {
        let id = agent.rex.as_ref().unwrap().agent_id.as_str();
        let file = self
            .machine
            .folder("data/states")
            .join(file_name(id, BLOCK));
        let state =
            format!(r#"{{"agent_id":"{id}","block_id":"{BLOCK}","state":"{state}"{rest}}}"#);
        fs::write(file, state).unwrap();
    }

    fn audited(&self) -> String {
        fs::read_to_string(self.machine.folder("data/logs").join("audit.log")).unwrap()
    }
}

fn private_files_folder(path: &Path) {
    crate::rex::private_files::private_folder(path).unwrap();
}

impl Rex {
    fn answer(&mut self, call: &Invocation) -> Output {
        let args = call.args_text();
        let does = |words: &[&str]| args[1..].iter().zip(words).all(|(arg, word)| arg == word);
        let created =
            format!(r#"{{"session_id":"{SESSION}","window_id":"{WINDOW}","block_id":"{BLOCK}"}}"#);
        if self.is_down {
            return Output::failed(1, "could not connect to the server");
        }
        if does(&["ls"]) {
            let session = format!(r#"{{"session_id":"{SESSION}","label":"clawban-web-app"}}"#);
            let sessions = if self.has_session {
                session
            } else {
                String::new()
            };
            return Output::ok(format!(r#"{{"sessions":[{sessions}]}}"#));
        }
        if does(&["new"]) || does(&["window", "new"]) {
            let what = if args[1] == "new" {
                "new session"
            } else {
                "new window"
            };
            self.log.push(what.to_owned());
            self.has_session = true;
            return Output::ok(created);
        }
        if does(&["session", "inspect"]) {
            if self.is_closed
                && let Some(answer) = &self.after_close
            {
                return answer.clone();
            }
            let is_there = !self.is_closed || std::mem::take(&mut self.lingers);
            if self.is_closed {
                self.log
                    .push(if is_there { "still there" } else { "gone" }.to_owned());
            }
            let pane = format!(r#"{{"block_id":"{BLOCK}"}}"#);
            let extra = r#",{"block_id":"block:01a2726e-b61e-7f43-9f7e-50d7a73c0b43"}"#;
            let extra = if self.extra_pane { extra } else { "" };
            let window =
                format!(r#"{{"window_id":"{WINDOW}","label":"w","blocks":[{pane}{extra}]}}"#);
            let windows = if is_there { window } else { String::new() };
            return Output::ok(format!(
                r#"{{"session_id":"{SESSION}","label":"s","windows":[{windows}]}}"#
            ));
        }
        if does(&["block", "close"]) {
            self.is_closed = true;
            self.log.push("close".to_owned());
        }
        if does(&["block", "call", "process"]) {
            let exit = self
                .exit_code
                .map_or("null".to_owned(), |code| format!(r#"{{"code":{code}}}"#));
            return Output::ok(format!(
                r#"{{"last_exit":{exit},"foreground":{{"name":"claude","argv0":"claude","path":"{PROGRAM}"}}}}"#
            ));
        }
        Output::ok("{}")
    }
}

#[test]
fn an_agent_starts_works_and_is_settled() {
    let world = World::new();
    let started = world.runtime.start(&world.request()).unwrap();
    assert_eq!(world.take_log(), ["issue card", "new session", "activate"]);
    let rex = started.rex.unwrap();
    assert_eq!(started.thread.as_str(), format!("rex:{BLOCK}"));
    assert_eq!(
        (rex.block_id.as_str(), rex.worktree_kind),
        (BLOCK, WorktreeKind::Clove)
    );
    assert_eq!(started.branch.as_deref(), Some("clawban/task"));
    assert_eq!(started.worktree_path.as_deref(), world.worktree.to_str());

    let calls = world
        .runner
        .calls()
        .into_iter()
        .map(|call| call.args_text());
    let calls: Vec<Vec<String>> = calls.collect();
    let clove = calls.iter().find(|args| args[2] == "new").unwrap();
    assert!(clove.contains(&"--no-setup".to_owned()));
    let new = calls.iter().find(|args| args[1] == "new").unwrap();
    assert_eq!(
        new[..5],
        [
            "--autostart=true",
            "new",
            "clawban-web-app",
            "--window",
            "Fix login"
        ]
    );
    for env in [
        format!("CLAWBAN_AGENT_ID={}", rex.agent_id),
        format!("CLAWBAN_BOARD_ID={BOARD}"),
        "CLAWBAN_ROLE=card".to_owned(),
        "CLAWBAN_RUNTIME=rex".to_owned(),
        "--shell=none".to_owned(),
    ] {
        assert!(new.contains(&env), "{env} in {new:?}");
    }
    assert_eq!(new.last().unwrap(), "Fix the login.");

    // The next one goes in the same session.
    let agent = world.start();
    let calls = world.runner.calls();
    assert!(
        calls
            .iter()
            .any(|call| call.args_text()[1..3] == ["window", "new"])
    );

    world.hook(
        &agent,
        "waiting",
        r#","message":"Allow bash?","updated_at_epoch":1700000000"#,
    );
    let now = world.runtime.status(&agent).unwrap();
    assert_eq!(
        (now.status, now.waiting_request.as_deref()),
        (AgentStatus::Waiting, Some("Allow bash?"))
    );
    let go = SendRequest {
        message: "Approved, go ahead".to_owned(),
        automated: false,
    };
    world.runtime.send(&agent, &go).unwrap();
    let sent = world.runner.calls().pop().unwrap();
    assert_eq!(sent.stdin.as_deref(), Some(&b"Approved, go ahead\n"[..]));
    assert!(!sent.args_text().contains(&go.message));

    world.hook(
        &agent,
        "completed",
        r#","message":"Opened PR #404","updated_at_epoch":1700000060"#,
    );
    let now = world.runtime.status(&agent).unwrap();
    assert_eq!(
        (now.status, now.last_message.as_deref()),
        (AgentStatus::Completed, Some("Opened PR #404"))
    );
    assert_eq!(
        now.last_finished_at,
        Some(Timestamp::from_unix(1_700_000_060))
    );

    // With somebody else's pane beside it, or with work in the worktree, everything stays.
    let settle = || {
        world.runtime.settle(
            &agent,
            SettleRequest {
                settled: true,
                remove_worktree: true,
            },
        )
    };
    world.rex.lock().unwrap().extra_pane = true;
    assert!(settle().unwrap_err().to_string().contains("has 2 panes"));
    world.rex.lock().unwrap().extra_pane = false;
    world
        .machine
        .say(|says| says.status = " M a.rs\n".to_owned());
    assert!(
        settle()
            .unwrap_err()
            .to_string()
            .contains("uncommitted changes")
    );
    assert_eq!(world.take_log(), ["check"]);
    world.machine.say(|says| says.status = String::new());
    settle().unwrap();
    assert_eq!(
        world.take_log(),
        ["close", "gone", "check", "rm --no-teardown", "revoke 1"]
            .iter()
            .fold(vec!["check"], |mut all, step| {
                all.push(step);
                all
            })
    );

    let audited = world.audited();
    let events = [
        r#""event":"spawn""#,
        r#""reason":"interactive""#,
        r#""event":"settle""#,
    ];
    assert!(
        events.iter().all(|event| audited.contains(event)),
        "{audited}"
    );
    assert!(!audited.contains("Approved") && !audited.contains("Fix the login"));
}

#[test]
fn a_pane_is_closed_and_gone_before_its_worktree_is_removed() {
    let world = World::new();
    let agent = world.start();
    world.rex.lock().unwrap().lingers = true;
    let with_steps = |approve_clove_steps| SettleOptions {
        remove_worktree: Some(RemoveWorktree {
            approve_clove_steps,
            ..RemoveWorktree::default()
        }),
    };
    world
        .runtime
        .settle_with(&agent, &with_steps(true))
        .unwrap();
    let expected = [
        "check",
        "close",
        "still there",
        "gone",
        "check",
        "rm",
        "revoke 1",
    ];
    assert_eq!(world.take_log(), expected);

    // Somebody else is in the worktree too, which only shows once the agent has left.
    let world = World::new();
    let agent = world.start();
    world.rex.lock().unwrap().has_visitor = true;
    let error = world
        .runtime
        .settle_with(&agent, &with_steps(false))
        .unwrap_err();
    assert!(error.to_string().contains("zsh (pid 888)"), "{error}");
    assert_eq!(world.take_log(), ["check", "close", "gone", "check"]);
}

/// Answers that don't say that the pane is gone.
fn unsure() -> Vec<Output> {
    let still_there = format!(
        r#"{{"session_id":"{SESSION}","windows":[{{"window_id":"{WINDOW}","blocks":[{{"block_id":"{BLOCK}"}}]}}]}}"#
    );
    vec![
        Output::ok(still_there),
        Output::ok(format!(r#"{{"session_id":"{SESSION}"}}"#)),
        Output::ok("not JSON"),
        Output::failed(1, "could not connect to the server"),
    ]
}

#[test]
fn a_worktree_stays_until_its_program_has_gone() {
    let request = SettleRequest {
        settled: true,
        remove_worktree: true,
    };
    for answer in unsure() {
        let world = World::new();
        let agent = world.start();
        world.rex.lock().unwrap().after_close = Some(answer.clone());
        let error = world.runtime.settle(&agent, request).unwrap_err();
        let expected = format!(
            "Refusing to remove worktree {}: Process check failed: the agent may still be running in Rex",
            world.worktree.display()
        );
        assert_eq!(error.to_string(), expected, "{answer:?}");
        assert_eq!(world.take_log(), ["check", "close"], "{answer:?}");

        // Asked again once it has gone, it goes.
        world.rex.lock().unwrap().after_close = Some(Output::failed(1, "Session not found"));
        world.runtime.settle(&agent, request).unwrap();
        let expected = ["check", "close", "check", "rm --no-teardown", "revoke 1"];
        assert_eq!(world.take_log(), expected);
    }
}

#[test]
fn a_failed_start_leaves_the_worktree_of_a_program_that_may_still_run() {
    for answer in unsure() {
        let world = World::with(false, true);
        world.rex.lock().unwrap().after_close = Some(answer.clone());
        world.runtime.start(&world.request()).unwrap_err();
        let expected = ["issue card", "new session", "activate", "revoke 1", "close"];
        assert_eq!(world.take_log(), expected, "{answer:?}");
    }
}

#[test]
fn work_in_the_worktree_keeps_the_pane_and_the_token() {
    let world = World::new();
    let agent = world.start();
    world.machine.say(|says| says.ahead = Some(1));
    let request = SettleRequest {
        settled: true,
        remove_worktree: true,
    };
    let error = world.runtime.settle(&agent, request).unwrap_err();
    assert!(error.to_string().contains("1 unpushed commit"), "{error}");
    assert_eq!(world.take_log(), ["check"]);
    let folder = agent.worktree_path.as_deref().unwrap();
    std::fs::write(Path::new(folder).join(".env"), "KEY=1\n").unwrap();
    let ignored = "!! .env\n".to_owned();
    world
        .machine
        .say(|says| (says.ahead, says.status) = (Some(0), ignored));
    let error = world.runtime.settle(&agent, request).unwrap_err();
    let words = "Ignored file not saved anywhere else: .env";
    assert!(error.to_string().ends_with(words), "{error}");
    assert_eq!(world.take_log(), ["check"]);

    // Without removing the worktree there is nothing to check.
    let request = SettleRequest {
        settled: true,
        remove_worktree: false,
    };
    world.runtime.settle(&agent, request).unwrap();
    assert_eq!(world.take_log(), ["close", "revoke 1"]);
    let request = SettleRequest {
        settled: false,
        remove_worktree: false,
    };
    let error = world.runtime.settle(&agent, request).unwrap_err();
    assert!(matches!(error, RuntimeError::Unsupported { .. }));
}

#[test]
fn a_failed_start_takes_its_worktree_away() {
    let world = World::with(true, false);
    world.rex.lock().unwrap().is_closed = true;
    world.runtime.start(&world.request()).unwrap_err();
    let removed = "rm --no-teardown --keep-forks";
    assert_eq!(
        world.take_log(),
        ["issue card", "revoke 1", "check", removed]
    );

    let world = World::new();
    world.rex.lock().unwrap().is_closed = true;
    let mut request = world.request();
    let StartIn::Rex { model, .. } = &mut request.start_in else {
        panic!()
    };
    *model = Some("--dangerously-skip-permissions".to_owned());
    world.runtime.start(&request).unwrap_err();
    assert_eq!(
        world.take_log(),
        ["issue card", "revoke 1", "check", removed]
    );

    let world = World::with(false, true);
    world.runtime.start(&world.request()).unwrap_err();
    let expected = [
        "issue card",
        "new session",
        "activate",
        "revoke 1",
        "close",
        "gone",
        "check",
        removed,
    ];
    assert_eq!(world.take_log(), expected);

    // With work in it, it stays.
    let world = World::with(true, false);
    world.rex.lock().unwrap().is_closed = true;
    world.machine.say(|says| says.status = "?? a\n".to_owned());
    world.runtime.start(&world.request()).unwrap_err();
    assert_eq!(world.take_log(), ["issue card", "revoke 1", "check"]);
}

#[test]
fn a_missing_cli_is_found_out_before_anything_is_made() {
    let world = World::new();
    let mut request = world.request();
    let StartIn::Rex { cli, .. } = &mut request.start_in else {
        panic!()
    };
    *cli = RexCli::Codex;
    let error = world.runtime.start(&request).unwrap_err();
    assert_eq!(
        error.to_string(),
        "codex CLI was not found in a trusted directory."
    );
    assert!(world.runner.calls().is_empty());
}

#[test]
fn a_card_agent_without_a_card_is_refused_before_anything_is_made() {
    let world = World::new();
    let mut request = world.request();
    request.card = None;
    let error = world.runtime.start(&request).unwrap_err();
    assert_eq!(error.to_string(), NO_CARD);
    assert!(world.runner.calls().is_empty());
    assert_eq!(world.take_log(), [""; 0]);
}

#[test]
fn a_status_is_what_is_known_for_certain() {
    let world = World::new();
    let agent = world.start();
    let status = || {
        world
            .runtime
            .status(&agent)
            .map(|now| (now.status, now.waiting_request))
    };
    assert_eq!(status(), Ok((AgentStatus::Running, None)));
    world.hook(&agent, "waiting", r#","tool_name":"Bash""#);
    assert_eq!(
        status(),
        Ok((AgentStatus::Waiting, Some("Approve Bash in Rex".to_owned())))
    );
    world.hook(&agent, "waiting", "");
    assert_eq!(
        status(),
        Ok((
            AgentStatus::Waiting,
            Some("Needs your input in Rex".to_owned())
        ))
    );

    // Rex not answering doesn't mean that the agent is gone.
    world.rex.lock().unwrap().is_down = true;
    assert!(status().is_err());
    world.rex.lock().unwrap().is_down = false;
    world.rex.lock().unwrap().is_closed = true;
    assert_eq!(status(), Ok((AgentStatus::Missing, None)));

    // How it ended is remembered after its pane has closed.
    world.rex.lock().unwrap().is_closed = false;
    world.rex.lock().unwrap().exit_code = Some(3);
    let now = world.runtime.status(&agent).unwrap();
    assert_eq!(
        now.failure.as_deref(),
        Some("Rex agent exited with status 3.")
    );
    world.rex.lock().unwrap().is_closed = true;
    assert_eq!(status(), Ok((AgentStatus::Failed, None)));
}

#[test]
fn coordinators_have_their_own_role_and_are_let_go_together() {
    let world = World::new();
    let now = Timestamp::from_unix(0);
    let mut board = Board::new(BOARD.parse().unwrap(), "Web App", Vec::new(), now);
    let start = |board: &Board, is_minion| {
        world.runtime.start_coordinator(&StartCoordinator {
            is_minion,
            board,
            prompt: "Run the board.",
            cli: None,
            model: None,
            window_label: None,
        })
    };
    assert_eq!(start(&board, false).unwrap_err().to_string(), NO_WORKSPACE);
    board.rex = Some(world.workspace());
    let captain = start(&board, false).unwrap();
    let minion = start(&board, true).unwrap();
    assert_eq!(captain.effective_runtime(), RuntimeKind::Rex);
    let expected = [
        "issue mate",
        "new session",
        "activate",
        "issue minion",
        "new window",
        "activate",
    ];
    assert_eq!(world.take_log(), expected);

    let hello = SendRequest {
        message: "Hello".to_owned(),
        automated: false,
    };
    world.runtime.send_to_coordinator(&captain, &hello).unwrap();
    assert!(
        world
            .audited()
            .contains(r#""reason":"coordinator_interactive""#)
    );
    let agent = world.start();
    world.runtime.detach_all([&captain, &minion], [&agent]);
    assert_eq!(world.take_log(), ["revoke 3"]);
}
