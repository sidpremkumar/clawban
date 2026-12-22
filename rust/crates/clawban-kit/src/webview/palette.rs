//! The theme colours a canvas is drawn with: `ThemeColor` and the part of `ThemePalette` the page's CSS uses.

/// An sRGB colour, each part from 0 to 1. Kept inside the module: the app's own colour type is Rune's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct ThemeColor {
    pub r: f64,
    pub g: f64,
    pub b: f64,
    pub a: f64,
}

impl ThemeColor {
    pub const fn rgb(r: f64, g: f64, b: f64) -> Self {
        Self::rgba(r, g, b, 1.0)
    }

    pub const fn rgba(r: f64, g: f64, b: f64, a: f64) -> Self {
        Self { r, g, b, a }
    }

    /// Mixes towards `other` by `t` (0 is this colour, 1 the other).
    pub fn blended(self, other: Self, t: f64) -> Self {
        let mix = |from: f64, to: f64| from + (to - from) * t.clamp(0.0, 1.0);
        Self {
            r: mix(self.r, other.r),
            g: mix(self.g, other.g),
            b: mix(self.b, other.b),
            a: mix(self.a, other.a),
        }
    }

    /// `#RRGGBB` when opaque, `rgba(r,g,b,a)` when translucent. Built from numbers only, so no theme can put CSS or
    /// script of its own into a page.
    pub fn css(self) -> String {
        let byte = |part: f64| (part.clamp(0.0, 1.0) * 255.0).round() as u8;
        let (r, g, b) = (byte(self.r), byte(self.g), byte(self.b));
        if self.a >= 0.999 {
            format!("#{r:02X}{g:02X}{b:02X}")
        } else {
            format!("rgba({r},{g},{b},{})", three_digits(self.a.max(0.0)))
        }
    }
}

/// Three significant digits without trailing zeros, as C's `%.3g` prints a number between 0 and 1.
fn three_digits(value: f64) -> String {
    if value < 0.0001 {
        return "0".to_owned();
    }
    let decimals = (2 - value.log10().floor() as i32).max(0) as usize;
    let text = format!("{value:.decimals$}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// The colours a page can use, under the names its CSS variables have.
#[derive(Clone, Debug, PartialEq)]
pub struct Palette {
    pub dark: bool,
    pub(super) column: ThemeColor,
    pub(super) card: ThemeColor,
    pub(super) card_hover: ThemeColor,
    pub(super) hairline: ThemeColor,
    pub(super) hairline_strong: ThemeColor,
    pub(super) text: ThemeColor,
    pub(super) text_dim: ThemeColor,
    pub(super) text_faint: ThemeColor,
    pub(super) accent: ThemeColor,
    pub(super) code_background: ThemeColor,
    pub(super) blue: ThemeColor,
    pub(super) indigo: ThemeColor,
    pub(super) amber: ThemeColor,
    pub(super) amber_text: ThemeColor,
    pub(super) green: ThemeColor,
    pub(super) purple: ThemeColor,
    pub(super) red: ThemeColor,
    pub(super) red_text: ThemeColor,
    pub(super) cyan: ThemeColor,
}

impl Palette {
    /// The app's own dark theme, `ThemePalette.classic`.
    pub const CLASSIC: Self = Self {
        dark: true,
        column: ThemeColor::rgb(0.059, 0.059, 0.071),
        card: ThemeColor::rgb(0.090, 0.090, 0.106),
        card_hover: ThemeColor::rgb(0.114, 0.114, 0.133),
        hairline: ThemeColor::rgba(1.0, 1.0, 1.0, 0.07),
        hairline_strong: ThemeColor::rgba(1.0, 1.0, 1.0, 0.14),
        text: ThemeColor::rgba(1.0, 1.0, 1.0, 0.92),
        text_dim: ThemeColor::rgba(1.0, 1.0, 1.0, 0.55),
        text_faint: ThemeColor::rgba(1.0, 1.0, 1.0, 0.32),
        accent: ThemeColor::rgb(0.36, 0.52, 1.0),
        code_background: ThemeColor::rgba(0.0, 0.0, 0.0, 0.35),
        blue: ThemeColor::rgb(0.36, 0.52, 1.0),
        indigo: ThemeColor::rgb(0.42, 0.45, 0.95),
        amber: ThemeColor::rgb(0.98, 0.72, 0.22),
        amber_text: ThemeColor::rgb(0.98, 0.72, 0.22),
        green: ThemeColor::rgb(0.30, 0.80, 0.52),
        purple: ThemeColor::rgb(0.70, 0.48, 0.98),
        red: ThemeColor::rgb(0.96, 0.38, 0.38),
        red_text: ThemeColor::rgb(0.96, 0.38, 0.38),
        cyan: ThemeColor::rgb(0.25, 0.78, 0.88),
    };

    /// The light theme pictures for GitHub are drawn in: `ThemePalette.fromT3Colors` with no colours of its own.
    pub const LIGHT: Self = Self {
        dark: false,
        column: ThemeColor::rgb(0.9408, 0.9408, 0.9504),
        card: ThemeColor::rgb(0.998, 0.998, 0.999),
        card_hover: ThemeColor::rgb(0.97398, 0.97398, 0.97859),
        hairline: ThemeColor::rgba(0.0, 0.0, 0.0, 0.75),
        hairline_strong: ThemeColor::rgba(0.0, 0.0, 0.0, 0.226),
        text: ThemeColor::rgb(0.15, 0.15, 0.17),
        text_dim: ThemeColor::rgb(0.46321, 0.46321, 0.47619),
        text_faint: ThemeColor::rgb(0.62365, 0.62365, 0.63304),
        accent: ThemeColor::rgb(0.11, 0.31, 0.85),
        code_background: ThemeColor::rgb(0.9408, 0.9408, 0.9504),
        blue: ThemeColor::rgb(0.14, 0.38, 0.86),
        indigo: ThemeColor::rgb(0.32, 0.34, 0.82),
        amber: ThemeColor::rgb(0.67882, 0.39654, 0.01604),
        amber_text: ThemeColor::rgb(0.63225, 0.36587, 0.01377),
        green: ThemeColor::rgb(0.1, 0.54, 0.33),
        purple: ThemeColor::rgb(0.48, 0.27, 0.82),
        red: ThemeColor::rgb(0.82, 0.16, 0.2),
        red_text: ThemeColor::rgb(0.82, 0.16, 0.2),
        cyan: ThemeColor::rgb(0.06, 0.5, 0.62),
    };

    /// `Light` or `CLASSIC`.
    pub fn for_appearance(dark: bool) -> Self {
        if dark { Self::CLASSIC } else { Self::LIGHT }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn css_is_hex_when_opaque_and_rgba_when_not() {
        assert_eq!(ThemeColor::rgb(0.98, 0.72, 0.22).css(), "#FAB838");
        let faint = |a| ThemeColor::rgba(1.0, 1.0, 1.0, a).css();
        assert_eq!(faint(0.07), "rgba(255,255,255,0.07)");
        assert_eq!(faint(0.9), "rgba(255,255,255,0.9)");
        assert_eq!(faint(0.12345), "rgba(255,255,255,0.123)");
        assert_eq!(faint(0.0), "rgba(255,255,255,0)");
    }

    #[test]
    fn charts_have_their_own_colours_in_each_theme() {
        assert_ne!(Palette::CLASSIC.chart(), Palette::LIGHT.chart());
        assert_eq!(Palette::CLASSIC.chart()[0], Palette::CLASSIC.blue.css());
    }
}
