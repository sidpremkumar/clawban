//! Runs a list of commands against the demo boards in a temporary folder and prints what each one did.
//!
//! `cargo run -p clawban-engine --example engine_demo`
//!
//! With `-- monitor` it replays the lives of two cards instead: [`monitor`].
//!
//! Nothing outside that folder is read or written: the clock, the agents and everything else outside are fakes.

mod monitor;

use std::error::Error;
use std::fmt;
use std::path::PathBuf;
use std::sync::mpsc::Receiver;

use clawban_domain::board::column::ColumnRole;
use clawban_domain::board::{Board, column::Column};
use clawban_domain::card::Priority;
use clawban_domain::ids::{BoardId, CardId, MissionId};
use clawban_domain::inbox::messages::Responder;
use clawban_domain::mission::MissionEvent;
use clawban_domain::mission::phase::MissionAutonomy;
use clawban_domain::time::Timestamp;
use clawban_engine::command::{
    BoardCommand, BoardDraft, By, CardCommand, CardDraft, CardField, ColumnsDraft, Command,
    InboxCommand, MissionCommand, MoveTo, Observed, Outcome,
};
use clawban_engine::engine::Engine;
use clawban_engine::events::{Change, Errand, Event};
use clawban_engine::ports::fakes::Fakes;
use clawban_engine::query::View;
use clawban_engine::services;
use clawban_store::import_v1;
use clawban_store::lock::LockedRoot;
use clawban_store::paths::DataRoot;
use clawban_store::seed::Seed;
use clawban_store::store::Store;

/// 2026-12-10 12:00 UTC, a while after everything in the demo store.
const NOW: Timestamp = Timestamp::from_unix(1_796_904_000);

/// How much there is of everything.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Counts {
    boards: usize,
    cards: usize,
    inbox: usize,
    missions: usize,
}

impl Counts {
    fn of(view: &View) -> Self {
        let work = view.workspace();
        let missions = work.missions.values().flat_map(|m| m.iter());
        Self {
            boards: work.boards.len(),
            cards: work.cards.len(),
            inbox: work.boards.iter().map(Board::open_inbox_count).sum(),
            missions: missions.filter(|m| m.phase.is_open()).count(),
        }
    }
}

impl fmt::Display for Counts {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            boards,
            cards,
            inbox,
            missions,
        } = self;
        write!(
            f,
            "{boards} boards, {cards} cards, {inbox} open inbox items, {missions} open missions"
        )
    }
}

struct Demo {
    engine: Engine,
    events: Receiver<Event>,
}

impl Demo {
    /// Applies a command and prints what came of it.
    fn run(&self, what: &str, command: impl Into<Command>) -> Result<Outcome, Box<dyn Error>> {
        let before = Counts::of(&self.engine.view());
        println!("> {what}");
        let outcome = self.engine.apply(command)?;
        let view = self.engine.view();
        for event in self.events.try_iter() {
            println!("    {}", told(&event, &view));
        }
        println!("    before: {before}");
        println!("    after:  {}\n", Counts::of(&view));
        Ok(outcome)
    }

    fn board(&self, name: &str) -> Result<Board, Box<dyn Error>> {
        let view = self.engine.view();
        let board = view.boards().into_iter().find(|b| b.name == name).cloned();
        Ok(board.ok_or_else(|| format!("no board {name}"))?)
    }

    fn column(&self, board: BoardId, role: ColumnRole) -> Result<Column, Box<dyn Error>> {
        let view = self.engine.view();
        let column = view.board(board).and_then(|b| b.column_for(role)).cloned();
        Ok(column.ok_or("no such column")?)
    }
}

/// An event with names instead of ids.
fn told(event: &Event, view: &View) -> String {
    let board = |id: &BoardId| view.board(*id).map_or("(gone)", |b| &b.name).to_owned();
    let card = |id: &CardId| view.card(*id).map_or("(gone)", |c| &c.title).to_owned();
    match event {
        Event::Change(change) => match change {
            Change::BoardsChanged => "changed: the list of boards".to_owned(),
            Change::BoardChanged(id) => format!("changed: board \"{}\"", board(id)),
            Change::CardsChanged(id) => format!("changed: cards of \"{}\"", board(id)),
            Change::CardChanged(id) => format!("changed: card \"{}\"", card(id)),
            Change::InboxChanged(id) => format!("changed: inbox of \"{}\"", board(id)),
            Change::MissionsChanged(id) => format!("changed: missions of \"{}\"", board(id)),
            other => format!("changed: {other:?}"),
        },
        Event::Errand(errand) => match errand {
            Errand::LogMove { .. } => "to do: note the move in the log".to_owned(),
            Errand::PushToLinear(id) => format!("to do: push \"{}\" to Linear", board(id)),
            Errand::Mission { effect, .. } => {
                let effect = format!("{effect:?}");
                let kind = effect.split([' ', '(', '{']).next();
                format!("to do: mission effect {}", kind.unwrap_or_default())
            }
            other => format!("to do: {other:?}"),
        },
    }
}

fn scripted(demo: &Demo) -> Result<(), Box<dyn Error>> {
    let trailhead = demo.board("Trailhead")?;
    let draft = BoardDraft {
        name: "Winter trip".to_owned(),
        columns: ColumnsDraft::Personal,
        fields: vec![],
    };
    let made = demo.run(
        "create board \"Winter trip\"",
        BoardCommand::Create(Box::new(draft)),
    )?;
    let trip = made.made.board().ok_or("no board")?;

    let todo = demo.column(trip, ColumnRole::Todo)?;
    let mut cards = Vec::new();
    for title in ["Book the hut", "Wax the skis"] {
        let draft = CardDraft {
            board: trip,
            column: todo.id,
            title: title.to_owned(),
            notes: String::new(),
            priority: Priority::None,
            local_only: false,
        };
        let made = demo.run(&format!("add card \"{title}\""), CardCommand::Add(draft))?;
        cards.push(made.made.card().ok_or("no card")?);
    }
    let edit = vec![CardField::Priority(Priority::High)];
    demo.run(
        "\"Book the hut\" is urgent",
        CardCommand::Edit(cards[0], edit),
    )?;
    let to = MoveTo::Role(ColumnRole::Done);
    let by = By::User;
    let card = cards[1];
    demo.run(
        "move \"Wax the skis\" to Done",
        CardCommand::Move { card, to, by },
    )?;

    let item = trailhead.open_inbox().next().ok_or("no open inbox item")?;
    let answer = InboxCommand::Answer {
        board: trailhead.id,
        item: item.id.clone(),
        answer: "Metric, with a setting for miles".to_owned(),
        by: Responder::User,
    };
    demo.run(&format!("answer inbox item \"{}\"", item.summary), answer)?;

    let view = demo.engine.view();
    let missions = view.missions_on(trailhead.id).iter();
    let mission = missions
        .clone()
        .find(|m| m.title == "Search overhaul")
        .ok_or("no mission")?;
    let step = |mission: MissionId, event| MissionCommand::Step {
        board: trailhead.id,
        mission,
        event: Box::new(event),
        seen: Box::new(Observed::default()),
    };
    let autonomy = MissionAutonomy::PauseEachStage;
    let start = MissionEvent::PlanningStarted { autonomy };
    demo.run("start mission \"Search overhaul\"", step(mission.id, start))?;
    let cancel = MissionEvent::CancelConfirmed {
        delete_unstarted: true,
    };
    demo.run(
        "cancel mission \"Search overhaul\"",
        step(mission.id, cancel),
    )?;
    Ok(())
}

fn open(root: &DataRoot, fakes: &Fakes, seed: u8) -> Result<Engine, Box<dyn Error>> {
    let (store, _) = Store::open(LockedRoot::acquire(root.clone())?, &*fakes.clock)?;
    let seed = Seed::fixed([seed; 16]);
    Ok(Engine::with_seed(store, fakes.ports(), seed)?)
}

fn main() -> Result<(), Box<dyn Error>> {
    match std::env::args().nth(1).as_deref() {
        None => commands(),
        Some("monitor") => monitor::run(),
        Some(other) => Err(format!("no such mode: {other}").into()),
    }
}

fn commands() -> Result<(), Box<dyn Error>> {
    let dir = tempfile::tempdir()?;
    let root = DataRoot::new(dir.path().to_owned())?;
    let demo_store = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../clawban-store/tests/fixtures/demo-store.json");
    let locked = LockedRoot::acquire(root.clone())?;
    import_v1::import(
        &locked,
        &demo_store,
        NOW,
        Seed::fixed([1; 16]),
        clawban_store::workspace::Origin::Own,
    )?;
    drop(locked);

    let fakes = Fakes::at(NOW);
    let engine = open(&root, &fakes, 2)?;
    println!("demo store: {}\n", Counts::of(&engine.view()));
    let running = services::start(&engine, services::Config::default())?;
    let demo = Demo {
        events: engine.subscribe(),
        engine,
    };
    scripted(&demo)?;

    running.stop();
    demo.engine.save_now()?;
    let before = demo.engine.view().workspace().clone();
    drop(demo);
    let engine = open(&root, &fakes, 3)?;
    if *engine.view().workspace() != before {
        return Err("reload: different".into());
    }
    println!("reload: identical");
    Ok(())
}
