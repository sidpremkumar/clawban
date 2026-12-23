//! The monitor with its real eyes, on the sample T3 database and a Rex that answers with recorded shapes.

use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use clawban_domain::agent_runtime::{RuntimeKind, RuntimeRegistry};
use clawban_domain::board::column::ColumnRole;
use clawban_domain::card::agent::{AgentStatus, RequestKind};
use clawban_domain::ids::CardId;
use clawban_domain::pr::PrState;
use clawban_domain::time::{Clock, Span};
use clawban_integrations::github::Client;
use clawban_integrations::github::cache::PrCache;
use clawban_integrations::http::{HttpClient, HttpError, Request, Response};
use clawban_integrations::poller::CancelToken;
use clawban_integrations::process::{
    FakeRunner, Invocation, Output, ProcessError, ProcessStreamer, StreamEnd, Tool,
};
use clawban_integrations::rex::audit::AuditLog;
use clawban_integrations::rex::private_files::private_folder;
use clawban_integrations::rex::redact::Redactor;
use clawban_integrations::rex::runtime::{Programs, RexParts, RexSettings};
use clawban_integrations::rex::telemetry::Telemetry;
use clawban_integrations::rex::{RexClient, RexRuntime};
use clawban_integrations::t3::cli::Cli;
use clawban_integrations::t3::db::Database;
use clawban_integrations::t3::db::sample::{Layout, SampleHome};
use clawban_integrations::t3::runtime::T3Runtime;
use clawban_integrations::t3::server::Server;
use clawban_integrations::worktree::Worktrees;
use clawban_store::seed::Seed;
use tempfile::TempDir;

use crate::monitor::real_eyes::{RealEyes, RealEyesParts};
use crate::monitor::{Monitor, Reach};
use crate::notify::Tools;
use crate::outbound::Outbound;
use crate::outbox::Mail;
use crate::testing::{Rig, T0, agent, pane};
use crate::tokens::Tokens;

struct NoNetwork;

impl HttpClient for NoNetwork {
    fn send(&self, request: &Request) -> Result<Response, HttpError> {
        panic!("a look asked {}", request.url);
    }
}

struct NoPrograms;

impl Programs for NoPrograms {
    fn locate(&self, _: Tool) -> Option<PathBuf> {
        None
    }
}

struct World {
    rig: Rig,
    monitor: Monitor,
    runner: Arc<FakeRunner>,
    telemetry: Arc<Telemetry>,
    t3: Server,
    /// Exit code of every pane's program, once it ended.
    exit: Arc<Mutex<Option<i32>>>,
    folder: TempDir,
    home: SampleHome,
}

const SESSION: &str = "session:0001";

/// A session with ten windows of one pane each.
fn session() -> String {
    let window = |n| {
        format!(
            r#"{{"window_id":"window:{n:04}","label":"w","blocks":[{{"block_id":"block:{n:04}"}}]}}"#
        )
    };
    let windows: Vec<_> = (0..10).map(window).collect();
    let windows = windows.join(",");
    format!(r#"{{"session_id":"{SESSION}","label":"s","windows":[{windows}]}}"#)
}

/// What `t3 thread show` says about a thread of the sample.
fn shown(thread: &str) -> Output {
    let pull =
        r#"{"number":42,"url":"https://github.com/example/trailhead/pull/42","state":"open"}"#;
    let (status, more) = match thread {
        "thread-maps" => ("waiting", r#","pendingRequestCount":1"#.to_owned()),
        "thread-elevation" => ("running", r#","branch":"sample/elevation""#.to_owned()),
        "thread-sharing" => ("completed", format!(r#","pullRequests":[{pull}]"#)),
        "thread-import" => ("failed", String::new()),
        _ => return Output::failed(1, format!("Thread {thread} was not found")),
    };
    Output::ok(format!(
        r#"{{"thread":{{"status":"{status}"{more}}},"messages":[]}}"#
    ))
}

fn answer(call: &Invocation, exit: Option<i32>) -> Output {
    let args = call.args_text();
    let says = |word: &str| args.iter().any(|arg| arg == word);
    if call.tool == Tool::T3 {
        shown(&args[args.len() - 1])
    } else if call.tool == Tool::Rex && says("inspect") {
        Output::ok(session())
    } else if call.tool == Tool::Rex && says("process") {
        let exit = exit.map_or("null".to_owned(), |code| format!(r#"{{"code":{code}}}"#));
        Output::ok(format!(
            r#"{{"last_exit":{exit},"foreground":{{"name":"claude","argv0":"claude","path":"/bin/claude"}}}}"#
        ))
    } else {
        Output::failed(1, "nothing here")
    }
}

impl World {
    fn new(rex_is_on: bool) -> Self {
        let rig = Rig::new();
        let folder = tempfile::tempdir().unwrap();
        let home = SampleHome::build(Layout::Current).unwrap();
        let clock: Arc<dyn Clock> = rig.fakes.clock.clone();
        let exit = Arc::new(Mutex::new(None));
        let ended = Arc::clone(&exit);
        let runner = FakeRunner::new(move |call| Ok(answer(call, *ended.lock().unwrap())));
        let runner = Arc::new(runner);
        let database = Arc::new(Database::new(home.database(), clock.clone()));
        let redactor = Arc::<Redactor>::default();
        let seed = Seed::fixed([3; 16]);
        let tokens = Tokens::open(&rig.root(), seed, redactor.clone(), clock.clone());
        let tokens = Arc::new(tokens.unwrap());
        let states = folder.path().join("states");
        private_folder(&states).unwrap();
        let telemetry = Telemetry::new(states, redactor.clone(), clock.clone());
        let telemetry = Arc::new(telemetry);
        let t3 = Server {
            paths: home.paths(),
            http: Arc::new(NoNetwork),
            tokens: tokens.clone(),
            database: database.clone(),
            cli: Cli::new(runner.clone()),
            clock: clock.clone(),
            pause: Arc::new(|_| {}),
        };
        let rex = Arc::new(RexRuntime::new(RexParts {
            client: RexClient::new(runner.clone(), "/nowhere", || {}),
            programs: Arc::new(NoPrograms),
            worktrees: Worktrees::new(runner.clone(), "/nowhere"),
            telemetry: telemetry.clone(),
            tokens: tokens.clone(),
            audit: Arc::new(AuditLog::new(
                folder.path().join("audit.log"),
                clock.clone(),
            )),
            redactor: redactor.clone(),
            clock: clock.clone(),
            settings: Arc::new(RexSettings::default),
            prompts: folder.path().join("prompts"),
            home: "/nowhere".into(),
        }));
        let mut runtimes = RuntimeRegistry::default();
        runtimes.register(Arc::new(T3Runtime::new(t3.clone(), redactor.clone())));
        runtimes.register(rex.clone());
        runtimes.rex_enabled = rex_is_on;
        let github = Arc::new(Client::new(runner.clone(), clock.clone()));
        let eyes = RealEyes::new(RealEyesParts {
            runtimes: Arc::new(move || runtimes.clone()),
            database,
            attachments: rig.root().path().join("attachments"),
            tokens,
            telemetry: telemetry.clone(),
            rex: Arc::new(move || rex_is_on.then(|| rex.clone())),
            pulls: Arc::new(PrCache::new(github.clone())),
            github,
            runner: runner.clone(),
            clock: clock.clone(),
        });
        let out = Outbound::dry_run(clock);
        let mail = Arc::new(Mail::new(T0));
        let monitor = Monitor::new(Tools::new(rig.engine.clone(), out, mail, Arc::new(eyes)));
        Self {
            rig,
            monitor,
            runner,
            telemetry,
            t3,
            exit,
            folder,
            home,
        }
    }

    /// Cards with agents in the first `count` panes.
    fn panes(&self, count: u32) -> Vec<CardId> {
        let board = self.rig.project("Rex");
        self.rig.use_rex(board);
        let add = |n| {
            let block = format!("block:{n:04}");
            let mut agent = agent(&format!("rex:{block}"), AgentStatus::Running);
            agent.runtime = Some(RuntimeKind::Rex);
            let mut rex = pane(&block);
            rex.agent_id = format!("cb_{n:032x}").as_str().into();
            rex.session_id = SESSION.into();
            agent.rex = Some(rex);
            self.rig.add_agent(board, ColumnRole::InProgress, agent)
        };
        (0..count).map(add).collect()
    }

    /// What the hook in a card's pane writes.
    fn hook(&self, card: CardId, state: &str, after: Span) {
        let rex = self.rig.card(card).agent.unwrap().rex.unwrap();
        let (agent, block) = (&rex.agent_id, &rex.block_id);
        let at = (T0 + after).unix_millis() / 1000;
        let text = format!(
            r#"{{"agent_id":"{agent}","block_id":"{block}","provider":"claude","event":"Stop","state":"{state}","updated_at_epoch":{at}}}"#
        );
        fs::write(self.telemetry.file_of(agent, block), text).unwrap();
    }

    fn poll_after(&self, wait: Span) {
        self.rig.fakes.clock.advance(wait);
        self.monitor.poll(true);
    }

    fn status(&self, card: CardId) -> AgentStatus {
        self.rig.card(card).agent.unwrap().status
    }
}

#[test]
fn threads_in_t3_are_read_as_they_are() {
    let world = World::new(false);
    let board = world.rig.project("Trailhead");
    world.rig.use_t3(board);
    let add = |thread| {
        let agent = agent(thread, AgentStatus::Running);
        world.rig.add_agent(board, ColumnRole::Todo, agent)
    };
    let (maps, elevation) = (add("thread-maps"), add("thread-elevation"));
    let (import, sharing) = (add("thread-import"), add("thread-sharing"));
    let gone = add("thread-deleted");
    world.monitor.poll(true);
    let agent = |card| world.rig.card(card).agent.unwrap();
    assert!(agent(maps).needs_input());
    assert_eq!(agent(maps).waiting_kind, Some(RequestKind::Question));
    assert_eq!(agent(elevation).status, AgentStatus::Running);
    assert_eq!(agent(elevation).branch.as_deref(), Some("sample/elevation"));
    assert!(agent(import).failure.is_some() && agent(import).failed_at.is_some());
    let opened = agent(sharing).pull_requests;
    assert_eq!(
        (opened[0].number, opened[0].state),
        (42, Some(PrState::Open))
    );
    let held = agent(sharing).background_work;
    assert!(held.is_some(), "T3 watches the pull request for it");
    assert_eq!(world.rig.card(gone).agent, None);
    assert_eq!(world.monitor.health().t3, Reach::Answers);
}

#[test]
fn an_unchanged_database_is_not_read_again_and_a_write_is_seen_at_once() {
    let world = World::new(false);
    let board = world.rig.project("Trailhead");
    world.rig.use_t3(board);
    let runs = agent("thread-elevation", AgentStatus::Running);
    let card = world.rig.add_agent(board, ColumnRole::InProgress, runs);
    world.monitor.poll(true);
    let calls = world.runner.calls().len();
    for _ in 0..5 {
        world.poll_after(Span::seconds(5));
    }
    assert_eq!(world.runner.calls().len(), calls);

    let t3 = rusqlite::Connection::open(world.home.database()).unwrap();
    let done = "UPDATE orchestration_v2_projection_runs SET status = 'completed'
                WHERE thread_id = 'thread-elevation'";
    assert!(t3.execute(done, []).unwrap() > 0);
    world.poll_after(Span::seconds(5));
    assert!(world.runner.calls().len() > calls, "its status changed");
    assert_ne!(world.rig.card(card).agent, None);
}

#[test]
fn a_read_that_failed_is_tried_again_though_t3_writes_nothing() {
    let world = World::new(false);
    let eyes = &world.monitor.eyes;
    let t3 = rusqlite::Connection::open(world.home.database()).unwrap();
    let away = "ALTER TABLE orchestration_v2_projection_runs RENAME TO away";
    t3.execute(away, []).unwrap();
    assert!(eyes.has_t3_news() && !eyes.has_t3_news());
    assert!(eyes.latest_runs(&["thread-elevation".into()]).is_empty());
    assert!(eyes.has_t3_news());
}

// SettleRunningGuardTests

#[test]
fn whether_a_thread_can_be_settled_is_t3s_to_say_when_its_database_cannot_be_read() {
    let world = World::new(false);
    let settle = |server: &Server| {
        let settled = server.set_settled(&"thread-elevation".into(), true);
        settled.unwrap_err().to_string()
    };
    let running = settle(&world.t3);
    assert!(running.contains("is still running"), "{running}");
    let clock = world.rig.fakes.clock.clone();
    let unreadable = Server {
        database: Arc::new(Database::new("/nonexistent/statev2.sqlite", clock)),
        ..world.t3.clone()
    };
    let asked = settle(&unreadable);
    assert!(asked.contains("isn't connected to T3"), "{asked}");
}

// T3NonRegressionHarnessTests

#[test]
fn a_board_in_t3_starts_no_other_program() {
    let world = World::new(false);
    let board = world.rig.project("Trailhead");
    world.rig.use_t3(board);
    let runs = agent("thread-elevation", AgentStatus::Running);
    let card = world.rig.add_agent(board, ColumnRole::InProgress, runs);
    for _ in 0..3 {
        world.poll_after(Span::seconds(5));
    }
    let calls = world.runner.calls();
    assert!(!calls.is_empty());
    assert!(calls.iter().all(|call| call.tool == Tool::T3), "{calls:?}");
    assert_eq!(world.status(card), AgentStatus::Running);
    assert_eq!(world.monitor.health().rex, Reach::NotAsked);
}

// RexPerformanceSweepTests

/// A program takes some 10 ms to start, so what a round costs is how many it starts, not how long this test takes.
#[test]
fn a_round_asks_rex_once_about_a_session_and_once_about_each_pane() {
    let world = World::new(true);
    let cards = world.panes(10);
    world.hook(cards[0], "waiting", Span::default());
    world.monitor.poll(true);
    let calls = world.runner.calls();
    let count = |word: &str| {
        let args = calls.iter().map(Invocation::args_text);
        args.filter(|args| args.iter().any(|arg| arg == word))
            .count()
    };
    // The ten panes are looked at in two goes.
    assert_eq!((count("inspect"), count("process")), (2, 10));
    assert_eq!(world.status(cards[0]), AgentStatus::Waiting);
    assert_eq!(world.status(cards[1]), AgentStatus::Running);
}

#[test]
fn a_pane_goes_from_its_hooks_file_to_the_end_of_its_program() {
    let world = World::new(true);
    let card = world.panes(1)[0];
    let steps = [
        ("running", AgentStatus::Running),
        ("waiting", AgentStatus::Waiting),
        ("completed", AgentStatus::Completed),
        ("running", AgentStatus::Running),
    ];
    // A finished one is looked at once a minute.
    for (minute, (state, status)) in (2..).step_by(2).zip(steps) {
        world.hook(card, state, Span::minutes(minute));
        world.poll_after(Span::minutes(2));
        assert_eq!(world.status(card), status, "{state} after {minute} min");
    }
    *world.exit.lock().unwrap() = Some(137);
    world.poll_after(Span::seconds(10));
    assert_eq!(world.status(card), AgentStatus::Failed);
    // The hook's file still says that it runs.
    world.poll_after(Span::seconds(10));
    assert_eq!(world.status(card), AgentStatus::Failed);
    assert!(world.folder.path().join("states").is_dir());
}

/// Prints these lines, and is told to stop with the last.
struct Prints(Vec<Vec<u8>>);

impl ProcessStreamer for Prints {
    fn stream(
        &self,
        _: &Invocation,
        _: usize,
        cancel: &CancelToken,
        on_line: &mut dyn FnMut(&[u8]),
    ) -> Result<StreamEnd, ProcessError> {
        for (index, line) in self.0.iter().enumerate() {
            if index + 1 == self.0.len() {
                cancel.cancel();
            }
            on_line(line);
        }
        let (status, printed) = (None, true);
        Ok(StreamEnd { status, printed })
    }
}

/// A stream that is told to stop hands over the line it was in the middle of.
#[test]
fn an_event_that_is_cut_off_is_dropped_and_the_ones_around_it_count() {
    let world = World::new(true);
    let cards = world.panes(3);
    let ended = |pane: usize| {
        format!(r#"{{"type":"child_exited","block_id":"block:{pane:04}","exit_code":0}}"#)
            .into_bytes()
    };
    let cut = ended(1);
    let mut lines = vec![ended(0)];
    lines.extend((0..cut.len()).map(|end| cut[..end].to_vec()));
    lines.push(ended(2));
    lines.push(cut[..cut.len() - 1].to_vec());
    let mut heard = 0;
    let on_event = &mut |event| {
        heard += 1;
        world.monitor.rex_event(&event);
    };
    let cancel = CancelToken::default();
    let telemetry = &world.telemetry;
    telemetry.listen(&Prints(lines), &cancel, on_event, &mut || {});
    assert_eq!(heard, 2);
    let [first, second, third] = [0, 1, 2].map(|pane| world.status(cards[pane]));
    assert_eq!(
        (first, third),
        (AgentStatus::Completed, AgentStatus::Completed)
    );
    assert_eq!(second, AgentStatus::Running, "nothing whole was said of it");
}
