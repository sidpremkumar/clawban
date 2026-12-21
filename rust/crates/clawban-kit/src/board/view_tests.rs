//! The board driven through a windowless app: pointer, keys and what a screen reader hears.

use rune::{Color, Cx, El, Env, Key, KeyEvent, Mods, Runtime, col};

use super::*;

const FRAME: f64 = 1.0 / 60.0;
const HEIGHT: f32 = 60.0;

struct TestApp {
    board: BoardState,
    moves: Vec<CardMove>,
}

fn view(app: &TestApp, cx: &mut Cx<TestApp>) -> El {
    let board =
        Board::new(|app: &mut TestApp| Some(&mut app.board)).on_move(|app: &mut TestApp, mv, _| {
            app.moves.push(mv.clone());
        });
    col().w_full().h_full().child(board.build(&app.board, cx))
}

/// Columns `a`, `b`, … with this many cards each, called `a0`, `a1`, ….
fn columns(counts: &[usize]) -> Vec<BoardColumn> {
    ('a'..)
        .zip(counts)
        .map(|(name, count)| BoardColumn {
            id: name.to_string().into(),
            title: name.to_uppercase().to_string().into(),
            color: Color::WHITE,
            cards: (0..*count)
                .map(|i| BoardCard {
                    id: format!("{name}{i}").into(),
                    title: format!("Card {name}{i}").into(),
                    height: HEIGHT,
                })
                .collect(),
        })
        .collect()
}

/// The app, and what a screen reader has been told since it was last asked.
struct Rig(Runtime<TestApp>, Vec<String>);

impl Rig {
    fn new(counts: &[usize]) -> Self {
        let app = TestApp {
            board: BoardState::new(columns(counts)),
            moves: Vec::new(),
        };
        let rt = Runtime::new(app, view, (940.0, 600.0), Env::new(true, 1.0));
        let mut rig = Self(rt, Vec::new());
        rig.frames(3);
        rig
    }

    fn frames(&mut self, count: usize) {
        for _ in 0..count {
            // Rune hands these to the system as frames go by, so read them before the next one.
            self.1.extend(
                self.0
                    .take_announcements()
                    .into_iter()
                    .map(|(text, _)| text),
            );
            self.0.frame(FRAME);
        }
    }

    fn at(&self, key: &str) -> (f32, f32) {
        self.0
            .find(key)
            .unwrap_or_else(|| panic!("{key} isn't built"))
    }

    fn built(&self, key: &str) -> bool {
        self.0.find(key).is_some()
    }

    fn glide(&mut self, from: (f32, f32), to: (f32, f32)) {
        for i in 1..=12 {
            let part = i as f32 / 12.0;
            self.0.pointer_move(
                from.0 + (to.0 - from.0) * part,
                from.1 + (to.1 - from.1) * part,
            );
            self.frames(1);
        }
    }

    /// Presses a card and carries it to `to`, without letting go.
    fn carry(&mut self, card: &str, to: (f32, f32)) {
        let from = self.at(card);
        self.0.pointer_move(from.0, from.1);
        self.0.pointer_down(from.0, from.1);
        self.glide(from, to);
    }

    fn drop_at(&mut self, (x, y): (f32, f32)) {
        self.0.pointer_up(x, y);
        self.frames(90);
    }

    fn key(&mut self, key: Key) {
        self.0.key(KeyEvent {
            key,
            mods: Mods::default(),
        });
        self.frames(3);
    }

    fn space(&mut self) {
        self.key(Key::Text(" ".into()));
    }

    fn state(&self) -> &BoardState {
        &self.0.state.board
    }

    fn slot(&self, card: &str) -> Slot {
        self.state().find(card).unwrap()
    }

    fn target(&self) -> Option<Slot> {
        match self.state().drag() {
            DragState::Dragging { target, .. } => target.clone(),
            DragState::Lifted { target, .. } => Some(target.clone()),
            _ => None,
        }
    }

    fn heard(&mut self) -> Vec<String> {
        std::mem::take(&mut self.1)
    }
}

#[test]
fn a_card_goes_to_any_other_column() {
    for (card, over, to) in [("a0", "b1", "b"), ("b2", "c0", "c"), ("c1", "a2", "a")] {
        let mut rig = Rig::new(&[3, 3, 3]);
        let (x, y) = rig.at(over);
        rig.carry(card, (x, y + 10.0));
        assert_eq!(rig.target().map(|slot| slot.column), Some(to.into()));
        rig.drop_at((x, y + 10.0));
        assert_eq!(&*rig.slot(card).column, to);
        assert_eq!(rig.0.state.moves.len(), 1);
        assert_eq!(rig.state().drag(), &DragState::Idle, "the landing ends");
    }
}

#[test]
fn a_card_lands_in_an_empty_column_and_past_the_end_of_one() {
    let mut rig = Rig::new(&[2, 0, 3]);
    let (x, _) = rig.at("column-b");
    rig.carry("a0", (x, 300.0));
    assert_eq!(rig.target(), Some(Slot::new("b", 0)));
    rig.drop_at((x, 300.0));
    assert_eq!(rig.slot("a0"), Slot::new("b", 0));

    let (x, _) = rig.at("column-c");
    rig.carry("a1", (x, 550.0));
    rig.drop_at((x, 550.0));
    assert_eq!(rig.slot("a1"), Slot::new("c", 3));
}

#[test]
fn the_cards_below_make_room_and_the_card_lands_in_the_gap() {
    let mut rig = Rig::new(&[2, 3]);
    let (x, y) = rig.at("b1");
    rig.carry("a0", (x, y));
    rig.frames(60);
    let (gap_x, gap_y) = rig.at("gap-1");
    assert_eq!((gap_x, gap_y), (x, y));
    rig.drop_at((x, y));
    assert_eq!(rig.at("a0"), (x, y));
    assert_eq!(rig.at("b1"), (x, y + HEIGHT + 8.0));
}

#[test]
fn escape_puts_the_card_back() {
    let mut rig = Rig::new(&[2, 3]);
    let to = rig.at("b1");
    rig.carry("a0", to);
    rig.key(Key::Escape);
    assert!(
        matches!(rig.state().drag(), DragState::Settling { at, .. } if *at == Slot::new("a", 0))
    );
    rig.drop_at(to);
    assert_eq!(rig.slot("a0"), Slot::new("a", 0));
    assert_eq!(rig.state().drag(), &DragState::Idle);
    assert!(rig.0.state.moves.is_empty());
}

#[test]
fn a_click_moves_nothing() {
    let mut rig = Rig::new(&[2, 3]);
    let (x, y) = rig.at("a1");
    rig.0.pointer_down(x, y);
    rig.0.pointer_move(x + 2.0, y + 2.0);
    rig.frames(1);
    assert!(matches!(rig.state().drag(), DragState::Pressed(_)));
    rig.drop_at((x + 2.0, y + 2.0));
    assert_eq!(rig.state().drag(), &DragState::Idle);
    assert!(rig.0.state.moves.is_empty());
}

#[test]
fn a_card_moves_by_keyboard_and_says_where_it_is() {
    let mut rig = Rig::new(&[2, 0, 3]);
    rig.key(Key::Tab);
    rig.key(Key::Down);
    rig.space();
    assert_eq!(
        rig.target(),
        Some(Slot::new("a", 1)),
        "the arrow moved focus to the second card"
    );
    assert_eq!(
        rig.heard(),
        [
            "Picked up Card a1. A, position 2 of 2. Arrow keys move it, Space drops it, Escape puts it back."
        ]
    );
    rig.key(Key::Right);
    rig.key(Key::Right);
    rig.key(Key::Down);
    assert_eq!(
        rig.heard(),
        [
            "B, position 1 of 1.",
            "C, position 1 of 4.",
            "C, position 2 of 4."
        ]
    );
    rig.space();
    rig.frames(90);
    assert_eq!(rig.heard(), ["Dropped Card a1 in C, position 2 of 4."]);
    assert_eq!(rig.slot("a1"), Slot::new("c", 1));
    assert_eq!(rig.0.state.moves.len(), 1);
    assert_eq!(rig.state().drag(), &DragState::Idle);

    // Focus went with the card, so it can be picked up again; Escape puts it back.
    rig.space();
    rig.key(Key::Left);
    rig.key(Key::Escape);
    rig.frames(90);
    assert_eq!(
        rig.heard().last().unwrap(),
        "Card a1 is back in C, position 2 of 4."
    );
    assert_eq!(rig.slot("a1"), Slot::new("c", 1));
}

#[test]
fn a_huge_column_builds_only_what_shows() {
    let mut rig = Rig::new(&[1, 2000]);
    let built = |rig: &Rig| (0..2000).filter(|i| rig.built(&format!("b{i}"))).count();
    assert!(
        (8..60).contains(&built(&rig)),
        "{} cards built",
        built(&rig)
    );
    let (x, y) = rig.at("b2");
    for _ in 0..200 {
        rig.0.wheel(x, y, -100.0);
        rig.frames(1);
    }
    rig.frames(30);
    assert!(!rig.built("b0"), "the first card scrolled away");
    assert!(
        (8..60).contains(&built(&rig)),
        "{} cards built",
        built(&rig)
    );
}

#[test]
fn a_lifted_card_keeps_the_keyboard_far_from_home() {
    let mut rig = Rig::new(&[2000, 1]);
    rig.key(Key::Tab);
    rig.space();
    rig.key(Key::End);
    rig.frames(60);
    assert_eq!(rig.target(), Some(Slot::new("a", 1999)));
    for _ in 0..3 {
        rig.key(Key::Up);
    }
    rig.space();
    rig.frames(90);
    assert_eq!(rig.slot("a0"), Slot::new("a", 1996));
    assert_eq!(rig.state().drag(), &DragState::Idle);
}

#[test]
fn a_still_pointer_at_an_edge_scrolls_and_the_drag_survives() {
    let mut rig = Rig::new(&[2000, 1]);
    let (x, _) = rig.at("a0");
    rig.carry("a0", (x, 580.0));
    let before = rig.target().unwrap();
    rig.frames(120);
    let after = rig.target().expect("still dragging");
    assert!(after.index > before.index + 5, "{before:?} to {after:?}");
    assert!(!rig.built("a1"), "the card's own row is long gone");
    rig.drop_at((x, 580.0));
    assert!(rig.slot("a0").index > 5);
}

#[test]
fn a_moving_pointer_at_an_edge_scrolls_as_fast_as_a_still_one() {
    let scrolled = |jitter: f32| {
        let mut rig = Rig::new(&[2000, 1]);
        let (x, _) = rig.at("a0");
        rig.carry("a0", (x, 580.0));
        for i in 0..60 {
            if jitter > 0.0 {
                rig.0.pointer_move(x + jitter * (i % 2) as f32, 580.0);
            }
            rig.frames(1);
        }
        rig.state().frames.probe("a").unwrap().scroll.get().offset
    };
    let (still, moving) = (scrolled(0.0), scrolled(3.0));
    assert!(
        still > 400.0 && (still - moving).abs() < 40.0,
        "still {still}, moving {moving}"
    );
}

#[test]
fn the_board_scrolls_sideways_to_columns_out_of_view() {
    let mut rig = Rig::new(&[2, 1, 1, 1, 1]);
    let y = rig.at("a0").1;
    rig.carry("a0", (930.0, y));
    rig.frames(150);
    assert_eq!(rig.target().map(|slot| slot.column), Some("e".into()));
    rig.drop_at((930.0, y));
    assert_eq!(&*rig.slot("a0").column, "e");
}

#[test]
fn new_data_mid_drag_keeps_or_ends_the_drag() {
    let mut rig = Rig::new(&[2, 3]);
    let to = rig.at("b2");
    rig.carry("a0", to);
    // The target column lost cards: the drop still fits.
    rig.0.state.board.set_columns(columns(&[2, 1]));
    assert_eq!(rig.target(), Some(Slot::new("b", 1)));
    // The held card is gone.
    rig.0.state.board.set_columns(columns(&[0, 1]));
    assert_eq!(rig.state().drag(), &DragState::Idle);
    rig.drop_at(to);
    assert!(rig.0.state.moves.is_empty());
}

#[test]
fn a_lifted_card_goes_home_when_focus_leaves_the_board() {
    let mut rig = Rig::new(&[2, 3]);
    rig.key(Key::Tab);
    rig.space();
    rig.key(Key::Right);
    rig.0.update_if(|_, tx| {
        tx.blur();
        true
    });
    rig.frames(90);
    assert_eq!(rig.state().drag(), &DragState::Idle);
    assert_eq!(rig.slot("a0"), Slot::new("a", 0));
}

#[test]
fn a_dragged_card_leans_the_way_it_goes_and_straightens_when_it_stops() {
    let mut rig = Rig::new(&[2, 3]);
    let to = rig.at("b1");
    rig.carry("a0", to);
    assert!(
        rig.state().carry.tilt.get() > 0.05,
        "{}",
        rig.state().carry.tilt.get()
    );
    rig.frames(30);
    assert_eq!(rig.state().carry.tilt.get(), 0.0);
}

#[test]
fn a_moved_card_can_be_dragged_again() {
    let mut rig = Rig::new(&[2, 3]);
    let there = rig.at("b1");
    let home = rig.at("a0");
    rig.carry("a0", there);
    rig.drop_at(there);
    rig.carry("a0", home);
    rig.drop_at(home);
    assert_eq!(rig.slot("a0"), Slot::new("a", 0));
    assert_eq!(rig.0.state.moves.len(), 2);
}

#[test]
fn a_long_column_takes_a_card_anywhere_in_what_shows() {
    let mut rig = Rig::new(&[1, 2000]);
    let (x, top) = rig.at("b0");
    rig.carry("a0", (x, top - 20.0));
    assert_eq!(rig.target(), Some(Slot::new("b", 0)));
    // Just above the edge that scrolls: under every card whose middle is higher.
    let y = 520.0;
    rig.glide((x, top - 20.0), (x, y));
    let below = ((y - top) / (HEIGHT + 8.0)).ceil() as usize;
    assert_eq!(rig.target(), Some(Slot::new("b", below)));
}

#[test]
fn a_press_before_the_board_is_drawn_starts_nothing() {
    let app = TestApp {
        board: BoardState::new(columns(&[2])),
        moves: Vec::new(),
    };
    let mut rt = Runtime::new(app, view, (940.0, 600.0), Env::new(true, 1.0));
    rt.pointer_down(160.0, 81.0);
    rt.pointer_move(400.0, 81.0);
    rt.frame(FRAME);
    assert_eq!(rt.state.board.drag(), &DragState::Idle);
}

#[test]
fn another_board_with_the_same_cards_shows_its_own_heights() {
    let mut rig = Rig::new(&[3]);
    let before = rig.at("a1").1;
    let mut taller = columns(&[3]);
    taller[0].cards = taller[0]
        .cards
        .iter()
        .map(|card| BoardCard {
            height: HEIGHT + 40.0,
            ..card.clone()
        })
        .collect();
    rig.0.state.board = BoardState::new(taller);
    rig.0.update_if(|_, _| true);
    rig.frames(60);
    assert_eq!(
        rig.at("a1").1,
        before + 60.0,
        "40 above it, and half of its own 40"
    );
}

#[test]
fn a_landing_card_can_be_caught_again() {
    let mut rig = Rig::new(&[2, 3]);
    let there = rig.at("b1");
    rig.carry("a0", there);
    rig.0.pointer_up(there.0, there.1);
    rig.frames(3);
    assert!(matches!(rig.state().drag(), DragState::Settling { .. }));
    rig.0.pointer_down(there.0, there.1);
    let home = rig.at("a1");
    rig.glide(there, home);
    rig.drop_at(home);
    assert_eq!(&*rig.slot("a0").column, "a");
}

#[test]
fn a_clicked_card_is_the_one_the_keyboard_picks_up() {
    let mut rig = Rig::new(&[2, 3]);
    let at = rig.at("b1");
    rig.0.pointer_down(at.0, at.1);
    rig.drop_at(at);
    rig.space();
    assert_eq!(rig.target(), Some(Slot::new("b", 1)));
}

#[test]
fn a_press_near_an_edge_scrolls_nothing_until_the_card_lifts() {
    let mut rig = Rig::new(&[30]);
    let (x, _) = rig.at("a0");
    rig.0.pointer_down(x, 580.0);
    rig.0.pointer_move(x + 1.0, 580.0);
    rig.frames(30);
    assert_eq!(
        rig.state().frames.probe("a").unwrap().scroll.get().offset,
        0.0
    );
}

/// What the board screen can count on when it gives cards a click of their own.
#[test]
fn rune_lets_one_element_hear_a_click_and_a_drag() {
    #[derive(Default)]
    struct Heard {
        clicks: usize,
        drops: usize,
    }
    fn view(_: &Heard, _: &mut Cx<Heard>) -> El {
        let card = rune::el().key("card").w(200.0).h(60.0);
        let card = card.on_press(|heard: &mut Heard| heard.clicks += 1);
        col().child(card.on_drag(|heard: &mut Heard, d, _| {
            heard.drops += usize::from(d.phase == rune::Phase::Up);
        }))
    }
    let mut rt = Runtime::new(Heard::default(), view, (400.0, 400.0), Env::new(true, 1.0));
    rt.frame(FRAME);
    rt.pointer_down(50.0, 30.0);
    rt.pointer_up(50.0, 30.0);
    rt.frame(FRAME);
    assert_eq!((rt.state.clicks, rt.state.drops), (1, 1));
    // Out and back again, so it lets go over itself.
    rt.pointer_down(50.0, 30.0);
    rt.pointer_move(90.0, 30.0);
    rt.pointer_move(50.0, 30.0);
    rt.pointer_up(50.0, 30.0);
    rt.frame(FRAME);
    assert_eq!(
        (rt.state.clicks, rt.state.drops),
        (1, 2),
        "a drag is no click"
    );
}

#[test]
fn escape_works_after_an_edge_scroll_took_the_cards_row_away() {
    let mut rig = Rig::new(&[2000, 1]);
    let (x, _) = rig.at("a0");
    rig.carry("a0", (x, 580.0));
    rig.frames(120);
    assert!(!rig.built("a0"), "its row is gone");
    rig.key(Key::Escape);
    rig.drop_at((x, 580.0));
    assert_eq!(rig.slot("a0"), Slot::new("a", 0));
    assert_eq!(rig.state().drag(), &DragState::Idle);
    assert!(rig.0.state.moves.is_empty());
}
