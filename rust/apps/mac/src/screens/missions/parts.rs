//! What the missions' cards are put together from.

use clawban_domain::mission::review::MissionVerdict;
use clawban_kit::theme::{Theme, ThemeColor};
use clawban_kit::tokens::{BOLD, SEMIBOLD, TypeRole, radius};
use clawban_kit::ui::icons::{self, glyph};
use rune::{El, Icon, Tx, col, row};

use crate::shell::state::AppState;
use crate::shell::views::ring;

/// A colour, and the one its words are written in.
#[derive(Clone, Copy)]
pub struct Tone {
    pub fill: ThemeColor,
    pub ink: ThemeColor,
}

impl Tone {
    pub const fn plain(color: ThemeColor) -> Self {
        Self {
            fill: color,
            ink: color,
        }
    }

    pub const fn amber(theme: &Theme) -> Self {
        Self {
            fill: theme.p.amber,
            ink: theme.p.amber_text,
        }
    }

    pub const fn red(theme: &Theme) -> Self {
        Self {
            fill: theme.p.red,
            ink: theme.p.red_text,
        }
    }

    pub const fn green(theme: &Theme) -> Self {
        Self::plain(theme.p.green)
    }

    pub const fn faint(theme: &Theme) -> Self {
        Self::plain(theme.p.text_faint)
    }

    pub const fn verdict(theme: &Theme, verdict: MissionVerdict) -> Self {
        match verdict {
            MissionVerdict::Pass => Self::green(theme),
            MissionVerdict::NeedsWork => Self::amber(theme),
            MissionVerdict::Blocked => Self::red(theme),
        }
    }
}

/// How strongly a tag's colour fills it.
const fn tint(theme: &Theme) -> f64 {
    if theme.p.dark { 0.14 } else { 0.11 }
}

fn frame() -> El {
    row()
        .center_y()
        .gap(4.0)
        .shrink_by(0.0)
        .px(6.0)
        .py(2.0)
        .radius(radius::SM)
}

/// A word on its colour: "PASS", "Agent working".
pub fn tag(theme: &Theme, words: impl Into<String>, tone: Tone) -> El {
    frame()
        .fill(tone.fill.faded(tint(theme)))
        .child(theme.text(words, TypeRole::Micro, tone.ink))
}

/// The same, bold: a verdict.
pub fn strong_tag(theme: &Theme, words: impl Into<String>, tone: Tone) -> El {
    let style = theme.t.font_weight(TypeRole::Micro, BOLD);
    frame()
        .fill(tone.fill.faded(tint(theme)))
        .child(theme.styled(words, style, tone.ink))
}

/// What a piece of code stands in.
pub fn code_frame() -> El {
    frame().px(5.0).py(1.0)
}

/// A quiet piece of code: "W2", "S1", a file.
pub fn code(theme: &Theme, words: impl Into<String>, ink: ThemeColor) -> El {
    code_frame()
        .fill(theme.p.card_hover.color())
        .child(theme.text(words, TypeRole::Mono, ink))
}

/// The same on a colour: a commit, what is out of date.
pub fn tinted_code(theme: &Theme, words: impl Into<String>, tone: Tone) -> El {
    code_frame()
        .fill(tone.fill.faded(tint(theme)))
        .child(theme.text(words, TypeRole::Mono, tone.ink))
}

/// "S2" in the column the stages' titles stand beside.
pub fn stage_tag(theme: &Theme, tag: impl Into<String>) -> El {
    let style = theme.t.font_weight(TypeRole::Mono, SEMIBOLD);
    theme
        .styled(tag, style, theme.p.text_dim)
        .min_w(theme.t.scaled(24.0))
        .shrink_by(0.0)
}

/// "SCOPING · 4 LENSES".
pub fn label(theme: &Theme, words: impl Into<String>) -> El {
    theme.text(words, TypeRole::Micro, theme.p.text_faint)
}

/// A line with its label on the left and a sum on the right.
pub fn labelled(theme: &Theme, words: impl Into<String>, end: Option<El>) -> El {
    row()
        .w_full()
        .center_y()
        .gap(6.0)
        .child(label(theme, words).shrink())
        .child(rune::el().grow(1.0).min_w(4.0))
        .children(end)
}

/// "•  Share links are ten characters long".
pub fn bullet(theme: &Theme, words: &str, ink: ThemeColor) -> El {
    theme
        .text(format!("•  {words}"), TypeRole::Meta, ink)
        .wrap()
        .selectable(true)
}

/// Text that wraps, in the small size.
pub fn small(theme: &Theme, words: impl Into<String>, ink: ThemeColor) -> El {
    theme.text(words, TypeRole::Meta, ink).wrap()
}

/// A card of the tray.
pub fn card(theme: &Theme) -> El {
    col()
        .w_full()
        .gap(10.0)
        .padding(12.0)
        .radius(radius::LG)
        .fill(theme.p.card.color())
        .border(1.0, theme.p.hairline_strong.color())
}

/// A box in a card, in a colour.
pub fn tinted(tone: Tone, fill: f64, border: f64) -> El {
    col()
        .w_full()
        .gap(5.0)
        .padding(8.0)
        .radius(radius::MD)
        .fill(tone.fill.faded(fill))
        .border(1.0, tone.fill.faded(border))
}

/// A line that folds what is under it.
pub fn fold(
    theme: &Theme,
    (key, label): (String, String),
    is_open: bool,
    flip: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    let arrow = if is_open {
        &icons::CHEVRON_DOWN
    } else {
        &icons::CHEVRON_RIGHT
    };
    pressable(theme, key, label, flip)
        .expanded(is_open)
        .child(glyph(theme, arrow, TypeRole::Micro, theme.p.text_faint))
}

/// A row that is a button.
pub fn pressable(
    theme: &Theme,
    key: String,
    label: String,
    press: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    ring(theme, row())
        .key(key)
        .role("button")
        .label(label)
        .center_y()
        .gap(5.0)
        .radius(radius::SM)
        .focusable(true)
        .press_on_return()
        .on_press(press)
}

/// Words that are a button, in a colour.
pub fn text_button(
    theme: &Theme,
    (key, label): (String, &str),
    ink: ThemeColor,
    press: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    pressable(theme, key, label.to_owned(), press)
        .shrink_by(0.0)
        .child(theme.text(label, TypeRole::Meta, ink))
}

pub fn small_glyph(theme: &Theme, icon: &'static Icon, ink: ThemeColor) -> El {
    glyph(theme, icon, TypeRole::Micro, ink).shrink_by(0.0)
}
