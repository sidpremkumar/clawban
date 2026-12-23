use clawban_domain::ids::ColumnId;
use proptest::prelude::*;

use super::*;
use crate::testing::NOW;

fn board(n: u8) -> BoardId {
    BoardId::from_bytes([n; 16])
}

fn id(n: u8) -> CardId {
    CardId::from_bytes([n; 16])
}

fn card(n: u8, on: u8) -> Card {
    let column = ColumnId::from_bytes([1; 16]);
    Card::new(id(n), board(on), column, format!("Card {n}"), NOW)
}

/// The address of a board's cards: the same one means they weren't copied.
fn address(cards: &Cards, on: u8) -> *const Card {
    cards.on(board(on)).as_ptr()
}

#[test]
fn a_change_copies_the_cards_of_its_board_only() {
    let mut cards: Cards = (0..30).map(|n| card(n, n % 3)).collect();
    let held = cards.clone();
    cards.edit(id(4), |c| c.title = "New".to_owned());
    assert_ne!(address(&cards, 1), address(&held, 1));
    for untouched in [0, 2] {
        assert_eq!(address(&cards, untouched), address(&held, untouched));
    }
    assert_eq!(
        held.get(id(4)).unwrap().title,
        "Card 4",
        "who holds a copy sees no change"
    );
    let changed = cards.changed_since(&held);
    assert_eq!(changed, [(held.on(board(1)), cards.on(board(1)))]);
    // Nobody holds the new copy, so the next change is made in place.
    let before = address(&cards, 1);
    cards.edit(id(7), |c| c.title = "Newer".to_owned());
    assert_eq!(address(&cards, 1), before);
}

#[test]
fn a_change_that_changes_nothing_copies_nothing() {
    let mut cards: Cards = (0..30).map(|n| card(n, n % 3)).collect();
    let held = cards.clone();
    cards.put(card(4, 1));
    cards.put(card(99, 1));
    assert_eq!(cards.edit(id(99), |_| ()), None);
    cards.remove(id(99));
    cards.edit_some(|c| c.board_id != board(0), |_| ());
    assert!(cards.changed_since(&held).is_empty());
    assert_eq!(cards, held);
}

#[test]
fn places_find_cards_and_are_ordered_as_they_are() {
    let cards: Cards = [(1, 2), (2, 1), (3, 2)]
        .map(|(n, on)| card(n, on))
        .into_iter()
        .collect();
    let mut placed: Vec<_> = cards.placed().collect();
    placed.sort_by_key(|(place, _)| *place);
    let order: Vec<_> = placed.iter().map(|(_, c)| c.id).collect();
    assert_eq!(order, [1, 2, 3].map(id));
    assert!(placed.iter().all(|(place, card)| cards[*place] == **card));
}

/// Something done to a list of cards.
#[derive(Clone, Debug)]
enum Act {
    Push(u8, u8),
    Rename(u8),
    MoveTo(u8, u8),
    Remove(u8),
    RemoveBoard(u8),
    /// Everything on one board at once: renames the first, drops the last and adds one.
    Rework(u8, u8),
}

fn act() -> impl Strategy<Value = Act> {
    let (card, board) = (0..24_u8, 0..4_u8);
    prop_oneof![
        3 => (card.clone(), board.clone()).prop_map(|(n, on)| Act::Push(n, on)),
        2 => card.clone().prop_map(Act::Rename),
        3 => (card.clone(), board.clone()).prop_map(|(n, on)| Act::MoveTo(n, on)),
        1 => card.clone().prop_map(Act::Remove),
        1 => board.clone().prop_map(Act::RemoveBoard),
        1 => (card, board).prop_map(|(n, on)| Act::Rework(n, on)),
    ]
}

fn rework(list: &mut Vec<Card>, new: Option<Card>) {
    if let Some(first) = list.first_mut() {
        first.title += "!";
    }
    if list.len() > 1 {
        list.pop();
    }
    list.extend(new);
}

proptest! {
    #![proptest_config(ProptestConfig { failure_persistence: None, ..ProptestConfig::default() })]

    /// Whatever is done, the cards are the ones a plain list would have, in its order, and a copy taken before stays as
    /// it was.
    #[test]
    fn cards_are_kept_as_a_plain_list_keeps_them(acts in prop::collection::vec(act(), 0..40)) {
        let (mut cards, mut list) = (Cards::default(), Vec::<Card>::new());
        for act in acts {
            let (held, was) = (cards.clone(), list.clone());
            let is_there = |n: u8| was.iter().any(|c| c.id == id(n));
            match act {
                Act::Push(n, on) if !is_there(n) => {
                    cards.push(card(n, on));
                    list.push(card(n, on));
                }
                Act::Push(..) => {}
                Act::Rename(n) => {
                    cards.edit(id(n), |c| c.title += "?");
                    list.iter_mut().filter(|c| c.id == id(n)).for_each(|c| c.title += "?");
                }
                Act::MoveTo(n, on) => {
                    cards.edit(id(n), |c| c.board_id = board(on));
                    list.iter_mut().filter(|c| c.id == id(n)).for_each(|c| c.board_id = board(on));
                }
                Act::Remove(n) => {
                    cards.remove(id(n));
                    list.retain(|c| c.id != id(n));
                }
                Act::RemoveBoard(on) => {
                    cards.remove_board(board(on));
                    list.retain(|c| c.board_id != board(on));
                }
                Act::Rework(n, on) => {
                    let new = (!is_there(n)).then(|| card(n, on));
                    cards.edit_some(|c| c.board_id == board(on), |l| rework(l, new.clone()));
                    let picked = |c: &Card| c.board_id == board(on);
                    let mut mine: Vec<_> = list.iter().filter(|c| picked(c)).cloned().collect();
                    rework(&mut mine, new);
                    list.retain(|c| !picked(c) || mine.iter().any(|m| m.id == c.id));
                    for card in mine {
                        match list.iter_mut().find(|c| c.id == card.id) {
                            Some(old) => *old = card,
                            None => list.push(card),
                        }
                    }
                }
            }
            prop_assert!(cards.iter().eq(&list), "{cards:?}\\n{list:?}");
            prop_assert!(held.iter().eq(&was));
            prop_assert_eq!((cards.len(), cards.is_empty()), (list.len(), list.is_empty()));
            for on in 0..4 {
                let here = list.iter().filter(|c| c.board_id == board(on));
                prop_assert!(cards.on(board(on)).iter().eq(here));
            }
            prop_assert_eq!(&cards, &Cards::from(list.clone()));
        }
    }
}
