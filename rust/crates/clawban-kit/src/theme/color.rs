//! A colour as themes write it: sRGB from 0 to 1, with the CSS forms they use and contrast helpers.

use rune::Color;
use rune::color::srgb_decode;

/// An sRGB colour, each part from 0 to 1. Kept apart from Rune's `Color`, which is linear: blending and contrast here
/// match the Swift app's numbers. [`ThemeColor::color`] converts for drawing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThemeColor {
    pub r: f64,
    pub g: f64,
    pub b: f64,
    pub a: f64,
}

impl ThemeColor {
    pub const WHITE: Self = Self::rgb(1.0, 1.0, 1.0);
    pub const BLACK: Self = Self::rgb(0.0, 0.0, 0.0);

    pub const fn rgb(r: f64, g: f64, b: f64) -> Self {
        Self::rgba(r, g, b, 1.0)
    }

    pub const fn rgba(r: f64, g: f64, b: f64, a: f64) -> Self {
        Self {
            r: r.clamp(0.0, 1.0),
            g: g.clamp(0.0, 1.0),
            b: b.clamp(0.0, 1.0),
            a: a.clamp(0.0, 1.0),
        }
    }

    /// For drawing.
    pub fn color(self) -> Color {
        let part = |value: f64| srgb_decode(value as f32);
        Color {
            r: part(self.r),
            g: part(self.g),
            b: part(self.b),
            a: self.a as f32,
        }
    }

    /// For drawing, with its opacity multiplied by `opacity`, as SwiftUI's `Color.opacity`.
    pub fn faded(self, opacity: f64) -> Color {
        self.thinned(opacity).color()
    }

    /// With its opacity multiplied by `by`.
    pub(super) const fn thinned(self, by: f64) -> Self {
        self.with_alpha(self.a * by)
    }

    pub const fn with_alpha(self, a: f64) -> Self {
        Self::rgba(self.r, self.g, self.b, a)
    }

    /// Mixes towards `other` by `t` (0 is this colour, 1 the other).
    pub fn blended(self, other: Self, t: f64) -> Self {
        let mix = |from: f64, to: f64| from + (to - from) * t.clamp(0.0, 1.0);
        Self::rgba(
            mix(self.r, other.r),
            mix(self.g, other.g),
            mix(self.b, other.b),
            mix(self.a, other.a),
        )
    }

    /// Straight-line RGB distance, 0 to √3. Tells whether two surfaces look different.
    pub fn distance(self, other: Self) -> f64 {
        let (r, g, b) = (self.r - other.r, self.g - other.g, self.b - other.b);
        (r * r + g * g + b * b).sqrt()
    }

    /// WCAG 2.1 relative luminance: 0 is black, 1 is white.
    pub fn relative_luminance(self) -> f64 {
        let linear = |c: f64| {
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(self.r) + 0.7152 * linear(self.g) + 0.0722 * linear(self.b)
    }

    pub fn contrast_ratio(self, other: Self) -> f64 {
        let (a, b) = (self.relative_luminance(), other.relative_luminance());
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    /// Moves towards `target` until the contrast against `background` reaches `ratio`.
    pub fn ensuring_contrast(self, background: Self, ratio: f64, target: Self) -> Self {
        if self.contrast_ratio(background) >= ratio {
            return self;
        }
        let (mut low, mut high) = (0.0, 1.0);
        for _ in 0..14 {
            let middle = (low + high) / 2.0;
            if self.blended(target, middle).contrast_ratio(background) >= ratio {
                high = middle;
            } else {
                low = middle;
            }
        }
        self.blended(target, high)
    }

    /// White or dark ink, whichever reads better on top of this colour.
    pub fn contrasting_foreground(self) -> Self {
        const DARK: ThemeColor = ThemeColor::rgb(0.08, 0.08, 0.10);
        if Self::WHITE.contrast_ratio(self) >= DARK.contrast_ratio(self) {
            Self::WHITE
        } else {
            DARK
        }
    }

    /// `#RRGGBB` when opaque, `rgba(r,g,b,a)` when translucent. Built from numbers only, so no theme can put CSS or
    /// script of its own into a page.
    pub fn css(self) -> String {
        if self.a >= 0.999 {
            return self.hex();
        }
        let [r, g, b] = self.bytes();
        format!("rgba({r},{g},{b},{})", three_digits(self.a.max(0.0)))
    }

    /// `#RRGGBB`, whatever the opacity: how a picked colour is saved.
    pub fn hex(self) -> String {
        let [r, g, b] = self.bytes();
        format!("#{r:02X}{g:02X}{b:02X}")
    }

    fn bytes(self) -> [u8; 3] {
        [self.r, self.g, self.b].map(|part| (part.clamp(0.0, 1.0) * 255.0).round() as u8)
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
    fn a_drawn_colour_is_the_one_written() {
        let drawn = ThemeColor::rgb(92.0 / 255.0, 133.0 / 255.0, 1.0).color();
        assert_eq!(drawn.hex(), Color::srgb_u8(92, 133, 255).hex());
        assert_eq!(ThemeColor::WHITE.with_alpha(0.5).faded(0.5).a, 0.25);
    }
}
