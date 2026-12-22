//! Colours: the kit's one [`Palette`], the themes it comes from, and [`Theme`], which every component is built with.
//!
//! - `color`: [`ThemeColor`], with blending and contrast.
//! - `css`: parsing the colours themes are written in.
//! - `palette`: every colour the app uses, by role, and the app's own dark theme.
//! - `derive`: a whole palette from the few colours a T3 Code theme names.
//! - `definition`, `built_in`: themes before they are resolved.
//! - `kit`: the same colours as a `rune_kit::Kit`, for the Rune components the kit builds on.

mod built_in;
mod color;
mod css;
mod definition;
mod derive;
mod kit;
mod palette;
#[cfg(test)]
mod tests;

pub use color::ThemeColor;
pub use definition::{ThemeColors, ThemeDefinition, normalize_id};
pub(crate) use kit::CLEAR;
pub use kit::Theme;
pub use palette::Palette;

/// T3 Code's own theme.
pub const DEFAULT_ID: &str = "t3-default";
/// Clawban's own theme, [`Palette::CLASSIC`].
pub const CLASSIC_ID: &str = "clawban-classic";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Appearance {
    Light,
    Dark,
}

impl Appearance {
    pub const ALL: [Self; 2] = [Self::Light, Self::Dark];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Light => "Light",
            Self::Dark => "Dark",
        }
    }
}

/// The appearance someone picked in Settings.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum AppearanceMode {
    #[default]
    System,
    Dark,
    Light,
}

impl AppearanceMode {
    pub const ALL: [Self; 3] = [Self::System, Self::Dark, Self::Light];

    pub const fn label(self) -> &'static str {
        match self {
            Self::System => "System",
            Self::Dark => "Dark",
            Self::Light => "Light",
        }
    }

    pub const fn resolve(self, system_dark: bool) -> Appearance {
        match self {
            Self::Dark => Appearance::Dark,
            Self::Light => Appearance::Light,
            Self::System if system_dark => Appearance::Dark,
            Self::System => Appearance::Light,
        }
    }
}
