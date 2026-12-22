//! Reordering columns by dragging a header. The kit's board drags cards; what is pressed between them comes here, to the
//! element around it.
//!
//! The kit has no gap to open between columns, so the header follows the pointer and a line shows where it goes.

use clawban_domain::ids::ColumnId;
use clawban_kit::board::Rect;
use clawban_kit::theme::Theme;
use clawban_kit::tokens::{TypeRole, radius};
use clawban_kit::ui::status_dot;
use rune::{Drag, El, Phase, Tx, el, row};

use super::state::access;
use crate::shell::state::AppState;

/// How far the pointer travels before a press lifts a column.
const THRESHOLD: f32 = 4.0;
/// A header is this high, whatever is in it. A collapsed column is all header.
const HEADER: f32 = 44.0;
const GAP: f32 = 10.0;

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
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum HeaderEvent {
    /// `None` once the pointer has left the board: the column goes home.
    Move(Option<[f32; 2]>),
    Up {
        cancelled: bool,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HeaderEffect {
    /// Puts a column at an index among those on show.
    Commit(String, usize),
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
    match (std::mem::take(state), event) {
        (HeaderDrag::Pressed { column, at: from }, HeaderEvent::Move(Some(at))) => {
            let far = (at[0] - from[0]).hypot(at[1] - from[1]) >= THRESHOLD;
            let found = column.as_deref().and_then(place);
            *state = match (column, found) {
                (Some(column), Some(index)) if far => {
                    let [x, y, ..] = columns[index].1;
                    let grab = [from[0] - x, from[1] - y];
                    HeaderDrag::Dragging {
                        target: target(index, at, grab, columns),
                        column,
                        at,
                        grab,
                    }
                }
                (column, _) => HeaderDrag::Pressed { column, at: from },
            };
        }
        (HeaderDrag::Pressed { column, at }, HeaderEvent::Move(None)) => {
            *state = HeaderDrag::Pressed { column, at };
        }
        (
            HeaderDrag::Dragging {
                column, grab, at, ..
            },
            HeaderEvent::Move(to),
        ) => {
            if let Some(index) = place(&column) {
                let target = to.map_or(index, |at| target(index, at, grab, columns));
                let at = to.unwrap_or(at);
                *state = HeaderDrag::Dragging {
                    column,
                    at,
                    grab,
                    target,
                };
            }
        }
        (HeaderDrag::Pressed { column: None, .. }, HeaderEvent::Up { cancelled: false }) => {
            return Some(HeaderEffect::ClickedEmpty);
        }
        (HeaderDrag::Dragging { column, target, .. }, HeaderEvent::Up { cancelled: false }) => {
            let from = place(&column)?;
            return (from != target).then_some(HeaderEffect::Commit(column, target));
        }
        _ => {}
    }
    None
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
                let is_on = board.is_some_and(|[x, y, width, height]| {
                    (x..x + width).contains(&at[0]) && (y..y + height).contains(&at[1])
                });
                HeaderEvent::Move(is_on.then_some(at))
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
        Some(HeaderEffect::Commit(column, index)) => {
            if let Ok(column) = column.parse::<ColumnId>() {
                app.shift_column(column, index, tx);
                app.sync_board(Some(tx));
            }
        }
        Some(HeaderEffect::ClickedEmpty) => app.card = None,
        None => {}
    }
}

/// The held header and the line where it would land.
pub fn floating(app: &AppState, theme: &Theme) -> Vec<El> {
    let Some(screen) = app.board_screen() else {
        return Vec::new();
    };
    let HeaderDrag::Dragging {
        column,
        at,
        grab,
        target,
    } = &screen.header
    else {
        return Vec::new();
    };
    let canvas = screen.canvas();
    let (state, p) = (&canvas.state, &theme.p);
    let (Some([left, top, _, height]), Some(from)) = (
        state.frames().board(),
        state.columns().iter().position(|c| *c.id == **column),
    ) else {
        return Vec::new();
    };
    let held = &state.columns()[from];
    let others: Vec<_> = state
        .columns()
        .iter()
        .filter(|c| *c.id != **column)
        .collect();
    // Before the column that will follow it, or after the last.
    let edge = match others.get(*target) {
        Some(next) => state.frames().column(&next.id).map(|[x, ..]| x - GAP / 2.0),
        None => others.last().and_then(|last| {
            let [x, _, width, _] = state.frames().column(&last.id)?;
            Some(x + width + GAP / 2.0)
        }),
    };
    let line = edge.map(|x| {
        el().absolute(x - left - 1.0, 12.0)
            .size(2.0, height - 24.0)
            .radius(1.0)
            .fill(p.accent.color())
            .a11y_hidden()
    });
    let width = state.frames().column(&held.id).map_or(292.0, |r| r[2]);
    let header = row()
        .key("held-column")
        .absolute(at[0] - grab[0] - left, at[1] - grab[1] - top)
        .size(width, HEADER)
        .center_y()
        .gap(7.0)
        .px(12.0)
        .radius(radius::LG)
        .fill(p.column.color())
        .border(1.0, p.focus_ring.color())
        .child(status_dot(p.accent, 7.0).fill(held.color))
        .child(theme.strong(&*held.title, TypeRole::Body, p.text))
        .child(theme.text(held.cards.len().to_string(), TypeRole::Mono, p.text_faint));
    line.into_iter().chain([header]).collect()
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

    fn drag(points: &[[f32; 2]], cancelled: bool) -> Option<HeaderEffect> {
        let mut state = HeaderDrag::Pressed {
            column: Some("a".to_owned()),
            at: [50.0, 20.0],
        };
        for at in points {
            assert_eq!(
                step(&mut state, HeaderEvent::Move(Some(*at)), &columns()),
                None
            );
        }
        step(&mut state, HeaderEvent::Up { cancelled }, &columns())
    }

    #[test]
    fn a_column_lands_past_those_whose_middle_it_passed() {
        let commit = |index| Some(HeaderEffect::Commit("a".to_owned(), index));
        assert_eq!(drag(&[[200.0, 20.0]], false), commit(1));
        assert_eq!(drag(&[[200.0, 20.0], [380.0, 30.0]], false), commit(2));
    }

    #[test]
    fn a_column_that_ends_where_it_was_moves_nothing() {
        assert_eq!(drag(&[[380.0, 20.0], [50.0, 20.0]], false), None);
        assert_eq!(drag(&[[52.0, 20.0]], false), None, "too short to lift it");
        assert_eq!(drag(&[[700.0, 20.0]], true), None, "Escape");
    }

    #[test]
    fn a_column_let_go_of_outside_the_board_goes_home() {
        let (column, at) = (Some("a".to_owned()), [50.0, 20.0]);
        let mut state = HeaderDrag::Pressed { column, at };
        for event in [
            HeaderEvent::Move(Some([380.0, 20.0])),
            HeaderEvent::Move(None),
        ] {
            step(&mut state, event, &columns());
        }
        let up = HeaderEvent::Up { cancelled: false };
        assert_eq!(step(&mut state, up, &columns()), None);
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
