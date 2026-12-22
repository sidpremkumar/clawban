//! Follows the theme picked in T3 Code: reads what it is, and says when that may have changed.
//!
//! T3 Code keeps it in three places: the desktop app's Local Storage, the server's settings, and a folder of themes the
//! user made. This only reads, and gives names and colours as they are written; working out a palette is the kit's job.
//! `local_storage` says how the desktop app's database is read without getting in its way.

mod bytes;
pub mod custom;
mod leveldb;
pub mod local_storage;
mod snappy;
mod watch;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;

pub use custom::{Appearance, Colors, CustomTheme};
use local_storage::Values;
pub use watch::Watch;

/// Whose Local Storage it is: the desktop app's own.
const ORIGIN: &str = "t3code://app";
const THEME: &str = "t3code:theme";

/// Where T3 Code keeps what is read here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Paths {
    /// The desktop app's Local Storage databases. The first that has anything counts.
    pub databases: Vec<PathBuf>,
    pub settings: PathBuf,
    /// The folder of themes the user made.
    pub themes: PathBuf,
    pub environment_id: PathBuf,
}

impl Paths {
    /// Where they are for the user whose home folder this is.
    pub fn in_home(home: &Path) -> Self {
        let support = home.join("Library/Application Support");
        let userdata = home.join(".t3/userdata");
        let database = |app: &str| support.join(app).join("Local Storage/leveldb");
        Self {
            databases: vec![database("t3code-v2"), database("t3code")],
            settings: userdata.join("settings.json"),
            themes: userdata.join("themes"),
            environment_id: userdata.join("environment-id"),
        }
    }
}

/// Light, dark, or whichever macOS shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    System,
    Light,
    Dark,
}

impl Mode {
    fn parse(text: &str) -> Option<Self> {
        match text {
            "system" => Some(Self::System),
            "light" => Some(Self::Light),
            "dark" => Some(Self::Dark),
            _ => None,
        }
    }
}

/// What T3 Code's theme is set to.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct T3Theme {
    /// The theme's id. `None` when none was picked, which is T3 Code's own.
    pub id: Option<String>,
    pub mode: Mode,
    /// The theme to use instead when it is light, if the user picked one for each.
    pub light: Option<String>,
    pub dark: Option<String>,
    /// Themes the user made, by name.
    pub custom: Vec<CustomTheme>,
}

/// The parts of the server's settings that say what new windows look like.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Defaults {
    default_theme: String,
    default_theme_set_at: String,
    default_appearance: String,
    default_appearance_set_at: String,
}

impl Defaults {
    fn read(path: &Path) -> Self {
        let read: Option<Self> = fs::read(path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok());
        let mut read = read.unwrap_or_default();
        for text in [
            &mut read.default_theme,
            &mut read.default_theme_set_at,
            &mut read.default_appearance,
            &mut read.default_appearance_set_at,
        ] {
            *text = text.trim().to_owned();
        }
        read
    }

    /// How the desktop app notes that it has taken this default over.
    fn generation(&self) -> String {
        if self.default_theme_set_at.is_empty() {
            self.default_theme.clone()
        } else {
            format!("{}@{}", self.default_theme, self.default_theme_set_at)
        }
    }

    /// The server's theme counts until the desktop app has taken it over: from then on the user's own pick there does.
    fn is_newer_than(&self, stored: &Values, environment: Option<&str>) -> bool {
        if self.default_theme.is_empty() && self.default_theme_set_at.is_empty() {
            return false;
        }
        let is_taken_over = environment.is_none_or(|id| {
            let applied = stored.get(&format!("t3code:default-theme-applied:v2:{id}"));
            applied.is_some_and(|a| *a == self.generation())
        });
        !stored.contains_key(THEME) || !is_taken_over
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Halves {
    light: Option<String>,
    dark: Option<String>,
}

impl Halves {
    fn parse(stored: Option<&String>) -> Self {
        let halves: Self = stored
            .and_then(|json| serde_json::from_str(json).ok())
            .unwrap_or_default();
        let set = |id: Option<String>| id.filter(|id| !id.is_empty());
        Self {
            light: set(halves.light),
            dark: set(halves.dark),
        }
    }
}

/// Reads T3 Code's theme. `None` when there is no sign of T3 Code. A place that can't be read counts as empty: the
/// theme is only looks, and the next change reads it again.
pub fn read(paths: &Paths) -> Option<T3Theme> {
    let stored = paths
        .databases
        .iter()
        .filter_map(|folder| local_storage::read(folder, ORIGIN, THEME).ok())
        .find(|values| !values.is_empty())
        .unwrap_or_default();
    let defaults = Defaults::read(&paths.settings);
    let environment = fs::read_to_string(&paths.environment_id).ok();
    let environment = environment.as_deref().map(str::trim);

    let mut custom: BTreeMap<String, CustomTheme> = custom::in_folder(&paths.themes)
        .into_iter()
        .map(|theme| (theme.id.clone(), theme))
        .collect();
    if let Some(list) = stored.get("t3code:themes:v1") {
        custom.extend(custom::in_list(list).into_iter().map(|t| (t.id.clone(), t)));
    }
    let mut custom: Vec<_> = custom.into_values().collect();
    custom.sort_by_key(|theme| theme.name.to_lowercase());

    let is_found = !stored.is_empty()
        || !defaults.default_theme.is_empty()
        || !defaults.default_appearance.is_empty()
        || !custom.is_empty();
    if !is_found {
        return None;
    }
    let from_server = defaults.is_newer_than(&stored, environment);
    let (id, halves) = if from_server {
        (Some(defaults.default_theme.clone()), Halves::default())
    } else {
        let halves = Halves::parse(stored.get("t3code:theme-halves:v1"));
        (stored.get(THEME).cloned(), halves)
    };
    Some(T3Theme {
        mode: mode(&stored, &defaults, from_server, id.as_deref()),
        id: id.filter(|id| !id.is_empty()),
        light: halves.light,
        dark: halves.dark,
        custom,
    })
}

fn mode(stored: &Values, defaults: &Defaults, from_server: bool, theme: Option<&str>) -> Mode {
    let server = Mode::parse(&defaults.default_appearance);
    // Older versions had no mode, only themes called "light" and "dark".
    let implied = theme.and_then(Mode::parse);
    if from_server
        && defaults.default_appearance_set_at >= defaults.default_theme_set_at
        && let Some(server) = server
    {
        return server;
    }
    let picked = stored.get("t3code:theme-appearance-mode");
    if let Some(picked) = picked.and_then(|mode| Mode::parse(mode)) {
        return picked;
    }
    match stored.get("t3code:theme-follow-system").map(String::as_str) {
        Some("true") => Mode::System,
        Some(_) => implied.unwrap_or(Mode::Dark),
        None => server.or(implied).unwrap_or_default(),
    }
}

#[cfg(test)]
mod tests;
