//! Sizes: spacing, corner radii, the type scale on a Mac and on an iPhone, and the text zoom.
//!
//! Zoom changes the size text and icons are laid out at, never a drawing scale, so they stay sharp and clicks land
//! where things are drawn. Spacing stays put.

use rune::TextStyle;

/// Corner radii. Three, everywhere.
pub mod radius {
    /// Badges, pills, status chips and icon buttons.
    pub const SM: f32 = 4.0;
    /// Buttons, text fields and tabs.
    pub const MD: f32 = 6.0;
    /// Cards, panels, sheets and toasts.
    pub const LG: f32 = 8.0;
}

/// Gaps and padding.
pub mod space {
    pub const XS: f32 = 4.0;
    pub const SM: f32 = 6.0;
    pub const MD: f32 = 8.0;
    pub const LG: f32 = 12.0;
    pub const XL: f32 = 16.0;
}

/// What a piece of text is for. Five roles, no other sizes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TypeRole {
    /// Section and window titles.
    Title,
    /// Reading text and controls.
    Body,
    /// Secondary labels, tabs and button text.
    Meta,
    /// Ids, times, counts and other figures: monospaced, so they don't jump as they change.
    Mono,
    /// Compact badges and dense chips.
    Micro,
}

impl TypeRole {
    pub const ALL: [Self; 5] = [Self::Title, Self::Body, Self::Meta, Self::Mono, Self::Micro];

    /// Its size in points at actual size.
    pub const fn point_size(self, platform: Platform) -> f32 {
        match (platform, self) {
            (Platform::Mac, Self::Title) => 14.0,
            (Platform::Mac, Self::Body) => 12.5,
            (Platform::Mac, Self::Meta | Self::Mono) => 11.0,
            (Platform::Mac, Self::Micro) => 10.0,
            (Platform::IPhone, Self::Title) => 17.0,
            (Platform::IPhone, Self::Body) => 15.0,
            (Platform::IPhone, Self::Meta | Self::Mono) => 12.0,
            (Platform::IPhone, Self::Micro) => 11.0,
        }
    }

    pub const fn weight(self) -> f32 {
        match self {
            Self::Title | Self::Micro => SEMIBOLD,
            Self::Body => REGULAR,
            Self::Meta | Self::Mono => MEDIUM,
        }
    }

    pub const fn is_mono(self) -> bool {
        matches!(self, Self::Mono)
    }
}

pub const REGULAR: f32 = 400.0;
pub const MEDIUM: f32 = 500.0;
pub const SEMIBOLD: f32 = 600.0;
pub const BOLD: f32 = 700.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Platform {
    #[default]
    Mac,
    IPhone,
}

/// The text size someone set with ⌘+ and ⌘−: 0.7 to 1.8 in steps of 0.1.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub struct Zoom(f32);

impl Zoom {
    pub const ACTUAL: Self = Self(1.0);
    pub const MIN: Self = Self(0.7);
    pub const MAX: Self = Self(1.8);
    const STEP: f32 = 0.1;

    /// The nearest step within the limits. A size that isn't a number is actual size.
    pub fn new(size: f32) -> Self {
        if !size.is_finite() {
            return Self::ACTUAL;
        }
        Self(((size * 10.0).round() / 10.0).clamp(Self::MIN.0, Self::MAX.0))
    }

    #[must_use]
    pub fn zoomed_in(self) -> Self {
        Self::new(self.0 + Self::STEP)
    }

    #[must_use]
    pub fn zoomed_out(self) -> Self {
        Self::new(self.0 - Self::STEP)
    }

    pub const fn get(self) -> f32 {
        self.0
    }
}

impl Default for Zoom {
    fn default() -> Self {
        Self::ACTUAL
    }
}

/// The type scale and the sizes that follow the zoom.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Tokens {
    pub platform: Platform,
    pub zoom: Zoom,
}

impl Tokens {
    pub const MAC: Self = Self {
        platform: Platform::Mac,
        zoom: Zoom::ACTUAL,
    };
    pub const IPHONE: Self = Self {
        platform: Platform::IPhone,
        zoom: Zoom::ACTUAL,
    };

    #[must_use]
    pub const fn zoomed(self, zoom: Zoom) -> Self {
        Self { zoom, ..self }
    }

    /// A height or width that has to grow with the text in it.
    pub fn scaled(self, points: f32) -> f32 {
        points * self.zoom.0
    }

    /// The text style of a role.
    pub fn font(self, role: TypeRole) -> TextStyle {
        self.font_weight(role, role.weight())
    }

    pub fn font_weight(self, role: TypeRole, weight: f32) -> TextStyle {
        let style = self.sized(role.point_size(self.platform), weight);
        if role.is_mono() {
            tabular(style.mono())
        } else {
            style
        }
    }

    /// Text at a size of its own, in the few places no role fits (a card's title, an emoji).
    pub fn sized(self, points: f32, weight: f32) -> TextStyle {
        TextStyle::new(self.scaled(points), weight)
    }

    /// An icon beside text of this role: a little larger than the letters, as symbols are.
    pub fn icon_size(self, role: TypeRole) -> f32 {
        self.scaled(role.point_size(self.platform) * 1.15)
    }

    /// The least height and width of anything that is tapped: what a finger needs on an iPhone. A pointer needs no
    /// least size, so it is 0 on a Mac.
    pub const fn touch_target(self) -> f32 {
        match self.platform {
            Platform::Mac => 0.0,
            Platform::IPhone => 44.0,
        }
    }

    /// The side of an icon button.
    pub fn icon_button(self) -> f32 {
        self.scaled(24.0).max(self.touch_target())
    }

    /// The height a labelled button or a text field has at least.
    pub fn control_height(self) -> f32 {
        self.touch_target()
    }

    pub fn telemetry_strip(self) -> f32 {
        self.scaled(32.0)
    }

    pub fn workspace_header(self) -> f32 {
        self.scaled(36.0)
    }

    pub fn sheet_bar(self) -> f32 {
        self.scaled(44.0)
    }

    /// The integrations strip at the foot of the sidebar.
    pub fn footer_rail(self) -> f32 {
        self.scaled(28.0)
    }
}

/// Figures that all have the same width.
pub fn tabular(style: TextStyle) -> TextStyle {
    style.features("'tnum' 1")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn zoom(size: f32) -> Tokens {
        Tokens::MAC.zoomed(Zoom::new(size))
    }

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 0.001
    }

    #[test]
    fn radius_and_type_scale_tokens() {
        assert_eq!([radius::SM, radius::MD, radius::LG], [4.0, 6.0, 8.0]);
        let sizes = TypeRole::ALL.map(|role| role.point_size(Platform::Mac));
        assert_eq!(sizes, [14.0, 12.5, 11.0, 11.0, 10.0]);
        let mono = Tokens::MAC.font(TypeRole::Mono);
        assert_eq!(mono.family, rune::Family::Mono);
        assert_eq!(mono.features, "'tnum' 1");
        assert_eq!(Tokens::MAC.font(TypeRole::Meta).family, rune::Family::Sans);
    }

    #[test]
    fn iphone_text_is_never_smaller_than_the_macs() {
        for role in TypeRole::ALL {
            assert!(role.point_size(Platform::IPhone) > role.point_size(Platform::Mac));
        }
        assert_eq!(Tokens::IPHONE.icon_button(), 44.0);
        assert_eq!(Tokens::MAC.icon_button(), 24.0);
    }

    #[test]
    fn a_finger_has_its_44_points_at_every_zoom_and_a_pointer_no_least_size() {
        for size in [Zoom::MIN, Zoom::ACTUAL, Zoom::MAX] {
            let phone = Tokens::IPHONE.zoomed(size);
            assert_eq!([phone.touch_target(), phone.control_height()], [44.0; 2]);
            assert!(phone.icon_button() >= 44.0);
            let mac = Tokens::MAC.zoomed(size);
            assert_eq!([mac.touch_target(), mac.control_height()], [0.0; 2]);
            assert!(close(mac.icon_button(), 24.0 * size.get()));
        }
    }

    #[test]
    fn bar_heights_scale_with_the_zoom() {
        let bars = |tokens: Tokens| {
            [
                tokens.telemetry_strip(),
                tokens.workspace_header(),
                tokens.sheet_bar(),
            ]
        };
        assert_eq!(bars(Tokens::MAC), [32.0, 36.0, 44.0]);
        assert_eq!(bars(zoom(1.5)), [48.0, 54.0, 66.0]);
        // A broken or tiny scale never collapses a bar.
        assert_eq!(zoom(f32::NAN).workspace_header(), 36.0);
        assert!(close(zoom(0.1).sheet_bar(), 44.0 * Zoom::MIN.get()));
    }

    #[test]
    fn the_strip_and_the_footer_rail_scale_with_the_zoom() {
        assert!(close(zoom(1.2).telemetry_strip(), 38.4));
        assert_eq!(Tokens::MAC.footer_rail(), 28.0);
        assert_eq!(zoom(1.5).footer_rail(), 42.0);
    }

    #[test]
    fn zoom_steps_and_limits() {
        assert!(close(Zoom::ACTUAL.zoomed_in().get(), 1.1));
        assert!(close(Zoom::ACTUAL.zoomed_out().get(), 0.9));
        assert_eq!(Zoom::MAX.zoomed_in(), Zoom::MAX);
        assert_eq!(Zoom::MIN.zoomed_out(), Zoom::MIN);
        assert_eq!(Zoom::new(5.0), Zoom::MAX);
        assert_eq!(Zoom::new(0.0), Zoom::MIN);
        assert_eq!(Zoom::new(f32::NAN), Zoom::ACTUAL);
    }

    #[test]
    fn repeated_steps_dont_drift() {
        let up = (0..7).fold(Zoom::ACTUAL, |zoom, _| zoom.zoomed_in());
        assert!(close(up.get(), 1.7));
        let back = (0..7).fold(up, |zoom, _| zoom.zoomed_out());
        assert_eq!(back, Zoom::ACTUAL);
    }

    fn width(text: &str, style: TextStyle) -> f32 {
        rune::text::measure(text, &[], style, None).0
    }

    #[test]
    fn every_role_grows_with_the_zoom() {
        for role in TypeRole::ALL {
            let size =
                |tokens: Tokens| rune::text::measure("CLW-1042", &[], tokens.font(role), None);
            let (one, larger) = (size(Tokens::MAC), size(zoom(1.5)));
            assert!((larger.0 / one.0 - 1.5).abs() < 0.15, "{role:?} width");
            assert!((larger.1 / one.1 - 1.5).abs() < 0.2, "{role:?} height");
        }
    }

    #[test]
    fn a_weight_still_applies_when_zoomed() {
        let tokens = zoom(1.5);
        let plain = width("1111", tokens.font(TypeRole::Body));
        let heavy = width("1111", tokens.font_weight(TypeRole::Body, SEMIBOLD));
        assert!(heavy > plain);
    }
}
