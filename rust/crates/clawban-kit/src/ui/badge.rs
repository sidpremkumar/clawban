//! Things that say something and do nothing: dots, badges, chips and pills.

use rune::{El, Icon, el, row};

use super::icons::glyph;
use crate::effects::spinner;
use crate::theme::{Theme, ThemeColor};
use crate::tokens::{MEDIUM, SEMIBOLD, TypeRole, radius};

/// A flat dot in a status's colour. 7 points in a column's header.
pub fn status_dot(color: ThemeColor, size: f32) -> El {
    el().size(size, size)
        .shrink_by(0.0)
        .radius(size / 2.0)
        .fill(color.color())
        .a11y_hidden()
}

/// How strong a badge's fill and border are, without a tint of its own and with one.
fn strengths(theme: &Theme, tint: Option<ThemeColor>, plain_fill: f64) -> (f64, f64) {
    match (tint, theme.p.dark) {
        (None, true) => (plain_fill, 0.10),
        (None, false) => (plain_fill + 0.01, 0.14),
        (Some(_), true) => (0.13, 0.30),
        (Some(_), false) => (0.12, 0.30),
    }
}

fn badge(theme: &Theme, tint: Option<ThemeColor>, plain_fill: f64) -> El {
    let base = tint.unwrap_or(theme.p.ink());
    let (fill, border) = strengths(theme, tint, plain_fill);
    row()
        .center_y()
        .shrink_by(0.0)
        .px(6.0)
        .py(2.0)
        .radius(radius::SM)
        .fill(base.faded(fill))
        .border(0.5, base.faded(border))
}

/// An id, a count, a commit or a duration.
pub fn mono_badge(theme: &Theme, text: impl Into<String>, tint: Option<ThemeColor>) -> El {
    let ink = tint.unwrap_or(theme.p.text_dim);
    badge(theme, tint, 0.05).child(
        theme
            .text(text, TypeRole::Mono, ink)
            .max_lines(1)
            .truncate(),
    )
}

/// A label or a small fact on a card.
#[derive(Clone, Debug, Default)]
pub struct Chip {
    pub text: String,
    pub tint: Option<ThemeColor>,
    pub icon: Option<&'static Icon>,
    /// For an id: monospaced.
    pub mono: bool,
}

impl Chip {
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            ..Self::default()
        }
    }

    pub fn tint(mut self, tint: ThemeColor) -> Self {
        self.tint = Some(tint);
        self
    }

    pub fn icon(mut self, icon: &'static Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn mono(mut self) -> Self {
        self.mono = true;
        self
    }

    pub fn build(self, theme: &Theme) -> El {
        let ink = self.tint.unwrap_or(theme.p.text_dim);
        let (role, weight) = if self.mono {
            (TypeRole::Mono, SEMIBOLD)
        } else {
            (TypeRole::Meta, MEDIUM)
        };
        badge(theme, self.tint, 0.04)
            .gap(3.0)
            .children(
                self.icon
                    .map(|icon| glyph(theme, icon, TypeRole::Micro, ink)),
            )
            .child(
                theme
                    .styled(self.text, theme.t.font_weight(role, weight), ink)
                    .max_lines(1)
                    .truncate(),
            )
    }
}

/// What something is doing now, with an icon, or a spinner while it runs.
#[derive(Clone, Debug)]
pub struct Pill {
    pub text: String,
    pub tint: ThemeColor,
    /// `None` shows the spinner.
    pub icon: Option<&'static Icon>,
    pub help: String,
}

impl Pill {
    pub fn build(self, theme: &Theme) -> El {
        let ink = self.tint;
        let lead = match self.icon {
            Some(icon) => glyph(theme, icon, TypeRole::Micro, ink),
            None => spinner(ink.color(), theme.t.scaled(9.0), 1.4),
        };
        let pill = badge(theme, Some(ink), 0.0)
            .gap(4.0)
            .fill(ink.faded(0.12))
            .border(0.5, ink.faded(0.28))
            .child(lead)
            .child(theme.text(self.text, TypeRole::Micro, ink).max_lines(1));
        if self.help.is_empty() {
            pill
        } else {
            pill.help(self.help)
        }
    }
}
