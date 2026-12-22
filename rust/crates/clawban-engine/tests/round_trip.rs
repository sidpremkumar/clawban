//! Commands on real store files, saved and loaded again: nothing is lost on the way.

use std::path::{Path, PathBuf};

use clawban_domain::board::column::ColumnRole;
use clawban_domain::card::Priority;
use clawban_domain::coordinator::Captain;
use clawban_domain::ids::{BoardId, CardId, ColumnId};
use clawban_domain::inbox::{InboxItem, InboxKind};
use clawban_domain::mission::model::MissionDraft;
use clawban_domain::time::Timestamp;
use clawban_engine::command::{
    BoardCommand, By, CanvasCommand, CanvasDraft, CardCommand, CardDraft, CardField, Command,
    CoordinatorCommand, InboxCommand, MissionCommand, MoveTo, PanelEdit, SectionCommand,
    SettingsCommand, UiCommand,
};
use clawban_engine::engine::Engine;
use clawban_engine::ports::fakes::Fakes;
use clawban_store::import_v1;
use clawban_store::lock::LockedRoot;
use clawban_store::paths::DataRoot;
use clawban_store::seed::Seed;
use clawban_store::settings::MissionSettings;
use clawban_store::store::Store;
use clawban_store::workspace::Workspace;
use proptest::prelude::*;

const NOW: Timestamp = Timestamp::from_unix(1_796_904_000);
const FIXTURES: [&str; 2] = ["demo-store.json", "v0.1.147-store.json"];

fn fixture(name: &str) -> PathBuf {
    let store = Path::new(env!("CARGO_MANIFEST_DIR")).join("../clawban-store");
    store.join("tests/fixtures").join(name)
}

fn open(dir: &Path, seed: u8) -> Engine {
    let root = DataRoot::new(dir.to_owned()).expect("a data folder");
    let locked = LockedRoot::acquire(root).expect("the lock");
    let fakes = Fakes::at(NOW);
    let (store, _) = Store::open(locked, &*fakes.clock).expect("a store");
    let seed = Seed::fixed([seed; 16]);
    Engine::with_seed(store, fakes.ports(), seed).expect("an engine")
}

/// An engine over an imported fixture, and what the import made of it.
fn imported(dir: &Path, name: &str) -> (Engine, Workspace) {
    let root = DataRoot::new(dir.to_owned()).expect("a data folder");
    let locked = LockedRoot::acquire(root).expect("the lock");
    let seed = Seed::fixed([1; 16]);
    let imported = import_v1::import(
        &locked,
        &fixture(name),
        NOW,
        seed,
        clawban_store::workspace::Origin::Own,
    )
    .expect("an import");
    drop(locked);
    (open(dir, 2), imported.workspace)
}

/// Saves, quits, starts again, and checks that everything came back.
fn restarted(engine: Engine, dir: &Path, seed: u8) -> Engine {
    engine.save_now().expect("saving");
    let state = |engine: &Engine| {
        let work = engine.view().workspace().clone();
        (work, engine.settings(), engine.ui_state())
    };
    let before = state(&engine);
    drop(engine);
    let engine = open(dir, seed);
    let after = state(&engine);
    assert_eq!(after.0, before.0);
    assert_eq!((after.1, after.2), (before.1, before.2));
    engine
}

fn on_board(engine: &Engine, board: BoardId, column: ColumnId) -> Vec<Command> {
    let view = engine.view();
    let item = InboxItem::new("ib-new".into(), InboxKind::Decision, "Pick", "A or B?", NOW);
    let draft = CardDraft {
        board,
        column,
        title: "Déjà vu 🏔".to_owned(),
        notes: "Two\nlines".to_owned(),
        priority: Priority::Urgent,
        local_only: false,
    };
    let canvas = CanvasDraft {
        id: Some(board.to_string()[..8].to_lowercase()),
        title: Some("Status".to_owned()),
        html: "<h1>Hi</h1>".to_owned(),
        ..CanvasDraft::default()
    };
    let mission = MissionDraft {
        goal: "Offline maps".to_owned(),
        title: None,
        autonomy: None,
        milestone: None,
    };
    let captain = Some(Box::new(Captain::new("t-new", NOW)));
    let mut out: Vec<Command> = vec![
        BoardCommand::Rename(board, "Renamed".to_owned()).into(),
        CardCommand::Add(draft).into(),
        InboxCommand::Add {
            board,
            item: Box::new(item),
        }
        .into(),
        CanvasCommand::Publish {
            board,
            canvas: Box::new(canvas),
        }
        .into(),
        MissionCommand::Propose { board, mission }.into(),
        CoordinatorCommand::SetCaptain(board, captain).into(),
        UiCommand::Panel {
            board,
            edit: PanelEdit::Width(520.0),
        }
        .into(),
    ];
    for card in view.cards_on(board) {
        let title = CardField::Title(format!("{} again", card.title));
        out.push(CardCommand::Edit(card.id, vec![title]).into());
        let to = MoveTo::Role(ColumnRole::Done);
        out.push(
            CardCommand::Move {
                card: card.id,
                to,
                by: By::User,
            }
            .into(),
        );
    }
    out
}

#[test]
fn an_imported_store_is_the_same_after_a_restart() {
    for name in FIXTURES {
        let dir = tempfile::tempdir().expect("a folder");
        let (engine, workspace) = imported(dir.path(), name);
        assert_eq!(*engine.view().workspace(), workspace, "{name}");
        restarted(engine, dir.path(), 3);
    }
}

#[test]
fn commands_on_every_board_survive_a_restart() {
    for name in FIXTURES {
        let dir = tempfile::tempdir().expect("a folder");
        let (engine, before) = imported(dir.path(), name);
        let section = SectionCommand::Add {
            name: "Work".to_owned(),
        };
        engine.apply(section).expect("a section");
        let missions = MissionSettings {
            max_parallel_stages: 4,
        };
        engine
            .apply(SettingsCommand::Missions(Box::new(missions)))
            .expect("a setting");
        for board in &before.boards {
            for command in on_board(&engine, board.id, board.columns[0].id) {
                let words = format!("{name}: {command:?}");
                engine.apply(command).expect(&words);
            }
        }
        let engine = restarted(engine, dir.path(), 3);
        let view = engine.view();
        assert_eq!(
            view.all_cards().len(),
            before.cards.len() + before.boards.len()
        );
        assert_eq!(engine.settings().missions.max_parallel_stages, 4);
        // And again, on what was just loaded.
        let first: Vec<CardId> = view.all_cards().iter().map(|c| c.id).take(3).collect();
        for card in first {
            engine.apply(CardCommand::Delete(card)).expect("deleting");
        }
        restarted(engine, dir.path(), 4);
    }
}

/// What the property below does to the n-th card.
#[derive(Clone, Debug)]
enum Act {
    Rename(usize, String),
    Move(usize, u8),
    Notes(usize, String),
    Delete(usize),
    HandsOff(usize, bool),
}

fn act() -> impl Strategy<Value = Act> {
    prop_oneof![
        (0..20_usize, ".{1,20}").prop_map(|(i, t)| Act::Rename(i, t)),
        (0..20_usize, 0..5_u8).prop_map(|(i, c)| Act::Move(i, c)),
        (0..20_usize, "(?s).{0,40}").prop_map(|(i, t)| Act::Notes(i, t)),
        (0..20_usize).prop_map(Act::Delete),
        (0..20_usize, any::<bool>()).prop_map(|(i, on)| Act::HandsOff(i, on)),
    ]
}

fn command(engine: &Engine, act: Act) -> Option<Command> {
    let view = engine.view();
    let card = |i: usize| view.all_cards().iter().nth(i).map(|c| c.id);
    Some(
        match act {
            Act::Rename(i, title) => CardCommand::Edit(card(i)?, vec![CardField::Title(title)]),
            Act::Notes(i, notes) => CardCommand::Edit(card(i)?, vec![CardField::Notes(notes)]),
            Act::Delete(i) => CardCommand::Delete(card(i)?),
            Act::HandsOff(i, on) => CardCommand::SetHandsOff(card(i)?, on),
            Act::Move(i, column) => {
                let card = view.all_cards().iter().nth(i)?;
                let board = view.board(card.board_id)?;
                let column = board.columns.get(usize::from(column))?.id;
                let to = MoveTo::Column(column);
                CardCommand::Move {
                    card: card.id,
                    to,
                    by: By::User,
                }
            }
        }
        .into(),
    )
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 24, failure_persistence: None, ..ProptestConfig::default() })]

    /// Whatever is done to the cards, what is loaded is what was there. A refused command changes nothing.
    #[test]
    fn any_list_of_edits_survives_a_restart(acts in prop::collection::vec(act(), 1..30)) {
        let dir = tempfile::tempdir().expect("a folder");
        let (engine, _) = imported(dir.path(), FIXTURES[0]);
        for act in acts {
            let Some(command) = command(&engine, act) else { continue };
            let before = engine.view();
            if engine.apply(command).is_err() {
                let after = engine.view();
                prop_assert_eq!(before.workspace(), after.workspace());
            }
        }
        restarted(engine, dir.path(), 3);
    }
}
