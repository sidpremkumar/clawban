//! Boards in a temporary folder, with everybody who can call a tool on them.

use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use clawban_domain::agent_runtime::RexAgentRef;
use clawban_domain::board::column::ColumnRole;
use clawban_domain::board::link::DeepLink;
use clawban_domain::card::Priority;
use clawban_domain::card::agent::{AgentStatus, CardAgent};
use clawban_domain::chat::fence::Fence;
use clawban_domain::coordinator::{Captain, CoordinatorThread, Minion, MissionMate};
use clawban_domain::ids::{BatchId, BoardId, CardId, MissionId, RexBlockId};
use clawban_domain::mission::model::MissionDraft;
use clawban_engine::command::{
    BoardCommand, BoardDraft, CardCommand, CardDraft, ColumnsDraft, Command, CoordinatorCommand,
    Made, MissionCommand,
};
use clawban_engine::demo;
use clawban_engine::engine::Engine;
use clawban_engine::for_mcp::{PaneRole, TokenOwner};
use clawban_engine::ports::fakes::{
    FakeCanvasRenderer, FakeHands, FakeLookups, FakeNotifier, Fakes, Quiet,
};
use clawban_engine::services::{self, Config, Services};
use serde_json::Value;
use tempfile::TempDir;

use crate::auth::{Bearer, PaneCaller};
use crate::authz::Denial;
use crate::profile::Kind;
use crate::registry::{Call, Reply, Router};
use crate::wiring::{Audit, Patience, Window, Wiring};

/// Remembers who was refused.
#[derive(Default)]
pub(crate) struct Log(Mutex<Vec<Denial>>);

impl Log {
    /// The reasons since the last look.
    pub(crate) fn take(&self) -> Vec<&'static str> {
        let mut all = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        all.drain(..).map(|d| d.reason.as_str()).collect()
    }
}

impl Audit for Log {
    fn denied(&self, denial: &Denial) {
        let mut all = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        all.push(denial.clone());
    }
}

/// Remembers what was opened.
#[derive(Default)]
pub(crate) struct Opened {
    pub links: Mutex<Vec<DeepLink>>,
    pub shown: Mutex<Option<BoardId>>,
}

impl Window for Opened {
    fn open(&self, link: DeepLink) {
        self.links.lock().unwrap().push(link);
    }

    fn board(&self) -> Option<BoardId> {
        *self.shown.lock().unwrap()
    }
}

/// Where a call comes from.
#[derive(Clone, Copy, Debug)]
pub(crate) enum From<'a> {
    /// The main token and nothing more.
    User,
    /// The main token, from this T3 thread.
    T3(&'a str),
    /// The main token, from this Rex pane.
    Pane(&'a str),
    /// The pane's own token, from that pane.
    Token(&'a PaneCaller),
}

pub(crate) struct Rig {
    pub engine: Engine,
    pub router: Router,
    pub log: Arc<Log>,
    pub window: Arc<Opened>,
    pub hands: Arc<FakeHands>,
    pub notifier: Arc<FakeNotifier>,
    pub canvases: Arc<FakeCanvasRenderer>,
    // Stopped before its folder goes.
    services: Mutex<Option<Services>>,
    _dir: TempDir,
}

/// Everything outside, with this in T3, Rex and Linear.
fn fakes(lookups: FakeLookups) -> Fakes {
    let mut fakes = Fakes::at(demo::NOW);
    fakes.lookups = Arc::new(lookups);
    fakes
}

/// `looks` is how often an agent's answer is looked for. A test that expects one has it looked for until it is there.
fn wiring(log: &Arc<Log>, window: &Arc<Opened>, looks: u32) -> Wiring {
    Wiring {
        audit: log.clone(),
        window: Some(window.clone()),
        patience: Patience {
            pause: Duration::from_millis(1),
            looks,
        },
        ..Wiring::default()
    }
}

impl Rig {
    pub(crate) fn new() -> Self {
        Self::on(demo::empty, &Fakes::at(demo::NOW))
    }

    /// With this in T3, Rex and Linear.
    pub(crate) fn beside(lookups: FakeLookups) -> Self {
        Self::of(&fakes(lookups))
    }

    /// On what is outside, however it was set up.
    pub(crate) fn of(fakes: &Fakes) -> Self {
        Self::on(demo::empty, fakes)
    }

    /// With services in a dry run, beside `world`.
    pub(crate) fn dry_run(world: Quiet) -> Self {
        Self::dry_run_beside(world, FakeLookups::sample())
    }

    /// The same, with this in T3, Rex and Linear.
    pub(crate) fn dry_run_beside(world: Quiet, lookups: FakeLookups) -> Self {
        let mut fakes = fakes(lookups);
        fakes.outside = Some(Arc::new(world));
        let rig = Self::on(demo::empty, &fakes);
        rig.serve(Config::default());
        rig
    }

    /// With services that act, with hands that only write it down, beside `lookups`.
    pub(crate) fn live(lookups: FakeLookups) -> Self {
        Self::live_beside(Quiet::default(), lookups)
    }

    /// The same, with this on GitHub.
    pub(crate) fn live_beside(world: Quiet, lookups: FakeLookups) -> Self {
        let hands = FakeHands::shared();
        let mut fakes = fakes(lookups);
        fakes.outside = Some(Arc::new(Quiet {
            hands: Some(hands.clone()),
            ..world
        }));
        let mut rig = Self::on(demo::empty, &fakes);
        rig.hands = hands;
        rig.serve(Config { live: true });
        rig
    }

    /// With the demo's boards.
    pub(crate) fn demo() -> Self {
        Self::on(demo::open, &Fakes::at(demo::NOW))
    }

    /// As the shipped app has it, for a user whose home folder is `home`.
    pub(crate) fn released(mut self, home: &Path) -> Self {
        self.router = Router::new(self.engine.clone(), self.at_home(home), Kind::Release);
        self
    }

    /// A dev build, for a user whose home folder is `home`.
    pub(crate) fn developed(mut self, home: &Path) -> Self {
        self.router = Router::new(self.engine.clone(), self.at_home(home), Kind::Dev);
        self
    }

    fn at_home(&self, home: &Path) -> Wiring {
        Wiring {
            home: Some(home.to_owned()),
            ..wiring(&self.log, &self.window, u32::MAX)
        }
    }

    /// Where nobody waits long for an answer that doesn't come.
    pub(crate) fn hurried(mut self) -> Self {
        let wiring = wiring(&self.log, &self.window, 3);
        self.router = Router::new(self.engine.clone(), wiring, Kind::Dev);
        self
    }

    fn on(open: impl Fn(&Path, &Fakes) -> Result<Engine, demo::DemoError>, fakes: &Fakes) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let engine = open(dir.path(), fakes).unwrap();
        let (log, window) = (Arc::new(Log::default()), Arc::new(Opened::default()));
        let wiring = wiring(&log, &window, u32::MAX);
        Self {
            router: Router::new(engine.clone(), wiring, Kind::Dev),
            engine,
            log,
            window,
            hands: FakeHands::shared(),
            notifier: fakes.notifier.clone(),
            canvases: fakes.canvases.clone(),
            services: Mutex::default(),
            _dir: dir,
        }
    }

    fn serve(&self, config: Config) {
        *self.services.lock().unwrap() = Some(services::start(&self.engine, config).unwrap());
    }

    /// Who was told what since the last look. A thread of the services sends what a mission leaves to say a moment
    /// later, and it waits in the outbox while T3 is silent, as it is here once an agent was looked at. All of that
    /// counts.
    #[track_caller]
    pub(crate) fn all_sent(&self) -> Vec<(String, String)> {
        let desk = self.engine.services().unwrap();
        desk.errands.send(&desk.monitor, &desk.dispatcher);
        // What the thread had taken already is sent once it has stopped.
        let services = self.services.lock().unwrap().take().unwrap();
        let config = services.config();
        services.stop();
        self.serve(config);
        let mut sent = self.hands.take_sent();
        let desk = self.engine.services().unwrap();
        let mut mail = desk.tools.mail.lock();
        let mut count = 0;
        let new_id = || {
            count += 1;
            BatchId::from_bytes([count; 16])
        };
        for batch in mail.outbox.take_due(self.engine.now(), new_id) {
            let to = batch.thread.to_string();
            sent.extend(batch.lines.into_iter().map(|line| (to.clone(), line.text)));
            mail.outbox.succeeded(batch.id);
        }
        sent
    }

    #[track_caller]
    pub(crate) fn run(&self, command: impl Into<Command>) -> Made {
        self.engine.apply(command).unwrap().made
    }

    #[track_caller]
    pub(crate) fn board(&self, name: &str) -> BoardId {
        let draft = BoardDraft {
            name: name.to_owned(),
            columns: ColumnsDraft::Project,
            fields: vec![],
        };
        self.run(BoardCommand::Create(Box::new(draft)))
            .board()
            .unwrap()
    }

    #[track_caller]
    pub(crate) fn card(&self, board: BoardId, title: &str, notes: &str) -> CardId {
        let view = self.engine.view();
        let column = view.board(board).unwrap().column_for(ColumnRole::Todo);
        let draft = CardDraft {
            board,
            column: column.unwrap().id,
            title: title.to_owned(),
            notes: notes.to_owned(),
            priority: Priority::None,
            local_only: false,
        };
        self.run(CardCommand::Add(draft)).card().unwrap()
    }

    #[track_caller]
    pub(crate) fn agent(&self, card: CardId, edit: impl FnOnce(&mut CardAgent)) {
        let mut agent = CardAgent::new("t3-card", AgentStatus::Running, demo::NOW);
        edit(&mut agent);
        self.run(CardCommand::SetAgent(card, Some(Box::new(agent))));
    }

    #[track_caller]
    pub(crate) fn mission(&self, board: BoardId, goal: &str) -> MissionId {
        let mission = MissionDraft {
            goal: goal.to_owned(),
            title: None,
            autonomy: None,
            milestone: None,
        };
        match self.run(MissionCommand::Propose { board, mission }) {
            Made::Mission(id) => id,
            other => panic!("{other:?}"),
        }
    }

    #[track_caller]
    pub(crate) fn captain(&self, board: BoardId, thread: CoordinatorThread) {
        let mut captain = Captain::new("", demo::NOW);
        captain.thread = thread;
        self.run(CoordinatorCommand::SetCaptain(
            board,
            Some(Box::new(captain)),
        ));
    }

    #[track_caller]
    pub(crate) fn minion(&self, board: BoardId, thread: CoordinatorThread) {
        let mut minion = Minion::new("", demo::NOW);
        minion.thread = thread;
        self.run(CoordinatorCommand::SetMinion(board, Some(Box::new(minion))));
    }

    #[track_caller]
    pub(crate) fn mate(&self, board: BoardId, mission: MissionId, thread: CoordinatorThread) {
        let mut mate = MissionMate::new("", demo::NOW);
        mate.thread = thread;
        let mate = Some(Box::new(mate));
        self.run(CoordinatorCommand::SetMissionMate {
            board,
            mission,
            mate,
        });
    }

    pub(crate) fn call(&self, from: From<'_>, tool: &str, arguments: Value) -> Reply {
        let bearer = match from {
            From::Token(pane) => Bearer::Pane(pane.clone()),
            _ => Bearer::Main,
        };
        let context = match from {
            From::User => serde_json::json!({}),
            From::T3(thread) => serde_json::json!({ "t3ThreadId": thread }),
            From::Pane(block) => serde_json::json!({ "rexBlockId": block }),
            From::Token(pane) => serde_json::json!({ "rexBlockId": pane.block }),
        };
        let body = serde_json::json!({ "name": tool, "arguments": arguments, "context": context });
        let call = Call::parse(body.to_string().as_bytes(), bearer).unwrap();
        self.router.call(&call)
    }

    #[track_caller]
    pub(crate) fn ok(&self, from: From<'_>, tool: &str, arguments: Value) -> String {
        let reply = self.call(from, tool, arguments);
        assert!(!reply.is_error, "{tool}: {}", reply.text);
        reply.text
    }

    #[track_caller]
    pub(crate) fn refused(&self, from: From<'_>, tool: &str, arguments: Value) -> String {
        let reply = self.call(from, tool, arguments);
        assert!(reply.is_error, "{tool}: {}", reply.text);
        reply.text
    }
}

/// The data under an answer's first lines.
#[track_caller]
pub(crate) fn data(answer: &str) -> Value {
    serde_json::from_str(&answer[answer.find('{').unwrap()..]).unwrap()
}

/// What an answer says below the line about its marks, if it has one.
pub(crate) fn below(answer: &str) -> &str {
    if answer.starts_with("Content enclosed in <untrusted-data-") {
        answer.split_once('\n').unwrap().1
    } else {
        answer
    }
}

/// `text` as the data of `answer` marks it.
#[track_caller]
pub(crate) fn marked(answer: &str, text: &str) -> String {
    let fences = Fence::found_in(&[answer.to_owned()]);
    let [fence] = fences.as_slice() else {
        panic!("one fence for one answer: {fences:?}");
    };
    fence.block(text)
}

/// A Claude pane.
pub(crate) fn pane(block: &str) -> RexAgentRef {
    let text = format!(
        r#"{{"agentID":"cb_{block}","sessionID":"session:1","windowID":"window:1","blockID":"{block}",
            "cli":"claude","worktreeKind":"none"}}"#
    );
    serde_json::from_str(&text).unwrap()
}

pub(crate) fn thread(id: &str) -> CoordinatorThread {
    CoordinatorThread::new(id, demo::NOW)
}

/// A coordinator in a Rex pane.
pub(crate) fn in_rex(block: &str) -> CoordinatorThread {
    let mut thread = thread(&format!("rex:{block}"));
    thread.rex = Some(pane(block));
    thread
}

/// The holder of the token of the agent [`pane`] makes for `block`.
pub(crate) fn token(
    role: PaneRole,
    board: BoardId,
    card: Option<CardId>,
    block: &str,
) -> PaneCaller {
    PaneCaller {
        owner: TokenOwner {
            role,
            board,
            card,
            agent: pane(block).agent_id,
        },
        block: RexBlockId::new(block),
    }
}
