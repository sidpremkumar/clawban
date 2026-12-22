//! Columns that make room for one in hand, as `BoardDragController` and `FloatingColumn` do in `BoardDrag.swift`.
//!
//! The columns keep their places in the row and are only drawn elsewhere, so nothing in them is built again and their
//! scrolling stays as it was.

use rune::{Anim, El, Spring, el};

use super::column::width;
use super::flights::SPRINGY;
use super::metrics::COLUMN_GAP;
use super::model::MovingColumn;
use super::state::BoardState;
use super::view::{PAD, SIDE, Wiring, probed};
use crate::tokens::radius;

const SETTLE: Spring = Spring::from_response(0.26, 0.82);
/// How much larger a carried column is.
const LIFTED: f32 = 1.025;

/// The columns, each where it stands while `moving` is in hand, with the gap under them.
pub(super) fn make_room<S: 'static>(
    wiring: &Wiring<S>,
    state: &BoardState,
    moving: &MovingColumn,
    columns: Vec<El>,
) -> Vec<El> {
    let known = state.columns();
    let widths: Vec<f32> = known.iter().map(|c| width(wiring, state, &c.id)).collect();
    let Some(from) = known.iter().position(|c| c.id == moving.column) else {
        return probed(state, columns);
    };
    let room = widths[from] + COLUMN_GAP;
    let gap = moving.gap.min(known.len() - 1);
    // Where the gap opens in the row: after the others before it.
    let others = widths.iter().enumerate().filter(|(i, _)| *i != from);
    let opens = SIDE
        + others
            .take(gap)
            .map(|(_, width)| width + COLUMN_GAP)
            .sum::<f32>();
    let held_at = if moving.landing {
        opens
    } else {
        moving.left + state.frames.scroll.get().offset
    };

    let color = known[from].color;
    let outline = el()
        .radius(radius::LG)
        .fill(color.alpha(0.06))
        .border(1.2, color.alpha(0.55))
        .border_dash(5.0, 4.0);
    let mut row = vec![place(opens, widths[from], outline).key("column-gap")];
    let mut rest = SIDE;
    for (i, (shell, column)) in columns.into_iter().zip(known).enumerate() {
        // Its frame is where it rests: how far it has slid is no part of where the next one lands.
        if let Some(probe) = state.frames.probe(&column.id) {
            row.push(place(rest, widths[i], el().drawn_rect_into(&probe.column)));
        }
        let shift = if i == from {
            held_at - rest
        } else {
            let index = if i > from { i - 1 } else { i };
            match (i > from, index >= gap) {
                (true, false) => -room,
                (false, true) => room,
                _ => 0.0,
            }
        };
        rest += widths[i] + COLUMN_GAP;
        let shell = shell.offset(shift, 0.0);
        row.push(if i != from {
            shell.offset_motion(SPRINGY)
        } else {
            let (motion, scale, (drop, blur, alpha)) = if moving.landing {
                (Anim::from(SETTLE), 1.0, (1.0, 6.0, 0.25))
            } else {
                (Anim::INSTANT, LIFTED, (14.0, 44.0, 0.55))
            };
            shell
                .offset_motion(motion)
                .scale(scale)
                .shadow(drop, blur, wiring.theme.p.shadow(alpha))
                .paint_order(1)
        });
    }
    row
}

/// Something as big as a column, `x` into the row and taking no room in it.
fn place(x: f32, width: f32, what: El) -> El {
    el().absolute(x, 0.0)
        .w(width)
        .h_full()
        .py(PAD)
        .a11y_hidden()
        .hover_passes_below()
        .child(what.w_full().h_full())
}
