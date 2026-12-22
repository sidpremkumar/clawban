//! Follows T3 Code's theme. What it looks like is the kit's to work out.

use std::sync::{Arc, Mutex, PoisonError};

use clawban_integrations::theme_sync::{self, Paths, T3Theme, Watch};
use clawban_store::settings::SYNC_THEME;

use crate::engine::Engine;
use crate::events::Change;

/// Reads the theme again when its files changed, for as long as the user has Clawban follow it.
pub struct Follower {
    engine: Engine,
    source: Option<(Paths, Mutex<Watch>)>,
    theme: Mutex<Option<Arc<T3Theme>>>,
}

impl Follower {
    /// Without `paths` there is nothing to follow.
    pub fn new(engine: Engine, paths: Option<Paths>) -> Self {
        Self {
            engine,
            source: paths.map(|paths| (paths.clone(), Mutex::new(Watch::new(paths)))),
            theme: Mutex::default(),
        }
    }

    /// The theme as it was read last. `None` when there is no sign of T3 Code.
    pub fn theme(&self) -> Option<Arc<T3Theme>> {
        let theme = self.theme.lock().unwrap_or_else(PoisonError::into_inner);
        theme.clone()
    }

    /// Looks whether the files changed, and if so reads a copy of them. Says [`Change::ThemeChanged`] when the theme is
    /// another one.
    pub fn look(&self) {
        let Some((paths, watch)) = &self.source else {
            return;
        };
        if self.engine.settings().appearance.theme != SYNC_THEME {
            return;
        }
        let mut watch = watch.lock().unwrap_or_else(PoisonError::into_inner);
        if !watch.has_changed() {
            return;
        }
        let read = theme_sync::read(paths).map(Arc::new);
        let mut theme = self.theme.lock().unwrap_or_else(PoisonError::into_inner);
        if *theme != read {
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
        assert_eq!(look(), (None, 0));
        pick("iris");
        assert_eq!(look(), (Some("iris".to_owned()), 1));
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
    }
}
