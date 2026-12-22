//! `MainThreadBudgetTests`: what a window does all the time must not get slower with everything the user has. The rest of
//! that file is held by tests of the engine and the store, which S21's test map names.

use std::time::Duration;

use clawban_domain::card::Priority;
use clawban_domain::ids::CardId;
use clawban_engine::command::{
    BoardCommand, BoardDraft, CardCommand, CardDraft, CardField, ColumnsDraft,
};
use clawban_engine::engine::Engine;
use clawban_engine::events::{Change, Event};

use crate::platform::main_thread::cpu_time;
use crate::testing::{Demo, demo_engine};

const CARDS: usize = 75;

/// As many boards of 75 cards, and the cards of the first.
fn boards(count: usize) -> (Demo, Vec<CardId>) {
    let demo = demo_engine();
    let engine = &demo.engine;
    let mut first = None;
    for number in 0..count {
        let name = format!("Board {number}");
        let draft = BoardDraft {
            name: name.clone(),
            columns: ColumnsDraft::Project,
            fields: Vec::new(),
        };
        engine.apply(BoardCommand::Create(Box::new(draft))).unwrap();
        let board = demo.board(&name);
        let columns = engine.view().board(board).unwrap().columns.clone();
        for card in 0..CARDS {
            let draft = CardDraft {
                board,
                column: columns[card % columns.len()].id,
                title: format!("Card {number}-{card} with a reasonably long title"),
                notes: "Notes line. ".repeat(40),
                priority: Priority::Medium,
                local_only: true,
            };
            engine.apply(CardCommand::Add(draft)).unwrap();
        }
        first.get_or_insert(board);
    }
    let first = first.unwrap();
    let view = engine.view();
    let cards = view.cards_on(first).map(|card| card.id).collect();
    (demo, cards)
}

fn edit(engine: &Engine, card: CardId, number: usize) {
    let notes = CardField::Notes(format!("Update {number}"));
    engine.apply(CardCommand::Edit(card, vec![notes])).unwrap();
}

/// What it costs to change each card once. In this thread's own work, so waiting for a busy machine doesn't count.
fn cost(engine: &Engine, cards: &[CardId], round: usize) -> Duration {
    let start = cpu_time();
    for (index, card) in cards.iter().enumerate() {
        edit(engine, *card, round * cards.len() + index);
    }
    cpu_time() - start
}

#[test]
fn a_change_to_one_card_costs_much_the_same_on_40_boards_as_on_one() {
    let (few, many) = (boards(1), boards(40));
    let (mut one, mut forty) = (Duration::MAX, Duration::MAX);
    // The cheapest go of each counts: others are dearer for what else runs, but dearer code makes every one so.
    for round in 0..20 {
        one = one.min(cost(&few.0.engine, &few.1, round));
        forty = forty.min(cost(&many.0.engine, &many.1, round));
        if round >= 2 && forty < one * 5 {
            break;
        }
    }
    assert!(
        forty < one * 5,
        "75 edits cost {one:?} on one board and {forty:?} on 40"
    );

    // And only that card is drawn again.
    let (demo, cards) = &many;
    let heard = demo.engine.subscribe();
    edit(&demo.engine, cards[0], 0);
    let told: Vec<_> = heard.try_iter().collect();
    assert!(
        matches!(told[..], [Event::Change(Change::CardChanged(card))] if card == cards[0]),
        "{told:?}"
    );
}
