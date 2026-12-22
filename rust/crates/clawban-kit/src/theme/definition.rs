//! A theme with its light and dark colours, before it is resolved to a palette.

use std::borrow::Cow;
use std::collections::BTreeMap;

use super::{Appearance, DEFAULT_ID, Palette, built_in};

/// Colour roles (`canvas`, `accent`, …) to CSS colours, as a theme file has them.
pub type ThemeColors = BTreeMap<Cow<'static, str>, Cow<'static, str>>;

/// A theme: one of T3 Code's own, or one someone made. Reading them from disk is the caller's job.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThemeDefinition {
    pub id: Cow<'static, str>,
    pub name: Cow<'static, str>,
    /// Used when the wanted appearance has no colours.
    pub default_appearance: Appearance,
    pub light: Option<ThemeColors>,
    pub dark: Option<ThemeColors>,
    pub is_custom: bool,
}

/// A built-in theme as `built_in.rs` writes it.
pub(super) struct BuiltIn {
    pub id: &'static str,
    pub name: &'static str,
    pub light: &'static [(&'static str, &'static str)],
    pub dark: &'static [(&'static str, &'static str)],
}

impl From<&BuiltIn> for ThemeDefinition {
    fn from(theme: &BuiltIn) -> Self {
        let colors = |pairs: &[(&'static str, &'static str)]| {
            let pairs = pairs.iter().map(|&(role, css)| (role.into(), css.into()));
            Some(pairs.collect())
        };
        Self {
            id: theme.id.into(),
            name: theme.name.into(),
            default_appearance: Appearance::Dark,
            light: colors(theme.light),
            dark: colors(theme.dark),
            is_custom: false,
        }
    }
}

impl ThemeDefinition {
    /// T3 Code's built-in themes, in the order a picker shows them.
    pub fn built_in() -> Vec<Self> {
        built_in::ALL.iter().map(Self::from).collect()
    }

    /// The built-in theme with this id, old ids included.
    pub fn find(id: &str) -> Option<Self> {
        let id = normalize_id(id);
        built_in::ALL
            .iter()
            .find(|theme| theme.id == id)
            .map(Self::from)
    }

    pub fn colors(&self, appearance: Appearance) -> Option<&ThemeColors> {
        match appearance {
            Appearance::Light => self.light.as_ref(),
            Appearance::Dark => self.dark.as_ref(),
        }
    }

    pub fn supports(&self, appearance: Appearance) -> bool {
        self.colors(appearance).is_some()
    }

    /// `preferred` if the theme has colours for it, else its own default.
    pub fn resolved_appearance(&self, preferred: Appearance) -> Appearance {
        if self.supports(preferred) {
            preferred
        } else {
            self.default_appearance
        }
    }

    pub fn palette(&self, preferred: Appearance) -> Palette {
        let appearance = self.resolved_appearance(preferred);
        let colors = self.colors(appearance);
        Palette::from_t3_colors(self.id.clone(), self.name.clone(), appearance, |role| {
            colors?.get(role).map(AsRef::as_ref)
        })
    }
}

/// Maps the ids T3 Code used before, and the names it gives its default theme, to today's ids.
pub fn normalize_id(id: &str) -> &str {
    match id.trim() {
        "" | "system" | "light" | "dark" | "t3-code" => DEFAULT_ID,
        "t3-chat-dark" => "t3-chat",
        "t3-grove" => "grove",
        "t3-ocean" => "ocean",
        "t3-ember" => "ember",
        "t3-iris" => "iris",
        id => id,
    }
}
