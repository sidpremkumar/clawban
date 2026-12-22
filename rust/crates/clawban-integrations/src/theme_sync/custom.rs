//! Themes the user made in T3 Code, as they are written in its files.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use serde::Deserialize;
use serde::de::IgnoredAny;

/// Colours by T3 Code's names for them, as CSS.
pub type Colors = BTreeMap<String, String>;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Appearance {
    Light,
    #[default]
    Dark,
}

/// A theme with colours for light, dark or both.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CustomTheme {
    pub id: String,
    pub name: String,
    pub appearance: Appearance,
    pub light: Option<Colors>,
    pub dark: Option<Colors>,
}

/// A value of the kind that is wanted, or something else, which counts as absent.
#[derive(Deserialize)]
#[serde(untagged)]
enum Maybe<T> {
    Is(T),
    Not(IgnoredAny),
}

impl<T> Default for Maybe<T> {
    fn default() -> Self {
        Self::Not(IgnoredAny)
    }
}

impl<T> Maybe<T> {
    fn get(self) -> Option<T> {
        match self {
            Self::Is(value) => Some(value),
            Self::Not(_) => None,
        }
    }
}

type RawColors = BTreeMap<String, Maybe<String>>;

#[derive(Deserialize)]
pub(super) struct RawTheme {
    #[serde(default)]
    id: Maybe<String>,
    #[serde(default)]
    name: Maybe<String>,
    #[serde(default)]
    label: Maybe<String>,
    #[serde(default)]
    appearance: Maybe<String>,
    #[serde(default)]
    colors: Maybe<RawColors>,
    #[serde(default)]
    variants: Maybe<RawVariants>,
}

#[derive(Default, Deserialize)]
struct RawVariants {
    #[serde(default)]
    light: Maybe<RawVariant>,
    #[serde(default)]
    dark: Maybe<RawVariant>,
}

/// The colours, either under `colors` or right here.
#[derive(Deserialize)]
struct RawVariant {
    #[serde(default)]
    colors: Maybe<RawColors>,
    #[serde(flatten)]
    here: RawColors,
}

fn trimmed(text: Maybe<String>) -> Option<String> {
    let text = text.get()?.trim().to_owned();
    (!text.is_empty()).then_some(text)
}

fn colors(raw: RawColors) -> Option<Colors> {
    let set = raw.into_iter().filter_map(|(name, color)| {
        let color = color.get().filter(|c| !c.trim().is_empty())?;
        Some((name, color))
    });
    let colors: Colors = set.collect();
    (!colors.is_empty()).then_some(colors)
}

fn variant(raw: Maybe<RawVariant>) -> Option<Colors> {
    let raw = raw.get()?;
    colors(raw.colors.get().unwrap_or(raw.here))
}

impl RawTheme {
    /// The theme, unless it names no colours. A theme in a file of its own has the file's name as `id`.
    fn into_theme(self, id: Option<String>) -> Option<CustomTheme> {
        let id = id.or_else(|| trimmed(self.id))?;
        let is_light =
            trimmed(self.appearance).is_some_and(|text| text.eq_ignore_ascii_case("light"));
        let (mut light, mut dark) = match self.colors.get().and_then(colors) {
            base if is_light => (base, None),
            base => (None, base),
        };
        let variants = self.variants.get().unwrap_or_default();
        light = variant(variants.light).or(light);
        dark = variant(variants.dark).or(dark);
        (light.is_some() || dark.is_some()).then(|| CustomTheme {
            name: trimmed(self.name)
                .or_else(|| trimmed(self.label))
                .unwrap_or_else(|| id.clone()),
            id,
            appearance: if is_light {
                Appearance::Light
            } else {
                Appearance::Dark
            },
            light,
            dark,
        })
    }
}

/// The themes in the user's theme folder, one file each.
pub(super) fn in_folder(folder: &Path) -> Vec<CustomTheme> {
    let files = fs::read_dir(folder).into_iter().flatten().flatten();
    let theme = |file: fs::DirEntry| {
        let name = file.file_name().into_string().ok()?;
        let id = name.strip_suffix(".json").filter(|id| !id.is_empty())?;
        let raw: RawTheme = serde_json::from_slice(&fs::read(file.path()).ok()?).ok()?;
        raw.into_theme(Some(id.to_owned()))
    };
    files.filter_map(theme).collect()
}

/// The themes in Local Storage: a JSON list.
pub(super) fn in_list(json: &str) -> Vec<CustomTheme> {
    let raw: Vec<Maybe<RawTheme>> = serde_json::from_str(json).unwrap_or_default();
    raw.into_iter()
        .filter_map(|theme| theme.get()?.into_theme(None))
        .collect()
}
