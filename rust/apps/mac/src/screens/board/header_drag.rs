//! Reordering columns by dragging a header. The kit's board drags cards; what is pressed between them comes here, to the
//! element around it.
//!
//! The kit draws the column in hand and the gap it lands in, see [`MovingColumn`]. This says where they are.

use clawban_domain::ids::ColumnId;
use clawban_kit::board::{MovingColumn, Rect};
use rune::{Drag, El, Phase, Tx};

use super::state::access;
use crate::shell::state::AppState;

/// How far the pointer travels before a press lifts a column.
const THRESHOLD: f32 = 4.0;
/// A header is this high, whatever is in it. A collapsed column is all header.
const HEADER: f32 = 44.0;
const GAP: f32 = 10.0;
/// How far outside the board a column can be held before it goes home.
const REACH: f32 = 24.0;
/// How long a column takes to spring into its gap.
const LANDING: f64 = 0.3;

#[derive(Clone, Debug, Default, PartialEq)]
pub enum HeaderDrag {
    #[default]
    Idle,
    /// Down on a header, or on the board beside the columns (`None`).
    Pressed {
        column: Option<String>,
        at: [f32; 2],
    },
    Dragging {
        column: String,
        /// The pointer, and where in the column it went down.
        at: [f32; 2],
        grab: [f32; 2],
        /// The index among the shown columns it would land at.
        target: usize,
    },
    /// Let go of, and already where it goes in the data. It hangs at `left` in the board's space for one more frame,
    /// so that it springs from there.
    Released { column: String, left: f32 },
    Landing {
        column: String,
        /// On Rune's clock.
        until: f64,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum HeaderEvent {
    Move {
        at: [f32; 2],
        /// Off the board it would go home.
        on_board: bool,
    },
    Up {
        cancelled: bool,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub enum HeaderEffect {
    /// The gap opens elsewhere.
    Retarget,
    /// The column was let go of. It goes to an index among those on show, or home.
    Release {
        column: String,
        grab: [f32; 2],
        at: [f32; 2],
        to: Option<usize>,
    },
    /// A click on the board beside the columns.
    ClickedEmpty,
}

/// One step of a drag. `columns` are the shown columns and where they are now, left to right.
pub fn step(
    state: &mut HeaderDrag,
    event: HeaderEvent,
    columns: &[(String, Rect)],
) -> Option<HeaderEffect> {
    let place = |id: &str| columns.iter().position(|(each, _)| each == id);
    let aim = |index: usize, at, grab, on_board: bool| {
        if on_board {
            target(index, at, grab, columns)
        } else {
            index
        }
    };
    match (std::mem::take(state), event) {
        (HeaderDrag::Pressed { column, at: from }, HeaderEvent::Move { at, on_board }) => {
            let far = (at[0] - from[0]).hypot(at[1] - from[1]) >= THRESHOLD;
            let found = column.as_deref().and_then(place);
            let (Some(column), Some(index), true) = (column.clone(), found, far) else {
                *state = HeaderDrag::Pressed { column, at: from };
                return None;
            };
            let [x, y, ..] = columns[index].1;
            let grab = [from[0] - x, from[1] - y];
            *state = HeaderDrag::Dragging {
                target: aim(index, at, grab, on_board),
                column,
                at,
                grab,
            };
            Some(HeaderEffect::Retarget)
        }
        (
            HeaderDrag::Dragging {
                column,
                grab,
                target: was,
                ..
            },
            HeaderEvent::Move { at, on_board },
        ) => {
            let target = aim(place(&column)?, at, grab, on_board);
            *state = HeaderDrag::Dragging {
                column,
                at,
                grab,
                target,
            };
            (target != was).then_some(HeaderEffect::Retarget)
        }
        (HeaderDrag::Pressed { column: None, .. }, HeaderEvent::Up { cancelled: false }) => {
            Some(HeaderEffect::ClickedEmpty)
        }
        (
            HeaderDrag::Dragging {
                column,
                target,
                at,
                grab,
            },
            HeaderEvent::Up { cancelled },
        ) => {
            let from = place(&column)?;
            Some(HeaderEffect::Release {
                column,
                grab,
                at,
                to: (from != target && !cancelled).then_some(target),
            })
        }
        (landing @ (HeaderDrag::Released { .. } | HeaderDrag::Landing { .. }), _) => {
            *state = landing;
            None
        }
        _ => None,
    }
}

/// Where a column held at `at` lands: past every other column whose middle its own middle has passed.
fn target(from: usize, at: [f32; 2], grab: [f32; 2], columns: &[(String, Rect)]) -> usize {
    let width = columns[from].1[2];
    let center = at[0] - grab[0] + width / 2.0;
    let others = columns.iter().enumerate().filter(|(i, _)| *i != from);
    let passed = others.filter(|(i, (_, [x, _, w, _]))| {
        // As if the held column had left its place.
        let x = if *i > from { x - width - GAP } else { *x };
        center > x + w / 2.0
    });
    passed.count()
}

fn shown(app: &mut AppState) -> Vec<(String, Rect)> {
    let Some(board) = access(app) else {
        return Vec::new();
    };
    let columns = board.columns().iter();
    columns
        .filter_map(|c| Some((c.id.to_string(), board.frames().column(&c.id)?)))
        .collect()
}

/// The header at a point: its column's id. The inner `None` is the board beside and under the columns.
pub fn column_at(app: &mut AppState, [x, y]: [f32; 2]) -> Option<Option<String>> {
    let columns = shown(app);
    let hit = columns.iter().find(|(_, [left, top, width, height])| {
        (*left..left + width).contains(&x) && (*top..top + height).contains(&y)
    });
    let Some((id, [_, top, ..])) = hit else {
        return Some(None);
    };
    let is_strip = access(app).is_some_and(|board| board.is_collapsed(id));
    (is_strip || y < top + HEADER).then(|| Some(id.clone()))
}

/// Hears drags that start on the board and on none of its cards.
pub fn draggable(board: El) -> El {
    board.on_drag(|app: &mut AppState, drag: &mut Drag, tx| {
        let at = drag.window_point();
        let event = match drag.phase {
            Phase::Down => {
                let pressed = column_at(app, at);
                if let Some(screen) = app.board_screen_mut() {
                    screen.header = pressed.map_or(HeaderDrag::Idle, |column| {
                        HeaderDrag::Pressed { column, at }
                    });
                }
                return;
            }
            Phase::Move => {
                let board = access(app).and_then(|board| board.frames().board());
                let on_board = board.is_some_and(|[x, y, width, height]| {
                    (x - REACH..x + width + REACH).contains(&at[0])
                        && (y - REACH..y + height + REACH).contains(&at[1])
                });
                HeaderEvent::Move { at, on_board }
            }
            Phase::Up => HeaderEvent::Up {
                cancelled: drag.cancelled(),
            },
        };
        let columns = shown(app);
        let effect = app
            .board_screen_mut()
            .and_then(|screen| step(&mut screen.header, event, &columns));
        run(app, effect, tx);
    })
}

fn run(app: &mut AppState, effect: Option<HeaderEffect>, tx: &mut Tx) {
    match effect {
        // A drag's own moves are instant, but the other columns step aside on their springs.
        Some(HeaderEffect::Retarget) => tx.animated(),
        Some(HeaderEffect::Release {
            column,
            grab,
            at,
            to,
        }) => {
            let board = access(app).and_then(|board| board.frames().board());
            let left = at[0] - grab[0] - board.map_or(0.0, |[x, ..]| x);
            if let (Some(index), Ok(id)) = (to, column.parse::<ColumnId>()) {
                app.shift_column(id, index, tx);
                app.sync_board(Some(tx));
                // The columns already stand where the move puts them.
                tx.instant();
            } else {
                tx.animated();
            }
            if let Some(screen) = app.board_screen_mut() {
                screen.header = HeaderDrag::Released { column, left };
            }
            let now = tx.clock();
            tx.wake_at(now);
        }
        Some(HeaderEffect::ClickedEmpty) => app.card = None,
        None => {}
    }
}

/// Lets go of a released column, and later forgets it. `true` when there is something new to draw.
pub fn poll(state: &mut HeaderDrag, now: f64, tx: &mut Tx) -> bool {
    match std::mem::take(state) {
        HeaderDrag::Released { column, .. } => {
            let until = now + LANDING;
            *state = HeaderDrag::Landing { column, until };
            tx.wake_at(until);
            tx.animated();
            true
        }
        HeaderDrag::Landing { until, .. } if now >= until => true,
        other => {
            *state = other;
            false
        }
    }
}

/// The column in hand, for the kit's board to draw.
pub fn moving(app: &AppState) -> Option<MovingColumn> {
    let screen = app.board_screen()?;
    let canvas = screen.canvas();
    let shown = canvas.state.columns();
    let edge = canvas.state.frames().board().map_or(0.0, |[x, ..]| x);
    let (column, gap, left, landing) = match &screen.header {
        HeaderDrag::Idle | HeaderDrag::Pressed { .. } => return None,
        HeaderDrag::Dragging {
            column,
            at,
            grab,
            target,
        } => (column, Some(*target), at[0] - grab[0] - edge, false),
        HeaderDrag::Released { column, left } => (column, None, *left, false),
        HeaderDrag::Landing { column, .. } => (column, None, 0.0, true),
    };
    let at = shown.iter().position(|c| *c.id == **column)?;
    Some(MovingColumn {
        column: shown[at].id.clone(),
        gap: gap.unwrap_or(at),
        left,
        landing,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn columns() -> Vec<(String, Rect)> {
        let at = |n: u8| f32::from(n) * 302.0;
        let columns = (0..).zip(["a", "b", "c"]);
        columns
            .map(|(n, id)| (id.to_owned(), [at(n), 0.0, 292.0, 600.0]))
            .collect()
    }

    const fn over(at: [f32; 2]) -> HeaderEvent {
        HeaderEvent::Move { at, on_board: true }
    }

    /// Where the first column lands, and `None` when it was never lifted.
    fn drag(points: &[[f32; 2]], cancelled: bool) -> Option<Option<usize>> {
        let mut state = HeaderDrag::Pressed {
            column: Some("a".to_owned()),
            at: [50.0, 20.0],
        };
        for at in points {
            step(&mut state, over(*at), &columns());
        }
        landed(&mut state, cancelled)
    }

    fn landed(state: &mut HeaderDrag, cancelled: bool) -> Option<Option<usize>> {
        match step(state, HeaderEvent::Up { cancelled }, &columns()) {
            Some(HeaderEffect::Release { to, .. }) => Some(to),
            _ => None,
        }
    }

    #[test]
    fn a_column_lands_past_those_whose_middle_it_passed() {
        assert_eq!(drag(&[[200.0, 20.0]], false), Some(Some(1)));
        let further = [[200.0, 20.0], [380.0, 30.0]];
        assert_eq!(drag(&further, false), Some(Some(2)));
    }

    #[test]
    fn a_column_that_ends_where_it_was_moves_nothing() {
        assert_eq!(drag(&[[380.0, 20.0], [50.0, 20.0]], false), Some(None));
        assert_eq!(drag(&[[52.0, 20.0]], false), None, "too short to lift it");
        assert_eq!(drag(&[[700.0, 20.0]], true), Some(None), "Escape");
    }

    #[test]
    fn a_column_let_go_of_outside_the_board_goes_home() {
        let (column, at) = (Some("a".to_owned()), [50.0, 20.0]);
        let mut state = HeaderDrag::Pressed { column, at };
        for event in [
            over([380.0, 20.0]),
            HeaderEvent::Move {
                at: [380.0, -90.0],
                on_board: false,
            },
        ] {
            step(&mut state, event, &columns());
        }
        assert_eq!(landed(&mut state, false), Some(None));
    }

    #[test]
    fn a_click_beside_the_columns_is_a_click_on_the_board() {
        let (column, at) = (None, [950.0, 300.0]);
        let mut state = HeaderDrag::Pressed { column, at };
        let up = HeaderEvent::Up { cancelled: false };
        assert_eq!(
            step(&mut state, up, &columns()),
            Some(HeaderEffect::ClickedEmpty)
        );
        assert_eq!(state, HeaderDrag::Idle);
    }
}
