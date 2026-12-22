//! The board under a finger, with the iPhone's tokens: a swipe scrolls, a tap opens, and a held card comes up.

use std::rc::Rc;

use rune::{Color, Cx, El, Env, Runtime, TouchPhase, col};

use super::*;
use crate::theme::{Palette, Theme};
use crate::tokens::Tokens;

const SIZE: (f32, f32) = (393.0, 700.0);
const FRAME: f64 = 1.0 / 60.0;
const FINGER: u64 = 1;

struct Phone {
    tokens: Tokens,
    board: BoardState,
    moves: Vec<CardMove>,
    opened: Vec<Id>,
}

fn view(phone: &Phone, cx: &mut Cx<Phone>) -> El {
    let board = Board::new(|phone: &mut Phone| Some(&mut phone.board))
        .theme(Rc::new(Theme::new(Palette::CLASSIC, phone.tokens)))
        .column_width(320.0)
        .column_controls(false)
        .empty_text("Nothing here")
        .on_move(|phone, mv, _| phone.moves.push(mv.clone()))
        .on_event(|phone, event, _| {
            if let BoardEvent::Card {
                card,
                press: CardPress::Open,
            } = event
            {
                phone.opened.push(card.clone());
            }
        });
    col().w_full().h_full().child(board.build(&phone.board, cx))
}

struct Rig {
    rt: Runtime<Phone>,
    now: f64,
}

impl Rig {
    fn new() -> Self {
        Self::with(Tokens::IPHONE)
    }

    fn with(tokens: Tokens) -> Self {
        let column = |name: &str, cards: usize| BoardColumn {
            id: name.into(),
            title: name.to_uppercase().into(),
            color: Color::WHITE,
            cards: (0..cards)
                .map(|i| BoardCard {
                    id: format!("{name}{i}").into(),
                    title: format!("Card {name}{i}").into(),
                    height: 90.0,
                })
                .collect(),
        };
        let phone = Phone {
            tokens,
            board: BoardState::new(vec![column("a", 20), column("b", 0)]),
            moves: Vec::new(),
            opened: Vec::new(),
        };
        let mut rig = Self {
            rt: Runtime::new(phone, view, SIZE, Env::new(true, 1.0)),
            now: 0.0,
        };
        rig.wait(0.1);
        rig
    }

    fn wait(&mut self, seconds: f64) {
        let end = self.now + seconds;
        while self.now < end {
            self.now += FRAME;
            self.rt.frame(FRAME);
        }
    }

    fn at(&self, key: &str) -> (f32, f32) {
        self.rt
            .find(key)
            .unwrap_or_else(|| panic!("{key} isn't built"))
    }

    fn touch(&mut self, phase: TouchPhase, (x, y): (f32, f32)) {
        self.rt.touch(FINGER, phase, x, y, self.now);
    }

    /// Moves the finger by `(dx, dy)` over ten frames.
    fn slide(&mut self, (x, y): (f32, f32), (dx, dy): (f32, f32)) -> (f32, f32) {
        for i in 1..=10 {
            let part = i as f32 / 10.0;
            self.touch(TouchPhase::Moved, (x + dx * part, y + dy * part));
            self.wait(FRAME);
        }
        (x + dx, y + dy)
    }
}

#[test]
fn a_swipe_that_starts_on_a_card_scrolls_its_column() {
    let mut rig = Rig::new();
    let (card, before) = (rig.at("a2"), rig.at("a3"));
    rig.touch(TouchPhase::Started, card);
    let end = rig.slide(card, (0.0, -120.0));
    assert!(matches!(rig.rt.state.board.drag(), DragState::Idle));
    let moved = before.1 - rig.at("a3").1;
    assert!(moved > 80.0, "the column scrolled {moved} points");
    rig.touch(TouchPhase::Ended, end);
    rig.wait(0.5);
    assert!(rig.rt.state.moves.is_empty());
    assert!(rig.rt.state.opened.is_empty());
}

#[test]
fn a_held_card_comes_up_and_moves_with_the_finger() {
    let mut rig = Rig::new();
    let card = rig.at("a0");
    rig.touch(TouchPhase::Started, card);
    rig.wait(0.3);
    assert!(matches!(rig.rt.state.board.drag(), DragState::Idle));
    rig.wait(0.4);
    assert!(
        matches!(rig.rt.state.board.drag(), DragState::Dragging { held, .. } if &*held.card == "a0"),
        "it comes up before the finger moves"
    );
    let end = rig.slide(card, (0.0, 180.0));
    rig.touch(TouchPhase::Ended, end);
    rig.wait(1.0);
    let [mv] = &rig.rt.state.moves[..] else {
        panic!("one move, not {:?}", rig.rt.state.moves);
    };
    assert_eq!((&*mv.card, mv.to.index), ("a0", 2));
    assert!(rig.rt.state.opened.is_empty());
}

#[test]
fn a_tap_opens_a_card() {
    let mut rig = Rig::new();
    let card = rig.at("a1");
    rig.touch(TouchPhase::Started, card);
    rig.wait(0.05);
    rig.touch(TouchPhase::Ended, card);
    rig.wait(0.1);
    assert_eq!(rig.rt.state.opened, [Id::from("a1")]);
    assert!(rig.rt.state.moves.is_empty());
}

#[test]
fn a_column_is_as_wide_as_asked_and_says_so_when_it_is_empty() {
    let rig = Rig::new();
    let width = |id: &str| rig.rt.state.board.frames().column(id).map(|rect| rect[2]);
    assert_eq!(width("a"), Some(320.0));
    let spoken = rig.rt.accessibility_json().to_string();
    assert!(spoken.contains("Nothing here"));
    assert!(!spoken.contains("No cards"));
}

#[test]
fn a_column_without_controls_has_no_buttons() {
    let spoken = Rig::new().rt.accessibility_json().to_string();
    for control in [
        "Change A color",
        "Add to column",
        "Collapse column",
        "Add card",
    ] {
        assert!(!spoken.contains(control), "{control}");
    }
}

/// Where column `b` starts after the board was swiped `by` points sideways.
fn swiped_sideways(tokens: Tokens, by: f32) -> Option<f32> {
    let mut rig = Rig::with(tokens);
    // On the column's name, where there is no card to drag.
    let from = (200.0, 28.0);
    rig.touch(TouchPhase::Started, from);
    let end = rig.slide(from, (-by, 0.0));
    rig.wait(0.2);
    rig.touch(TouchPhase::Ended, end);
    rig.wait(1.5);
    rig.rt.state.board.frames().column("b").map(|rect| rect[0])
}

#[test]
fn the_iphones_board_rests_on_a_column_and_the_macs_wherever_it_stops() {
    let at_rest = swiped_sideways(Tokens::IPHONE, 0.0);
    assert_eq!(at_rest, Some(14.0 + 320.0 + 10.0));
    // Too short a swipe goes back.
    assert_eq!(swiped_sideways(Tokens::IPHONE, 60.0), at_rest);
    let far = swiped_sideways(Tokens::IPHONE, 180.0).expect("column b");
    assert!(far < 100.0, "column b is at {far}");
    let mac = swiped_sideways(Tokens::MAC, 60.0).expect("column b");
    assert!((250.0..330.0).contains(&mac), "column b is at {mac}");
}
