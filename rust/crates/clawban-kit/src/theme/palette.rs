//! Every colour a Clawban surface, border, text level or state uses.

use std::borrow::Cow;

use super::{Appearance, CLASSIC_ID, ThemeColor};

/// The resolved colours of one theme in one appearance. The only palette in the kit: the board, web pages and every
/// component read it.
#[derive(Clone, Debug, PartialEq)]
pub struct Palette {
    pub id: Cow<'static, str>,
    pub name: Cow<'static, str>,
    pub dark: bool,

    pub canvas: ThemeColor,
    pub toolbar: ThemeColor,
    pub toolbar_border: ThemeColor,
    pub sidebar: ThemeColor,
    pub sidebar_text: ThemeColor,
    pub sidebar_muted: ThemeColor,
    pub sidebar_row_hover: ThemeColor,
    pub sidebar_row_selected: ThemeColor,
    pub sidebar_border: ThemeColor,
    pub column: ThemeColor,
    pub card: ThemeColor,
    pub card_hover: ThemeColor,
    pub card_border: ThemeColor,
    pub hairline: ThemeColor,
    pub hairline_strong: ThemeColor,
    pub text: ThemeColor,
    pub text_dim: ThemeColor,
    pub text_faint: ThemeColor,
    pub accent: ThemeColor,
    pub accent_foreground: ThemeColor,
    pub code_background: ThemeColor,
    pub code_foreground: ThemeColor,

    pub blue: ThemeColor,
    pub indigo: ThemeColor,
    pub amber: ThemeColor,
    pub green: ThemeColor,
    pub purple: ThemeColor,
    pub red: ThemeColor,
    pub cyan: ThemeColor,

    /// Amber and red for small text: at least 4.5:1 on the canvas, columns and cards.
    pub amber_text: ThemeColor,
    pub red_text: ThemeColor,
    /// Selection and focus are neutral, so they never look like amber's "you're needed".
    pub selection_fill: ThemeColor,
    pub selection_border: ThemeColor,
    pub focus_ring: ThemeColor,
}

const WHITE: ThemeColor = ThemeColor::WHITE;
const BLACK: ThemeColor = ThemeColor::BLACK;

impl Palette {
    /// The app's own dark theme.
    pub const CLASSIC: Self = Self {
        id: Cow::Borrowed(CLASSIC_ID),
        name: Cow::Borrowed("Clawban Classic"),
        dark: true,
        canvas: ThemeColor::rgb(0.031, 0.031, 0.039),
        toolbar: ThemeColor::rgb(0.031, 0.031, 0.039),
        toolbar_border: WHITE.with_alpha(0.07),
        sidebar: ThemeColor::rgb(0.043, 0.043, 0.051),
        sidebar_text: WHITE.with_alpha(0.92),
        sidebar_muted: WHITE.with_alpha(0.52),
        sidebar_row_hover: WHITE.with_alpha(0.06),
        sidebar_row_selected: WHITE.with_alpha(0.11),
        sidebar_border: WHITE.with_alpha(0.08),
        column: ThemeColor::rgb(0.059, 0.059, 0.071),
        card: ThemeColor::rgb(0.090, 0.090, 0.106),
        card_hover: ThemeColor::rgb(0.114, 0.114, 0.133),
        card_border: WHITE.with_alpha(0.09),
        hairline: WHITE.with_alpha(0.07),
        hairline_strong: WHITE.with_alpha(0.14),
        text: WHITE.with_alpha(0.92),
        text_dim: WHITE.with_alpha(0.55),
        text_faint: WHITE.with_alpha(0.32),
        accent: ThemeColor::rgb(0.36, 0.52, 1.0),
        accent_foreground: WHITE,
        code_background: BLACK.with_alpha(0.35),
        code_foreground: ThemeColor::rgb(0.86, 0.80, 0.98),
        blue: ThemeColor::rgb(0.36, 0.52, 1.0),
        indigo: ThemeColor::rgb(0.42, 0.45, 0.95),
        amber: ThemeColor::rgb(0.98, 0.72, 0.22),
        green: ThemeColor::rgb(0.30, 0.80, 0.52),
        purple: ThemeColor::rgb(0.70, 0.48, 0.98),
        red: ThemeColor::rgb(0.96, 0.38, 0.38),
        cyan: ThemeColor::rgb(0.25, 0.78, 0.88),
        amber_text: ThemeColor::rgb(0.98, 0.72, 0.22),
        red_text: ThemeColor::rgb(0.96, 0.38, 0.38),
        selection_fill: WHITE.with_alpha(0.12),
        selection_border: WHITE.with_alpha(0.24),
        focus_ring: WHITE.with_alpha(0.32),
    };

    /// The light theme pictures for GitHub are drawn in: [`Palette::from_t3_colors`] with no colours of its own, which
    /// a test checks.
    pub const LIGHT: Self = Self {
        id: Cow::Borrowed("light"),
        name: Cow::Borrowed("Light"),
        dark: false,
        canvas: ThemeColor::rgb(0.98, 0.98, 0.99),
        toolbar: ThemeColor::rgb(0.98, 0.98, 0.99),
        toolbar_border: BLACK.with_alpha(0.075),
        sidebar: ThemeColor::rgb(0.9408, 0.9408, 0.9504),
        sidebar_text: ThemeColor::rgb(0.15, 0.15, 0.17),
        sidebar_muted: ThemeColor::rgb(0.460995, 0.460995, 0.474027),
        sidebar_row_hover: ThemeColor::rgb(0.86769, 0.88529, 0.94157),
        sidebar_row_selected: ThemeColor::rgb(0.80787, 0.83987, 0.93434),
        sidebar_border: BLACK.with_alpha(0.07),
        column: ThemeColor::rgb(0.9408, 0.9408, 0.9504),
        card: ThemeColor::rgb(0.998, 0.998, 0.999),
        card_hover: ThemeColor::rgb(0.97398, 0.97398, 0.97859),
        card_border: BLACK.with_alpha(0.10),
        hairline: BLACK.with_alpha(0.075),
        hairline_strong: BLACK.with_alpha(0.226),
        text: ThemeColor::rgb(0.15, 0.15, 0.17),
        text_dim: ThemeColor::rgb(0.46321, 0.46321, 0.47619),
        text_faint: ThemeColor::rgb(0.62365, 0.62365, 0.63304),
        accent: ThemeColor::rgb(0.11, 0.31, 0.85),
        accent_foreground: WHITE,
        code_background: ThemeColor::rgb(0.9408, 0.9408, 0.9504),
        code_foreground: ThemeColor::rgb(0.11, 0.31, 0.85),
        blue: ThemeColor::rgb(0.14, 0.38, 0.86),
        indigo: ThemeColor::rgb(0.32, 0.34, 0.82),
        amber: ThemeColor::rgb(0.67882, 0.39654, 0.01604),
        green: ThemeColor::rgb(0.10, 0.54, 0.33),
        purple: ThemeColor::rgb(0.48, 0.27, 0.82),
        red: ThemeColor::rgb(0.82, 0.16, 0.20),
        cyan: ThemeColor::rgb(0.06, 0.50, 0.62),
        amber_text: ThemeColor::rgb(0.63225, 0.36587, 0.01377),
        red_text: ThemeColor::rgb(0.82, 0.16, 0.20),
        selection_fill: BLACK.with_alpha(0.10),
        selection_border: BLACK.with_alpha(0.24),
        focus_ring: BLACK.with_alpha(0.30),
    };

    /// `LIGHT` or `CLASSIC`.
    pub fn for_appearance(dark: bool) -> Self {
        if dark { Self::CLASSIC } else { Self::LIGHT }
    }

    pub const fn appearance(&self) -> Appearance {
        if self.dark {
            Appearance::Dark
        } else {
            Appearance::Light
        }
    }

    /// Neutral ink for translucent washes: white on dark, black on light.
    pub const fn ink(&self) -> ThemeColor {
        if self.dark { WHITE } else { BLACK }
    }

    /// The colour of an agent at work: the app icon's claw.
    pub const fn working(&self) -> ThemeColor {
        self.purple
    }

    /// The lines a finished card throws. Paler than amber, and only on screen for a moment.
    pub const fn spark(&self) -> ThemeColor {
        if self.dark {
            ThemeColor::rgb(1.0, 0.86, 0.5)
        } else {
            ThemeColor::rgb(0.87, 0.62, 0.10)
        }
    }

    /// Shadows are lighter on light themes, where they would look muddy.
    pub fn shadow(&self, opacity_on_dark: f64) -> rune::Color {
        BLACK.faded(if self.dark {
            opacity_on_dark
        } else {
            opacity_on_dark * 0.32
        })
    }

    /// The eight colours charts take their series from.
    pub fn chart(&self) -> [String; 8] {
        [
            self.blue,
            self.green,
            self.amber,
            self.purple,
            self.cyan,
            self.red,
            self.indigo,
            self.amber.blended(self.red, 0.45),
        ]
        .map(ThemeColor::css)
    }
}
