//! Measures what editing one card costs on a large workspace while a screen holds a snapshot, and finding a mention.
//!
//! `cargo run --release -p clawban-engine --example edit_cost`

use std::error::Error;
use std::sync::Arc;
use std::time::Duration;

use clawban_domain::board::column::ColumnRole;
use clawban_domain::card::Card;
use clawban_domain::ids::{BoardId, CardId, MissionId};
use clawban_domain::mission::model::Mission;
use clawban_domain::search::mentions;
use clawban_domain::time::{Clock, SystemClock, Timestamp};
use clawban_engine::command::{BoardCommand, BoardDraft, CardCommand, CardField, ColumnsDraft};
use clawban_engine::engine::Engine;
use clawban_engine::ports::fakes::Fakes;
use clawban_store::lock::LockedRoot;
use clawban_store::paths::DataRoot;
use clawban_store::seed::Seed;
use clawban_store::store::Store;
use clawban_store::workspace::Workspace;

const NOW: Timestamp = Timestamp::from_unix(1_796_904_000);
const BOARDS: u8 = 60;
const CARDS: u8 = 100;
const MISSIONS: u8 = 3;
const EDITS: u32 = 300;

fn id(kind: u8, board: u8, n: u8) -> [u8; 16] {
    let mut id = [kind; 16];
    (id[0], id[1]) = (board, n);
    id
}

fn open(dir: &tempfile::TempDir) -> Result<(Store, Fakes), Box<dyn Error>> {
    let fakes = Fakes::at(NOW);
    let locked = LockedRoot::acquire(DataRoot::new(dir.path().to_owned())?)?;
    Ok((Store::open(locked, &*fakes.clock)?.0, fakes))
}

/// Boards with columns as the engine makes them, full of cards with long notes, and some missions.
fn large() -> Result<Workspace, Box<dyn Error>> {
    let dir = tempfile::tempdir()?;
    let (store, fakes) = open(&dir)?;
    let engine = Engine::with_seed(store, fakes.ports(), Seed::fixed([1; 16]))?;
    for n in 0..BOARDS {
        let draft = BoardDraft {
            name: format!("Board {n}"),
            columns: ColumnsDraft::Project,
            fields: vec![],
        };
        engine.apply(BoardCommand::Create(Box::new(draft)))?;
    }
    let mut work = engine.view().workspace().clone();
    let boards: Vec<_> = work
        .boards
        .iter()
        .map(|b| (b.id, b.columns.clone()))
        .collect();
    for (b, (board, columns)) in (0..).zip(&boards) {
        for n in 0..CARDS {
            let column = &columns[usize::from(n) % columns.len()];
            debug_assert!(column.role != ColumnRole::Canceled);
            let id = CardId::from_bytes(id(3, b, n));
            let mut card = Card::new(id, *board, column.id, format!("Card {n}"), NOW);
            card.notes = "What to do, in a few sentences of plain words. ".repeat(20);
            work.cards.push(card);
        }
        let missions = (0..MISSIONS).map(|n| {
            let id = MissionId::from_bytes(id(5, b, n));
            Mission::new(id, format!("Mission {n}"), "A goal. ".repeat(40), NOW)
        });
        let missions: Vec<Mission> = missions.collect();
        work.missions.insert(*board, missions.into());
    }
    Ok(work)
}

fn time(work: impl FnOnce()) -> Duration {
    let start = SystemClock.instant();
    work();
    start.elapsed()
}

/// The middle one of many: `edit` says how long each took.
fn median(edit: impl FnMut(u32) -> Duration) -> Duration {
    let mut took: Vec<_> = (0..EDITS).map(edit).collect();
    took.sort();
    took[took.len() / 2]
}

/// How many of the boards have a part that was copied.
fn copied(before: &Workspace, after: &Workspace) -> usize {
    let boards: Vec<BoardId> = before.boards.iter().map(|b| b.id).collect();
    let is_copied = |id: &BoardId| {
        let board = |w: &Workspace| {
            w.boards
                .iter()
                .find(|b| b.id == *id)
                .map(std::ptr::from_ref)
        };
        let missions = |w: &Workspace| w.missions_on(*id).as_ptr();
        let card = |w: &Workspace| {
            w.cards
                .iter()
                .find(|c| c.board_id == *id)
                .map(std::ptr::from_ref)
        };
        board(before) != board(after)
            || missions(before) != missions(after)
            || card(before) != card(after)
    };
    boards.iter().filter(|id| is_copied(id)).count()
}

fn main() -> Result<(), Box<dyn Error>> {
    let work = large()?;
    println!("{} boards, {} cards", work.boards.len(), work.cards.len());
    let edited = CardId::from_bytes(id(3, BOARDS / 2, CARDS / 2));

    let dir = tempfile::tempdir()?;
    let (store, fakes) = open(&dir)?;
    store.replace(Arc::new(work));
    let mut held = store.snapshot();
    let took = median(|n| {
        held = store.snapshot();
        time(|| {
            store.update(|work| {
                work.cards.edit(edited, |c| c.title = format!("Edit {n}"));
            });
        })
    });
    let copied_boards = copied(&held, &store.snapshot());
    println!("store.update, one card: {took:>9.1?}, {copied_boards} boards copied");

    let engine = Engine::with_seed(store, fakes.ports(), Seed::fixed([2; 16]))?;
    let mut held = engine.view();
    let mut refused = 0;
    let took = median(|n| {
        held = engine.view();
        let edit = vec![CardField::Title(format!("Command {n}"))];
        time(|| refused += u32::from(engine.apply(CardCommand::Edit(edited, edit)).is_err()))
    });
    let copied_boards = copied(held.workspace(), engine.view().workspace());
    println!("engine.apply, one card: {took:>9.1?}, {copied_boards} boards copied");
    let took = median(|n| {
        let edit = vec![CardField::Title(format!("Look {n}"))];
        refused += u32::from(engine.apply(CardCommand::Edit(edited, edit)).is_err());
        time(|| held = engine.view())
    });
    println!("engine.view after it:   {took:>9.1?}");
    let (view, mut found) = (engine.view(), 0);
    let took = median(|n| {
        let (work, query) = (view.workspace(), format!("Card {}", n % 100));
        let home = work.boards.iter().next().map(|board| board.id);
        time(|| {
            let cards = mentions::cards(&work.cards, &work.boards, &query, home, |_| None, 8);
            found += cards.len() + mentions::boards(&work.boards, &query, home, 5).len();
        })
    });
    println!("a mention, {found} found: {took:>9.1?}");
    if refused > 0 {
        return Err(format!("{refused} edits were refused").into());
    }
    Ok(())
}
