//! Tables that wrap their cells to fit the chat, and scroll sideways only when even narrow columns don't fit.

use rune::{Align, El, TextStyle, col, el, row};

use super::context::ChatCx;
use super::text::Ink;
use crate::markdown::{Alignment, MediaKind, Piece, Table, column_widths, split_media};
use crate::tokens::{REGULAR, SEMIBOLD, TypeRole, radius};

/// The narrowest a column gets before the table scrolls.
const FLOOR: f32 = 64.0;
/// The widest a column gets in a table that scrolls.
const CAP: f32 = 240.0;
const PAD: (f32, f32) = (7.0, 4.0);
/// The largest a picture in a cell is.
const PICTURE: (f32, f32) = (260.0, 200.0);

pub(super) fn table_view<S: 'static>(cx: &ChatCx<'_, S>, id: &str, table: &Table) -> El {
    let p = &cx.theme.p;
    let columns = table.header.len();
    let style = |head: bool| {
        let weight = if head { SEMIBOLD } else { REGULAR };
        cx.theme.t.font_weight(TypeRole::Body, weight)
    };
    let lines: Vec<&Vec<String>> = std::iter::once(&table.header).chain(&table.rows).collect();
    let mut ideal = vec![0.0_f32; columns];
    for (at, line) in lines.iter().enumerate() {
        for (width, cell) in ideal.iter_mut().zip(*line) {
            *width = width.max(cell_width(cx, cell, style(at == 0)) + 2.0 * PAD.0);
        }
    }
    // The border's own two points.
    let room = cx.width - 2.0;
    let narrowest: f32 = ideal.iter().map(|width| width.min(FLOOR)).sum();
    let scrolls = narrowest > room;
    let widths = if scrolls {
        ideal.iter().map(|width| width.min(CAP)).collect()
    } else {
        column_widths(&ideal, room, FLOOR)
    };
    let cell = |at: usize, column: usize, text: &str| {
        let align = match table.alignments[column] {
            Alignment::Leading => Align::Start,
            Alignment::Center => Align::Center,
            Alignment::Trailing => Align::End,
        };
        let ink = Ink {
            style: style(at == 0),
            color: p.text,
            align,
        };
        let inside = ChatCx {
            width: widths[column] - 2.0 * PAD.0,
            ..*cx
        };
        el().w(widths[column])
            .shrink_by(0.0)
            .items_start()
            .role(if at == 0 { "columnheader" } else { "cell" })
            .px(PAD.0)
            .py(PAD.1)
            .child(inside.pieces(text, ink, 4.0, PICTURE).grow(1.0).min_w(0.0))
            .children((column > 0).then(|| {
                let line = el().absolute(0.0, 0.0).w(1.0).h_full();
                line.fill(p.hairline.color()).a11y_hidden()
            }))
    };
    let rows = lines.iter().enumerate().map(|(at, line)| {
        let cells = line.iter().enumerate();
        let cells = row()
            .role("row")
            .items_stretch()
            .children(cells.map(|(column, text)| cell(at, column, text)));
        let above = match at {
            0 => return cells.fill(p.ink().faded(0.04)),
            1 => p.hairline_strong,
            _ => p.hairline,
        };
        let line = el().w_full().h(1.0).fill(above.color()).a11y_hidden();
        cells.child(line.absolute(0.0, 0.0))
    });
    let grid = col()
        .role("table")
        .self_start()
        .shrink_by(0.0)
        .radius(radius::MD)
        .clip_rounded(radius::MD)
        .border(1.0, p.hairline_strong.color())
        .children(rows);
    if scrolls {
        let key = format!("table-{id}");
        return row().key(key).w_full().scroll_x().child(grid);
    }
    grid
}

fn cell_width<S: 'static>(cx: &ChatCx<'_, S>, text: &str, style: TextStyle) -> f32 {
    let widths = split_media(text).into_iter().map(|piece| match piece {
        Piece::Text(text) => cx.ideal_width(&text, style),
        Piece::Media(media) => match media.kind {
            MediaKind::Image => super::media::image_size(cx, &media, PICTURE).0,
            MediaKind::Video => PICTURE.0,
        },
    });
    widths.fold(0.0, f32::max)
}
