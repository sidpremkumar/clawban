//! Replays the lives of two cards, one with an agent in T3 and one with an agent in Rex, and prints every change of
//! state and everything Clawban would have done outside.
//!
//! The monitor, its eyes and the outbox are the real ones. What they look at is invented: a sample T3 database, the
//! files Rex's hook writes, and recorded answers of `t3`, `rex` and `gh`. The gate is in dry-run, so nothing is sent.

use std::error::Error;
use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex, PoisonError};

use clawban_domain::agent_runtime::{RexAgentRef, RuntimeKind, RuntimeRegistry};
use clawban_domain::board::column::ColumnRole;
use clawban_domain::card::Priority;
use clawban_domain::card::agent::{AgentStatus, CardAgent};
use clawban_domain::coordinator::Captain;
use clawban_domain::ids::{BoardId, CardId};
use clawban_domain::time::{Clock, Span};
use clawban_engine::command::{
    BoardCommand, BoardDraft, BoardField, CardCommand, CardDraft, ColumnsDraft, CoordinatorCommand,
};
use clawban_engine::demo;
use clawban_engine::engine::Engine;
use clawban_engine::events::{Errand, Event};
use clawban_engine::monitor::Monitor;
use clawban_engine::monitor::real_eyes::{RealEyes, RealEyesParts};
use clawban_engine::monitor::start::StartOptions;
use clawban_engine::notify::Tools;
use clawban_engine::outbound::Outbound;
use clawban_engine::outbox::{Dispatcher, Mail, file};
use clawban_engine::ports::fakes::Fakes;
use clawban_engine::tokens::Tokens;
use clawban_integrations::github::Client;
use clawban_integrations::github::cache::PrCache;
use clawban_integrations::http::{HttpClient, HttpError, Request, Response};
use clawban_integrations::process::{FakeRunner, Invocation, Output, Tool};
use clawban_integrations::rex::audit::AuditLog;
use clawban_integrations::rex::private_files;
use clawban_integrations::rex::redact::Redactor;
use clawban_integrations::rex::runtime::{Programs, RexParts, RexSettings};
use clawban_integrations::rex::telemetry::Telemetry;
use clawban_integrations::rex::{RexClient, RexRuntime};
use clawban_integrations::t3::cli::Cli;
use clawban_integrations::t3::db::Database;
use clawban_integrations::t3::db::sample::{Layout, SAMPLE_NOW, SampleHome};
use clawban_integrations::t3::runtime::T3Runtime;
use clawban_integrations::t3::server::Server;
use clawban_integrations::worktree::Worktrees;
use clawban_store::paths::DataRoot;
use clawban_store::seed::Seed;

type Done<T = ()> = Result<T, Box<dyn Error>>;

const THREAD: &str = "thread-demo";
const PULL: &str = "https://github.com/example/trailhead/pull/57";
const REX_AGENT: &str = "cb_00000000000000000000000000000001";

/// The thread as T3 first has it: its turn hasn't begun.
const NEW_THREAD: &str = r#"
INSERT INTO orchestration_v2_projection_threads VALUES
    ('thread-demo', 'project-trailhead', NULL, '2026-12-07T17:05:00.000Z', NULL, NULL,
     '{"title":"Export a trip as GPX","branch":"sample/gpx","updatedAt":"2026-12-07T17:05:00.000Z","pullRequests":[]}');
INSERT INTO orchestration_v2_projection_runs VALUES
    ('run-demo', 'thread-demo', 1, 'queued', NULL, '{"startedAt":"2026-12-07T17:05:00.000Z"}');
"#;
const RUNS: &str =
    "UPDATE orchestration_v2_projection_runs SET status = 'running' WHERE run_id = 'run-demo';";
const ASKS: &str = r#"
UPDATE orchestration_v2_projection_runs SET status = 'waiting' WHERE run_id = 'run-demo';
INSERT INTO orchestration_v2_projection_runtime_requests VALUES ('request-demo', 'thread-demo', 'pending');
INSERT INTO orchestration_v2_projection_turn_items VALUES
    ('item-demo-1', 'thread-demo', 'run-demo', 1, 'user_input_request', 'waiting', '2026-12-07T17:12:00.000Z',
     '{"requestId":"request-demo","questions":[{"id":"stops","header":"Stops","question":"Should the file list the stops too?","multiSelect":false,"options":[{"label":"Yes"},{"label":"No"}]}]}');
"#;
const ANSWERED: &str = r#"
UPDATE orchestration_v2_projection_runs SET status = 'running' WHERE run_id = 'run-demo';
UPDATE orchestration_v2_projection_runtime_requests SET status = 'resolved' WHERE request_id = 'request-demo';
UPDATE orchestration_v2_projection_turn_items SET status = 'completed', updated_at = '2026-12-07T17:14:00.000Z'
    WHERE turn_item_id = 'item-demo-1';
"#;
const FINISHED: &str = r#"
UPDATE orchestration_v2_projection_runs SET status = 'completed', completed_at = '2026-12-07T17:25:00.000Z'
    WHERE run_id = 'run-demo';
INSERT INTO orchestration_v2_projection_turn_items VALUES
    ('item-demo-2', 'thread-demo', 'run-demo', 2, 'assistant_message', 'completed', '2026-12-07T17:25:00.000Z',
     '{"text":"A trip can be saved as a GPX file. The pull request is open."}');
"#;

/// What the programs say now.
struct Scene {
    /// `t3 thread show`.
    thread: String,
    /// The pull request, as `gh` tells it: its state, and how its checks do.
    pull: (&'static str, &'static str),
}

fn thread(status: &str, more: &str) -> String {
    format!(r#"{{"thread":{{"status":"{status}"{more}}},"messages":[]}}"#)
}

fn answer(call: &Invocation, scene: &Scene) -> Output {
    let args = call.args_text();
    let says = |word: &str| args.iter().any(|arg| arg == word);
    match call.tool {
        Tool::T3 if says(THREAD) => Output::ok(scene.thread.clone()),
        Tool::Gh if says("graphql") => {
            let (state, checks) = scene.pull;
            let rollup = format!(r#"{{"commit":{{"statusCheckRollup":{{"state":"{checks}"}}}}}}"#);
            Output::ok(format!(
                r#"{{"data":{{"r0":{{"p0":{{"number":57,"url":"{PULL}","title":"Export a trip as GPX",
                    "state":"{state}","mergeable":"MERGEABLE","headRefOid":"abc123",
                    "commits":{{"nodes":[{rollup}]}}}}}}}}}}"#
            ))
        }
        Tool::Rex if says("inspect") => Output::ok(
            r#"{"session_id":"session:0001","label":"Trailhead","windows":[
                {"window_id":"window:0001","label":"w","blocks":[{"block_id":"block:0001"}]}]}"#,
        ),
        Tool::Rex if says("process") => Output::ok(
            r#"{"last_exit":null,"foreground":{"name":"claude","argv0":"claude","path":"/bin/claude"}}"#,
        ),
        _ => Output::failed(1, "nothing here"),
    }
}

/// The demo asks nothing over the network.
struct NoNetwork;

impl HttpClient for NoNetwork {
    fn send(&self, _: &Request) -> Result<Response, HttpError> {
        Err(HttpError::HostNotFound)
    }
}

struct NoPrograms;

impl Programs for NoPrograms {
    fn locate(&self, _: Tool) -> Option<PathBuf> {
        None
    }
}

struct Replay {
    fakes: Fakes,
    engine: Engine,
    events: Receiver<Event>,
    scene: Arc<Mutex<Scene>>,
    home: SampleHome,
    telemetry: Arc<Telemetry>,
    out: Outbound,
    mail: Arc<Mail>,
    monitor: Monitor,
    dispatcher: Dispatcher,
    /// How many acts and notifications were printed.
    printed: (usize, usize),
}

impl Replay {
    fn new(root: &DataRoot) -> Done<Self> {
        let fakes = Fakes::at(SAMPLE_NOW);
        let engine = demo::empty(root.path(), &fakes)?;
        let scene = Arc::new(Mutex::new(Scene {
            thread: thread("queued", ""),
            pull: ("OPEN", "PENDING"),
        }));
        let shown = scene.clone();
        let runner = Arc::new(FakeRunner::new(move |call| {
            let scene = shown.lock().unwrap_or_else(PoisonError::into_inner);
            Ok(answer(call, &scene))
        }));

        let clock: Arc<dyn Clock> = fakes.clock.clone();
        let home = SampleHome::build(Layout::Current)?;
        let database = Arc::new(Database::new(home.database(), clock.clone()));
        let redactor = Arc::<Redactor>::default();
        let seed = Seed::fixed([3; 16]);
        let tokens = Tokens::open(root, seed, redactor.clone(), clock.clone())?;
        let tokens = Arc::new(tokens);
        let folder = root.path().join("rex");
        let states = folder.join("states");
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
            audit: Arc::new(AuditLog::new(folder.join("audit.log"), clock.clone())),
            redactor: redactor.clone(),
            clock: clock.clone(),
            settings: Arc::new(RexSettings::default),
            prompts: folder.join("prompts"),
            home: "/nowhere".into(),
        }));
        let mut runtimes = RuntimeRegistry::default();
        runtimes.register(Arc::new(T3Runtime::new(t3, redactor.clone())));
        runtimes.register(rex.clone());
        runtimes.rex_enabled = true;
        let github = Arc::new(Client::new(runner.clone(), clock.clone()));
        let eyes = RealEyes::new(RealEyesParts {
            runtimes: Arc::new(move || runtimes.clone()),
            database,
            attachments: root.path().join("attachments"),
            tokens,
            telemetry: telemetry.clone(),
            rex: Arc::new(move || Some(rex.clone())),
            pulls: Arc::new(PrCache::new(github.clone())),
            github,
            runner,
            clock: clock.clone(),
        });

        let out = Outbound::dry_run(clock);
        let mail = Arc::new(Mail::new(SAMPLE_NOW));
        let tools = Tools::new(engine.clone(), out.clone(), mail.clone(), Arc::new(eyes));
        Ok(Self {
            events: engine.subscribe(),
            monitor: Monitor::new(tools.clone()),
            dispatcher: Dispatcher::new(tools, file::path(root)),
            fakes,
            engine,
            scene,
            home,
            telemetry,
            out,
            mail,
            printed: (0, 0),
        })
    }

    /// A board with a captain, who hears how the agents do.
    fn board(&self) -> Done<BoardId> {
        let t3 = r#"{"projectID":"project-trailhead","projectTitle":"Trailhead","workspaceRoot":"/sample/trailhead"}"#;
        let draft = BoardDraft {
            name: "Trailhead".to_owned(),
            columns: ColumnsDraft::Project,
            fields: vec![BoardField::T3(Some(serde_json::from_str(t3)?))],
        };
        let made = self
            .engine
            .apply(BoardCommand::Create(Box::new(draft)))?
            .made;
        let board = made.board().ok_or("no board")?;
        let captain = Box::new(Captain::new("thread-captain", SAMPLE_NOW));
        self.engine
            .apply(CoordinatorCommand::SetCaptain(board, Some(captain)))?;
        Ok(board)
    }

    fn card(&self, board: BoardId, title: &str) -> Done<CardId> {
        let view = self.engine.view();
        let todo = view
            .board(board)
            .and_then(|b| b.column_for(ColumnRole::Todo));
        let draft = CardDraft {
            board,
            column: todo.ok_or("no To Do column")?.id,
            title: title.to_owned(),
            notes: String::new(),
            priority: Priority::None,
            local_only: true,
        };
        let made = self.engine.apply(CardCommand::Add(draft))?.made;
        Ok(made.card().ok_or("no card")?)
    }

    fn seat(&self, card: CardId, agent: CardAgent) -> Done {
        let command = CardCommand::SetAgent(card, Some(Box::new(agent)));
        self.engine.apply(command)?;
        Ok(())
    }

    /// T3 writes to its database, and `t3 thread show` says so.
    fn t3_says(&self, sql: &str, shown: String) -> Done {
        rusqlite::Connection::open(self.home.database())?.execute_batch(sql)?;
        self.set(|scene| scene.thread = shown);
        Ok(())
    }

    fn set(&self, change: impl FnOnce(&mut Scene)) {
        change(&mut self.scene.lock().unwrap_or_else(PoisonError::into_inner));
    }

    /// Rex's hook notes how the pane does.
    fn hook_says(&self, state: &str) -> Done {
        let at = self.engine.now().unix_millis() / 1000;
        let block = "block:0001";
        let text = format!(
            r#"{{"agent_id":"{REX_AGENT}","block_id":"{block}","provider":"claude","event":"Stop","state":"{state}","updated_at_epoch":{at}}}"#
        );
        let path = self.telemetry.file_of(&REX_AGENT.into(), &block.into());
        Ok(private_files::write(&path, text.as_bytes())?)
    }

    fn column_and_status(&self, card: CardId) -> Option<(String, String)> {
        let view = self.engine.view();
        let card = view.card(card)?;
        let mut columns = view.board(card.board_id)?.columns.iter();
        let column = columns.find(|c| c.id == card.column_id)?.name.clone();
        let status = card.agent.as_ref().map(|agent| agent.status);
        let status = status.map_or("no agent".to_owned(), |s| format!("{s:?}").to_lowercase());
        Some((column, status))
    }

    /// The services go round for a few minutes, and what came of it is printed.
    fn go_on(&mut self, what: &str, card: CardId) -> Done {
        println!("\n> {what}");
        let before = self.column_and_status(card).ok_or("the card is gone")?;
        let mut queued = false;
        for _ in 0..5 {
            self.fakes.clock.advance(Span::minutes(1));
            self.monitor.poll(true);
            self.monitor.poll_pulls();
            // It keeps lines for a few seconds, to send them in one message.
            self.dispatcher.tick();
            queued |= self.mail.lock().outbox.has_pending();
            self.fakes.clock.advance(Span::seconds(30));
            self.dispatcher.tick();
        }

        let after = self.column_and_status(card).ok_or("the card is gone")?;
        for (kind, old, new) in [("card ", before.0, after.0), ("agent", before.1, after.1)] {
            if old == new {
                println!("    {kind}   {new}");
            } else {
                println!("    {kind}   {old} -> {new}");
            }
        }
        self.print_news(queued);
        Ok(())
    }

    fn print_news(&mut self, queued: bool) {
        for event in self.events.try_iter() {
            if let Event::Errand(Errand::LogMove(line)) = event {
                println!("    log     {line}");
            }
        }
        let posted = self.fakes.notifier.posted();
        for note in posted.iter().skip(self.printed.1) {
            println!("    notify  {}: {}", note.title, one_line(&note.body));
        }
        if queued {
            println!("    outbox  a line for the captain waits to be sent");
        }
        let entries = self.out.entries();
        for entry in entries.iter().skip(self.printed.0) {
            println!("    held    {}", one_line(&entry.act.to_string()));
        }
        self.printed = (entries.len(), posted.len());
    }
}

fn one_line(text: &str) -> String {
    let words: Vec<_> = text.split_whitespace().collect();
    let line = words.join(" ");
    match line.char_indices().nth(150) {
        Some((end, _)) => format!("{}…", &line[..end]),
        None => line,
    }
}

fn in_t3(replay: &mut Replay, board: BoardId) -> Done {
    let card = replay.card(board, "Export a trip as GPX")?;
    println!("\n== \"Export a trip as GPX\", with an agent in T3 ==");
    println!("\n> the user starts an agent");
    replay.monitor.start_agent(card, &StartOptions::default())?;
    replay.print_news(false);
    println!("    (a dry run starts nobody, so a thread of the sample database takes the seat)");

    replay.t3_says(NEW_THREAD, thread("queued", ""))?;
    let agent = CardAgent::new(THREAD, AgentStatus::Idle, replay.engine.now());
    replay.seat(card, agent)?;
    replay.t3_says(RUNS, thread("running", r#","branch":"sample/gpx""#))?;
    replay.go_on("the agent works", card)?;
    replay.t3_says(ASKS, thread("waiting", r#","pendingRequestCount":1"#))?;
    replay.go_on("it asks a question", card)?;
    replay.t3_says(ANSWERED, thread("running", ""))?;
    replay.go_on("the user answered in T3", card)?;
    let pull = |state: &str| {
        format!(r#","pullRequests":[{{"number":57,"url":"{PULL}","state":"{state}"}}]"#)
    };
    replay.t3_says(FINISHED, thread("completed", &pull("open")))?;
    replay.go_on("it finished and opened a pull request", card)?;
    replay.set(|scene| scene.pull = ("OPEN", "SUCCESS"));
    replay.go_on("the checks pass", card)?;
    replay.set(|scene| {
        scene.pull = ("MERGED", "SUCCESS");
        scene.thread = thread("completed", &pull("merged"));
    });
    replay.go_on("the pull request is merged", card)
}

fn in_rex(replay: &mut Replay, board: BoardId) -> Done {
    let card = replay.card(board, "Dark map tiles")?;
    println!("\n== \"Dark map tiles\", with an agent in a Rex pane ==");
    let repo = serde_json::from_str(r#"{"repoPath":"/sample/trailhead","repoTitle":"Trailhead"}"#)?;
    let edit = BoardCommand::Edit(board, BoardField::Rex(Some(repo)));
    replay.engine.apply(edit)?;
    let pane: RexAgentRef = serde_json::from_str(&format!(
        r#"{{"agentID":"{REX_AGENT}","sessionID":"session:0001","windowID":"window:0001",
            "blockID":"block:0001","cli":"claude","worktreeKind":"none"}}"#
    ))?;
    let mut agent = CardAgent::new("rex:block:0001", AgentStatus::Idle, replay.engine.now());
    agent.runtime = Some(RuntimeKind::Rex);
    agent.rex = Some(pane);
    replay.seat(card, agent)?;
    let steps = [
        ("running", "its hook says that it works"),
        ("waiting", "its hook says that it waits for the user"),
        ("completed", "its hook says that it finished"),
    ];
    for (state, what) in steps {
        replay.hook_says(state)?;
        replay.go_on(what, card)?;
    }
    Ok(())
}

pub fn run() -> Done {
    let dir = tempfile::tempdir()?;
    let root = DataRoot::new(dir.path().canonicalize()?)?;
    let mut replay = Replay::new(&root)?;
    let board = replay.board()?;
    replay.events.try_iter().for_each(drop);
    in_t3(&mut replay, board)?;
    in_rex(&mut replay, board)?;
    println!("\noutbound: {}", replay.out.summary());
    Ok(())
}
