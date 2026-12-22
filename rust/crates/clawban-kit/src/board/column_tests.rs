//! The whole board driven through a windowless app: names typed in place, new cards, collapsed columns, and cards the
//! claw carries when the data moves them.

use rune::{Color, Cx, El, Env, Key, KeyEvent, Mods, Runtime, col};

use super::*;
use crate::theme::{Palette, Theme};
use crate::tokens::{Tokens, Zoom};

struct TestApp {
    board: BoardState,
    theme: std::rc::Rc<Theme>,
    events: Vec<BoardEvent>,
    /// Data to show on the next press of the spare button.
    next: Option<(Vec<BoardColumn>, Vec<Id>)>,
}

fn view(app: &TestApp, cx: &mut Cx<TestApp>) -> El {
    let reduced = cx.is_reduced_motion();
    let update = rune::el().key("update").size(20.0, 20.0).on_press(
        move |app: &mut TestApp, tx: &mut rune::Tx| {
            if let Some((columns, travellers)) = app.next.take() {
                app.board.update_columns(columns, &travellers, reduced, tx);
            }
        },
    );
    let board = Board::new(|app: &mut TestApp| Some(&mut app.board))
        .theme(app.theme.clone())
        .looks(|id| ColumnLook {
            done: id == "c",
            renames: true,
            imports: true,
            tint: None,
        })
        .on_event(|app: &mut TestApp, event, _| app.events.push(event.clone()))
        .build(&app.board, cx);
    col().w_full().h_full().child(update).child(board)
}

fn columns(cards: [&[&str]; 3]) -> Vec<BoardColumn> {
    ["a", "b", "c"]
        .iter()
        .zip(cards)
        .map(|(id, cards)| BoardColumn {
            id: (*id).into(),
            title: id.to_uppercase().into(),
            color: Color::WHITE,
            cards: cards
                .iter()
                .map(|id| BoardCard {
                    id: (*id).into(),
                    title: format!("Card {id}").into(),
                    height: 60.0,
                })
                .collect(),
        })
        .collect()
}

struct Rig(Runtime<TestApp>);

impl Rig {
    fn new(cards: [&[&str]; 3], zoom: f32) -> Self {
        let app = TestApp {
            board: BoardState::new(columns(cards)),
            theme: Theme::new(Palette::CLASSIC, Tokens::MAC.zoomed(Zoom::new(zoom))).into(),
            events: Vec::new(),
            next: None,
        };
        let rt = Runtime::new(app, view, (1400.0, 600.0), Env::new(true, 1.0));
        let mut rig = Self(rt);
        rig.frames(3);
        rig
    }

    fn frames(&mut self, count: usize) {
        for _ in 0..count {
            self.0.frame(1.0 / 60.0);
        }
    }

    fn press(&mut self, key: &str) {
        let (x, y) = self
            .0
            .find(key)
            .unwrap_or_else(|| panic!("{key} isn't built"));
        self.0.pointer_move(x, y);
        self.0.pointer_down(x, y);
        self.0.pointer_up(x, y);
        self.frames(3);
    }

    fn key(&mut self, key: Key) {
        self.0.key(KeyEvent {
            key,
            mods: Mods::default(),
        });
        self.frames(3);
    }

    fn type_text(&mut self, text: &str) {
        self.key(Key::Text(text.into()));
    }

    fn events(&mut self) -> Vec<BoardEvent> {
        std::mem::take(&mut self.0.state.events)
    }

    /// New data arrives, and the claws run until every card is down.
    fn update(&mut self, cards: [&[&str]; 3], travellers: &[&str]) {
        let travellers = travellers.iter().map(|id| Id::from(*id)).collect();
        self.0.state.next = Some((columns(cards), travellers));
        self.press("update");
    }

    /// Lets the claws finish, as an app's `poll` does. The number of legs they flew.
    fn fly(&mut self) -> usize {
        let mut legs = 0;
        while let Some(due) = self.0.state.board.next_due() {
            assert!(legs < 60, "a flight never ends");
            legs += 1;
            self.0.state.board.poll(due);
            self.0.invalidate();
            self.frames(2);
        }
        legs
    }

    fn arrivals(&self, column: &str) -> u32 {
        self.0.state.board.flights.arrivals(column)
    }
}

const FULL: [&[&str]; 3] = [&["1", "2"], &["3"], &["4"]];

#[test]
fn a_click_opens_a_card_and_return_opens_the_focused_one() {
    let mut rig = Rig::new(FULL, 1.0);
    let open = |card: &str| BoardEvent::Card {
        card: card.into(),
        press: CardPress::Open,
    };
    rig.press("3");
    assert_eq!(rig.events(), [open("3")]);
    rig.key(Key::Enter);
    assert_eq!(rig.events(), [open("3")]);
}

#[test]
fn a_title_is_edited_where_it_stands() {
    let mut rig = Rig::new(FULL, 1.0);
    rig.press("1-edit");
    rig.type_text("A better title");
    rig.key(Key::Enter);
    let named = BoardEvent::CardNamed {
        card: "1".into(),
        title: "A better title".into(),
    };
    assert_eq!(rig.events(), [named]);
    assert!(rig.0.find("inline-name").is_none(), "the field closes");
}

#[test]
fn escape_leaves_a_columns_name_as_it_was() {
    let mut rig = Rig::new(FULL, 1.0);
    rig.press("b-rename");
    rig.type_text("Nope");
    rig.key(Key::Escape);
    assert_eq!(rig.events(), []);
    rig.press("b-rename");
    rig.type_text("Doing");
    rig.key(Key::Enter);
    let named = BoardEvent::ColumnNamed {
        column: "b".into(),
        name: "Doing".into(),
    };
    assert_eq!(rig.events(), [named]);
}

#[test]
fn new_cards_are_typed_one_after_another() {
    let mut rig = Rig::new(FULL, 1.0);
    rig.press("c-new-card");
    for title in ["First", "Second"] {
        rig.type_text(title);
        rig.key(Key::Enter);
    }
    let added = |title: &str| BoardEvent::CardAdded {
        column: "c".into(),
        title: title.into(),
    };
    assert_eq!(rig.events(), [added("First"), added("Second")]);
    rig.key(Key::Enter);
    assert_eq!(rig.events(), [], "a blank title adds nothing");
    rig.key(Key::Escape);
    assert!(rig.0.find("new-card").is_none());
}

#[test]
fn a_column_collapses_to_a_strip_and_opens_again() {
    let mut rig = Rig::new(FULL, 1.0);
    rig.press("a-collapse");
    assert!(rig.0.state.board.is_collapsed("a"));
    assert!(rig.0.find("1").is_none(), "its cards are out of the way");
    let width = |rig: &Rig| rig.0.state.board.frames().column("a").map(|rect| rect[2]);
    rig.frames(60);
    assert_eq!(width(&rig), Some(42.0));
    rig.press("a-collapse");
    rig.frames(60);
    assert_eq!(width(&rig), Some(292.0));
    let press = |on| BoardEvent::Column {
        column: "a".into(),
        press: ColumnPress::Collapse(on),
    };
    assert_eq!(rig.events(), [press(true), press(false)]);
}

#[test]
fn columns_and_their_cards_grow_with_the_zoom() {
    let rig = Rig::new(FULL, 1.5);
    let frames = rig.0.state.board.frames();
    assert_eq!(frames.column("a").map(|rect| rect[2]), Some(438.0));
    let card = frames.in_column("a", 0.0, 60.0).unwrap();
    assert_eq!(card[2], card_width(Tokens::MAC.zoomed(Zoom::new(1.5))));
}

#[test]
fn the_claw_carries_a_card_the_data_moved() {
    let mut rig = Rig::new(FULL, 1.0);
    rig.update([&["2"], &["3"], &["1", "4"]], &[]);
    let board = &rig.0.state.board;
    assert!(board.flights.is_carrying("1"));
    assert_eq!(
        board.flights.gaps("a", &board.columns()[0].cards).count(),
        1
    );
    assert!(
        rig.0.find("flight-1").is_some(),
        "it is drawn over the board"
    );
    assert!(rig.fly() >= 8);
    assert_eq!((rig.arrivals("c"), rig.arrivals("a")), (1, 0));
    assert!(rig.0.find("flight-1").is_none());
    // Its row is a card again.
    assert!(rig.0.find("1").is_some());
}

#[test]
fn a_new_card_just_appears_and_a_traveller_is_carried() {
    let mut rig = Rig::new(FULL, 1.0);
    rig.update([&["1", "2", "new"], &["3"], &["4"]], &[]);
    assert_eq!(rig.0.state.board.next_due(), None);
    rig.update([&["1", "2", "new"], &["3", "guest"], &[]], &["guest", "4"]);
    let flights = &rig.0.state.board.flights;
    assert!(flights.is_carrying("guest") && flights.is_carrying("4"));
    rig.fly();
    assert_eq!((rig.arrivals("b"), rig.arrivals("c")), (1, 0));
}

#[test]
fn a_drop_in_another_column_is_an_arrival() {
    let mut rig = Rig::new(FULL, 1.0);
    // Space, right, right, Space: from the first column to the third.
    rig.key(Key::Tab);
    for _ in 0..12 {
        if rig.0.state.board.ringed().is_some() {
            break;
        }
        rig.key(Key::Tab);
    }
    rig.type_text(" ");
    rig.key(Key::Right);
    rig.key(Key::Right);
    rig.type_text(" ");
    assert_eq!((rig.arrivals("b"), rig.arrivals("c")), (0, 1));
}

#[test]
fn only_the_column_that_changed_is_scanned_again() {
    let mut rig = Rig::new(FULL, 1.0);
    let versions = |rig: &Rig| {
        ["a", "b", "c"].map(|id| {
            rig.0
                .state
                .board
                .stack(id)
                .map(super::stack::Stack::version)
        })
    };
    let top = |rig: &Rig, card: &str| rig.0.find(card).unwrap().1;
    let (before, second) = (versions(&rig), top(&rig, "2"));

    // The first card of the first column grows: the one under it moves down, and only that column has a new version.
    let mut data = columns(FULL);
    let mut cards = data[0].cards.to_vec();
    cards[0].height += 30.0;
    data[0].cards = cards.into();
    rig.0.state.next = Some((data.clone(), Vec::new()));
    rig.press("update");
    rig.frames(60);
    let grown = versions(&rig);
    assert_eq!(grown[1..], before[1..]);
    assert_ne!(grown[0], before[0]);
    assert!((top(&rig, "2") - second - 30.0).abs() < 0.5);

    // The same data again is no change at all, though every column is a new list.
    rig.0.state.next = Some((columns(FULL), Vec::new()));
    rig.press("update");
    let back = versions(&rig);
    rig.0.state.next = Some((columns(FULL), Vec::new()));
    rig.press("update");
    assert_eq!(versions(&rig), back);

    // A card that goes to another column changes those two.
    rig.update([&["2"], &["3"], &["1", "4"]], &[]);
    let moved = versions(&rig);
    assert_ne!(moved[0], back[0]);
    assert_eq!(moved[1], back[1]);
    assert_ne!(moved[2], back[2]);
}

#[test]
fn a_height_that_changes_out_of_sight_moves_the_cards_below_it() {
    let mut rig = Rig::new(FULL, 1.0);
    let mut data = columns(FULL);
    let cards = (0..2000).map(|i| BoardCard {
        id: format!("long-{i}").into(),
        title: "Card".into(),
        height: 60.0,
    });
    data[1].cards = cards.collect();
    rig.0.state.next = Some((data.clone(), Vec::new()));
    rig.press("update");
    let [x, y, ..] = rig.0.state.board.frames().column("b").unwrap();
    rig.0.wheel(x + 100.0, y + 200.0, -30_000.0);
    rig.frames(120);
    let mut cards = data[1].cards.to_vec();
    cards[3].height = 100.0;
    data[1].cards = cards.into();
    rig.0.state.next = Some((data, Vec::new()));
    rig.press("update");
    rig.frames(120);
    let board = &rig.0.state.board;
    let stack = board.stack("b").unwrap();
    let mut seen = 0;
    for index in 300..600 {
        let Some((_, middle)) = rig.0.find(&format!("long-{index}")) else {
            continue;
        };
        let [_, top, _, height] = board.frames().card("b", stack, index).unwrap();
        assert!((middle - top - height / 2.0).abs() < 1.0, "card {index}");
        seen += 1;
    }
    assert!(seen > 3, "the column didn't scroll");
}

#[test]
fn a_first_card_moves_nothing_but_the_foot() {
    let mut rig = Rig::new([&[], &["4"], &["5"]], 1.0);
    rig.0.enable_key_warnings();
    rig.frames(1);
    for cards in [["1"].as_slice(), &["1", "2"], &[]] {
        rig.0
            .update(|app, _| app.board.set_columns(columns([cards, &["4"], &["5"]])));
        rig.frames(2);
    }
    assert_eq!(rig.0.key_warnings(), Some(&[][..]));
}

#[test]
fn a_column_says_how_many_cards_it_has() {
    let rig = Rig::new([&["1"], &["2", "3"], &[]], 1.0);
    let said: Vec<_> = rig
        .0
        .elements()
        .into_iter()
        .filter_map(|e| e.label)
        .collect();
    for label in ["A, 1 card", "B, 2 cards", "C, 0 cards"] {
        assert!(said.iter().any(|each| *each == *label), "{label}");
    }
}
