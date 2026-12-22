//! A board's icon: its emoji, its picture, or else a symbol.

use rune::{El, el, icon};

use super::icons;
use crate::theme::{Theme, ThemeColor};
use crate::tokens::REGULAR;

/// The app loads pictures; the kit only gives them their room.
pub enum BoardIcon<'a> {
    Emoji(&'a str),
    /// A picture's element, drawn into the square.
    Picture(El),
    /// An SF Symbol's name, as boards save them. See [`icons::named`].
    Symbol(&'a str),
}

pub fn board_icon(theme: &Theme, what: BoardIcon<'_>, size: f32, color: ThemeColor) -> El {
    let inside = match what {
        BoardIcon::Emoji(emoji) => theme
            .styled(
                emoji,
                rune::TextStyle::new(size * 0.8, REGULAR).lh(1.0),
                color,
            )
            .nowrap(),
        BoardIcon::Picture(picture) => picture.w_full().h_full(),
        BoardIcon::Symbol(name) => icon(icons::named(name), size).color(color.color()),
    };
    el().size(size, size)
        .shrink_by(0.0)
        .center()
        .a11y_hidden()
        .child(inside)
}
