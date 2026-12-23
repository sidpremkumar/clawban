//! Follows T3 Code's theme. What it looks like is the kit's to work out.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use clawban_integrations::theme_sync::{self, Paths, T3Theme, Watch};
use clawban_store::settings::SYNC_THEME;

use crate::engine::Engine;
use crate::events::Change;

/// Reads the theme again when its files changed, for as long as Clawban shows it or one the user made there.
pub struct Follower {
    engine: Engine,
    source: Option<(Paths, Mutex<Watch>)>,
    theme: Mutex<Option<Arc<T3Theme>>>,
    has_looked: AtomicBool,
    /// The theme the user made in T3 Code and picked in Clawban, if they did. Kept while its file is being replaced.
    own: Mutex<Option<String>>,
}

impl Follower {
    /// Without `paths` there is nothing to follow.
    pub fn new(engine: Engine, paths: Option<Paths>) -> Self {
        Self {
            engine,
            source: paths.map(|paths| (paths.clone(), Mutex::new(Watch::new(paths)))),
            theme: Mutex::default(),
            has_looked: AtomicBool::new(false),
            own: Mutex::default(),
        }
    }

    /// The theme as it was read last. `None` when there is no sign of T3 Code.
    pub fn theme(&self) -> Option<Arc<T3Theme>> {
        let theme = self.theme.lock().unwrap_or_else(PoisonError::into_inner);
        theme.clone()
    }

    /// It looked, and there is no sign of T3 Code. Not so while it hasn't looked yet.
    pub fn is_missing(&self) -> bool {
        self.has_looked.load(Ordering::Acquire) && self.theme().is_none()
    }

    /// [`Self::refresh`], unless Clawban shows a theme of its own. The first time it reads either way, to know which
    /// themes the user made.
    pub fn look(&self) {
        if self.is_shown() {
            self.refresh();
        }
    }

    fn is_shown(&self) -> bool {
        let picked = &self.engine.settings().appearance.theme;
        let Some(theme) = self.theme().filter(|_| picked != SYNC_THEME) else {
            return true;
        };
        let mut own = self.own.lock().unwrap_or_else(PoisonError::into_inner);
        if theme.custom.iter().any(|made| made.id == *picked) {
            *own = Some(picked.clone());
        }
        own.as_ref() == Some(picked)
    }

    /// Looks whether the files changed, and if so reads a copy of them. Says [`Change::ThemeChanged`] when the theme is
    /// another one, and when the first look finds none.
    pub fn refresh(&self) {
        let Some((paths, watch)) = &self.source else {
            return;
        };
        let mut watch = watch.lock().unwrap_or_else(PoisonError::into_inner);
        if !watch.has_changed() {
            return;
        }
        let read = theme_sync::read(paths).map(Arc::new);
        let mut theme = self.theme.lock().unwrap_or_else(PoisonError::into_inner);
        let is_first = !self.has_looked.swap(true, Ordering::AcqRel);
        if *theme != read || (is_first && read.is_none()) {
            *theme = read;
            drop(theme);
            self.engine.announce(Change::ThemeChanged);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::command::SettingsCommand;
    use crate::events::Event;
    use crate::testing::Rig;

    const THEME_FILE: &str =
        r##"{"name":"NAME","appearance":"dark","colors":{"canvas":"#140d24"}}"##;

    #[test]
    fn a_theme_picked_in_t3_is_announced_once_while_it_is_followed() {
        let (rig, home) = (Rig::new(), tempfile::tempdir().unwrap());
        let paths = Paths::in_home(home.path());
        fs::create_dir_all(paths.settings.parent().unwrap()).unwrap();
        let pick = |id: &str| {
            let json = format!(r#"{{"defaultTheme":"{id}"}}"#);
            fs::write(&paths.settings, json).unwrap();
        };
        let follower = Follower::new(rig.engine.clone(), Some(paths.clone()));
        let look = || {
            rig.heard();
            follower.look();
            let id = follower.theme().and_then(|theme| theme.id.clone());
            let heard = rig.heard();
            assert!(
                heard
                    .iter()
                    .all(|e| *e == Event::Change(Change::ThemeChanged))
            );
            (id, heard.len())
        };
        assert!(!follower.is_missing(), "it hasn't looked");
        assert_eq!(look(), (None, 1));
        assert!(follower.is_missing());
        assert_eq!(look(), (None, 0));
        pick("iris");
        assert_eq!(look(), (Some("iris".to_owned()), 1));
        assert!(!follower.is_missing());
        assert_eq!(look(), (Some("iris".to_owned()), 0));

        let follow = |theme: &str| {
            let mut appearance = rig.engine.settings().appearance.clone();
            theme.clone_into(&mut appearance.theme);
            rig.run(SettingsCommand::Appearance(Box::new(appearance)));
        };
        follow("classic");
        pick("midnight");
        assert_eq!(look(), (Some("iris".to_owned()), 0));
        follow(SYNC_THEME);
        assert_eq!(look(), (Some("midnight".to_owned()), 1));
        follow("classic");
        pick("grove");
        follower.refresh();
        let read = follower.theme().and_then(|theme| theme.id.clone());
        assert_eq!(read.as_deref(), Some("grove"), "asked to, it reads");
    }

    #[test]
    fn a_theme_the_user_made_is_there_from_the_start_and_kept_up_to_date() {
        let (rig, home) = (Rig::new(), tempfile::tempdir().unwrap());
        let paths = Paths::in_home(home.path());
        fs::create_dir_all(&paths.themes).unwrap();
        let file = paths.themes.join("dusk.json");
        let make = |name: &str| fs::write(&file, THEME_FILE.replace("NAME", name)).unwrap();
        make("Dusk");
        let mut appearance = rig.engine.settings().appearance.clone();
        "dusk".clone_into(&mut appearance.theme);
        rig.run(SettingsCommand::Appearance(Box::new(appearance)));

        let follower = Follower::new(rig.engine.clone(), Some(paths.clone()));
        let names = || {
            follower.look();
            let theme = follower.theme();
            let custom = theme.iter().flat_map(|theme| &theme.custom);
            custom.map(|made| made.name.clone()).collect::<Vec<_>>()
        };
        assert_eq!(names(), ["Dusk"]);
        make("Late dusk");
        assert_eq!(names(), ["Late dusk"]);
        // An editor may take the file away before it writes the new one.
        fs::remove_file(&file).unwrap();
        assert_eq!(names(), Vec::<String>::new());
        make("Dusk again");
        assert_eq!(names(), ["Dusk again"]);
    }
}
