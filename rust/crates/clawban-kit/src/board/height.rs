//! How tall a card is, from what it says. The board lays cards out from these heights, so it has to know them before
//! anything is drawn, and for cards that never are.
//!
//! Every line of a card is one of the rows here. The view gives its rows these same heights, and a test holds the two
//! together.

use rune::TextStyle;
use rune::text::measure_lines;

use super::face::{CardAction, CardFace, CardStatus, StuckLoop};
use super::metrics::{CARD_INSET, COLUMN_WIDTH};
use crate::tokens::{REGULAR, SEMIBOLD, Tokens, TypeRole};

pub(crate) const PAD_X: f32 = 11.0;
pub(crate) const PAD_TOP: f32 = 9.0;
pub(crate) const PAD_BOTTOM: f32 = 9.0;
/// Over the agent's band.
pub(crate) const PAD_BAND: f32 = 8.0;
/// Between the rows, and between the top line and the title.
pub(crate) const GAP: f32 = 6.0;
pub(crate) const META_GAP: f32 = 5.0;
pub(crate) const BAND_PAD: f32 = 6.0;
pub(crate) const TITLE_LINES: usize = 3;
pub(crate) const DETAIL_LINES: usize = 2;
/// Between a badge or headline and the lines that explain it.
pub(crate) const BADGE_GAP: f32 = 3.0;
pub(crate) const HEADLINE_GAP: f32 = 2.0;
/// The last line, when it has no band, sits this much lower.
pub(crate) const ACTION_DROP: f32 = 2.0;

/// A column's width. It grows with the text zoom, so cards keep their shape.
pub fn column_width(t: Tokens) -> f32 {
    t.scaled(COLUMN_WIDTH)
}

/// The width of a card in a column.
pub fn card_width(t: Tokens) -> f32 {
    column_width(t) - 2.0 * CARD_INSET
}

/// The height of `lines` lines at most.
fn wrapped(text: &str, style: TextStyle, width: f32, lines: usize) -> f32 {
    let count = measure_lines(text, style, Some(width)).len();
    count.clamp(1, lines) as f32 * style.line_px()
}

fn line(t: Tokens, role: TypeRole) -> f32 {
    t.font(role).line_px()
}

/// The heights of a card's rows, from the type scale alone.
pub(crate) mod rows {
    use super::*;

    pub fn title(t: Tokens) -> TextStyle {
        t.font_weight(TypeRole::Body, SEMIBOLD)
    }

    pub fn starting(t: Tokens) -> TextStyle {
        t.sized(12.0, REGULAR)
    }

    pub fn avatar(t: Tokens) -> f32 {
        t.scaled(16.0)
    }

    pub fn meta(t: Tokens, linear_column: bool) -> f32 {
        let chip = if linear_column { chip(t) } else { 0.0 };
        avatar(t).max(line(t, TypeRole::Mono)).max(chip)
    }

    pub fn chip(t: Tokens) -> f32 {
        line(t, TypeRole::Mono).max(line(t, TypeRole::Meta)) + 4.0
    }

    pub fn badge(t: Tokens) -> f32 {
        line(t, TypeRole::Micro) + 4.0
    }

    pub fn claw(t: Tokens) -> f32 {
        t.scaled(14.0)
    }

    pub fn working(t: Tokens) -> f32 {
        claw(t).max(line(t, TypeRole::Meta))
    }

    pub fn button(t: Tokens) -> f32 {
        t.control_height().max(line(t, TypeRole::Meta) + 9.0)
    }

    /// The agent's line: its icon buttons, and maybe a button or a pull request.
    pub fn agent(t: Tokens) -> f32 {
        t.icon_button().max(button(t))
    }
}

fn stuck(stuck: &StuckLoop, width: f32, t: Tokens) -> f32 {
    let summary = stuck.summary.as_ref().map_or(0.0, |summary| {
        BADGE_GAP + wrapped(summary, t.font(TypeRole::Meta), width, DETAIL_LINES)
    });
    rows::badge(t) + summary
}

fn status(status: &CardStatus, width: f32, t: Tokens) -> f32 {
    let meta = t.font(TypeRole::Meta);
    match status {
        CardStatus::Starting(_) => rows::claw(t).max(rows::starting(t).line_px()),
        CardStatus::Working { .. } | CardStatus::Holding { .. } => rows::working(t),
        CardStatus::NeedsYou {
            headline, detail, ..
        } => {
            let bold = t.font_weight(TypeRole::Meta, SEMIBOLD);
            let detail = detail.as_ref().map_or(0.0, |detail| {
                HEADLINE_GAP + wrapped(detail, meta, width, DETAIL_LINES)
            });
            wrapped(headline, bold, width, DETAIL_LINES) + detail
        }
        CardStatus::Quiet(text) => wrapped(text, meta, width, DETAIL_LINES),
    }
}

/// The height of `face` in a card `width` points wide.
pub fn card_height(face: &CardFace, width: f32, t: Tokens) -> f32 {
    let inner = (width - 2.0 * PAD_X).max(0.0);
    let mut height = wrapped(&face.title, rows::title(t), inner, TITLE_LINES);
    if face.has_meta() {
        height += rows::meta(t, face.meta.linear_column.is_some()) + META_GAP;
    }
    let mut row = |tall: f32| height += GAP + tall;
    if face.parent.is_some() || face.subtasks.is_some() {
        row(rows::chip(t));
    }
    if let Some(loop_) = &face.stuck {
        row(stuck(loop_, inner, t));
    }
    if let Some(shown) = face.shown_status() {
        row(status(shown, inner, t));
    }
    if face.banded().is_some() {
        return height + PAD_TOP + PAD_BAND + 1.0 + 2.0 * BAND_PAD + rows::agent(t);
    }
    match face.action {
        CardAction::None => {}
        CardAction::Start { .. } => row(ACTION_DROP + rows::button(t)),
        CardAction::Agent(_) => row(ACTION_DROP + rows::agent(t)),
    }
    height + PAD_TOP + PAD_BOTTOM
}
