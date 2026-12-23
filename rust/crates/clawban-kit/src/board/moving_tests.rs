//! A column in hand: the gap, the columns beside it, and the board's edges. The app's part is a press on the board.

use std::rc::Rc;

use rune::{Color, Cx, Drag, El, Env, Runtime, col};

use super::metrics::{COLUMN_GAP, COLUMN_WIDTH};
use super::*;

const SIDE: f32 = 14.0;
const ROOM: f32 = COLUMN_WIDTH + COLUMN_GAP;

struct TestApp {
    board: BoardState,
    moving: Option<MovingColumn>,
}

fn view(app: &TestApp, cx: &mut Cx<TestApp>) -> El {
    let board = Board::new(|app: &mut TestApp| Some(&mut app.board))
        .on_event(|_: &mut TestApp, _, _| {})
        .moving_column(app.moving.clone())
        .build(&app.board, cx);
    // As an app does it: a drag that starts beside the cards is its own.
    let heard = board.on_drag(|_: &mut TestApp, _: &mut Drag, _| {});
    col().w_full().h_full().child(heard)
}

fn hold(column: &str, gap: usize, left: f32) -> MovingColumn {
    MovingColumn {
        column: column.into(),
        gap,
        left,
        landing: false,
    }
}

/// Four columns, of which the window shows three.
struct Rig(Runtime<TestApp>);

impl Rig {
    fn new() -> Self {
        let columns = ["a", "b", "c", "d"].map(|id| BoardColumn {
            id: id.into(),
            title: id.into(),
            color: Color::WHITE,
            cards: Rc::new([]),
        });
        let app = TestApp {
            board: BoardState::new(columns.into()),
            moving: None,
        };
        let mut rig = Self(Runtime::new(app, view, (940.0, 600.0), Env::new(true, 1.0)));
        rig.frames(3);
        rig
    }

    fn frames(&mut self, count: usize) {
        for _ in 0..count {
            self.0.frame(1.0 / 60.0);
        }
    }

    fn hold(&mut self, moving: Option<MovingColumn>) {
        self.0.update(|app, tx| {
            app.moving = moving;
            tx.animated();
        });
        self.frames(90);
    }

    /// Where a column is drawn, from its left edge.
    fn drawn(&self, column: &str) -> f32 {
        self.rect(&format!("column-{column}"))[0]
    }

    fn rect(&self, key: &str) -> [f32; 4] {
        let elements = self.0.elements();
        let found = elements.iter().find(|e| e.key.as_deref() == Some(key));
        found.unwrap_or_else(|| panic!("{key} isn't built")).rect
    }

    fn rests(&self, column: &str) -> f32 {
        self.0.state.board.frames().column(column).unwrap()[0]
    }
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 1.0
}

#[test]
fn the_columns_it_passes_step_aside_and_the_gap_opens_where_it_lands() {
    let mut rig = Rig::new();
    rig.hold(Some(hold("a", 2, 500.0)));
    assert!(near(rig.drawn("b"), SIDE), "{}", rig.drawn("b"));
    assert!(near(rig.drawn("c"), SIDE + ROOM));
    assert!(near(rig.drawn("d"), SIDE + 3.0 * ROOM), "it isn't passed");
    let [x, y, width, height] = rig.rect("column-gap");
    let gap = [x, y + 12.0, width, height - 24.0];
    assert_eq!(gap, [SIDE + 2.0 * ROOM, 12.0, COLUMN_WIDTH, 576.0]);

    rig.hold(Some(hold("a", 0, 60.0)));
    assert!(near(rig.drawn("b"), SIDE + ROOM), "back in its place");
    rig.hold(Some(hold("c", 0, 60.0)));
    assert!(near(rig.drawn("a"), SIDE + ROOM), "and aside the other way");
}

#[test]
fn it_follows_the_hand_at_once_and_springs_into_the_gap() {
    let mut rig = Rig::new();
    let middle = |rig: &Rig| {
        let [x, _, width, _] = rig.rect("column-a");
        x + width / 2.0
    };
    let left = 333.0;
    rig.0.update(|app, _| app.moving = Some(hold("a", 1, left)));
    rig.frames(1);
    assert!(near(middle(&rig), left + COLUMN_WIDTH / 2.0));

    let landing = MovingColumn {
        landing: true,
        ..hold("a", 1, left)
    };
    rig.0.update(|app, tx| {
        app.moving = Some(landing);
        tx.animated();
    });
    rig.frames(2);
    let home = SIDE + ROOM + COLUMN_WIDTH / 2.0;
    assert!(!near(middle(&rig), home), "it is on its way");
    rig.frames(60);
    assert!(near(middle(&rig), home), "{}", middle(&rig));
}

#[test]
fn its_frames_stay_where_the_columns_rest() {
    let mut rig = Rig::new();
    let rest = ["a", "b", "c", "d"].map(|id| rig.rests(id));
    rig.hold(Some(hold("a", 2, 500.0)));
    assert_eq!(["a", "b", "c", "d"].map(|id| rig.rests(id)), rest);
    rig.hold(None);
    assert_eq!(["a", "b", "c", "d"].map(|id| rig.rests(id)), rest);
    assert!(rig.0.find("column-gap").is_none());
}

#[test]
fn a_column_held_near_a_side_scrolls_the_board() {
    let mut rig = Rig::new();
    let press = |rig: &mut Rig| {
        rig.0.pointer_move(500.0, 6.0);
        rig.0.pointer_down(500.0, 6.0);
        rig.0.pointer_move(935.0, 6.0);
        rig.frames(60);
    };
    press(&mut rig);
    assert!(near(rig.rests("a"), SIDE), "a press alone scrolls nothing");
    rig.0.pointer_up(935.0, 6.0);

    rig.hold(Some(hold("a", 2, 600.0)));
    press(&mut rig);
    let scrolled = SIDE - rig.rests("a");
    assert!(scrolled > 200.0, "{scrolled}");
    assert!(near(rig.drawn("b"), SIDE - scrolled), "the others go along");
}

#[test]
fn a_column_that_is_gone_moves_nothing() {
    let mut rig = Rig::new();
    rig.hold(Some(hold("z", 1, 300.0)));
    assert!(near(rig.drawn("b"), SIDE + ROOM));
    assert!(near(rig.rests("b"), SIDE + ROOM));
}
