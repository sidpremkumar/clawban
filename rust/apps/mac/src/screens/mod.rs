//! Every screen of the app, one folder each. `README.md` says how a screen is built.

pub mod board;
pub mod board_settings;
pub mod bridge;
pub mod canvases;
pub mod captain;
pub mod card;
pub mod diagnostics;
pub mod import;
pub mod inbox;
pub mod missions;
#[cfg(test)]
mod native_tests;
#[cfg(test)]
mod pace_tests;
pub mod pr_review;
pub mod prs;
pub mod quick_task;
#[cfg(test)]
mod reach_tests;
#[cfg(test)]
mod ring_tests;
pub mod search;
pub mod settings;
pub mod tour;
pub mod yard;

use std::any::{Any, TypeId};
use std::collections::HashMap;

use clawban_engine::events::Change;
use clawban_kit::theme::Theme;
use rune::{Cx, El, Tx};

use crate::shell::command::Command;
use crate::shell::route::Route;
use crate::shell::state::AppState;

/// A named state of the window, for `--scene` and goldens.
pub type Scene = (&'static str, fn(&mut AppState));

/// A screen's items in the window's toolbar, for the width there is for them.
pub type Tools = fn(&AppState, &Theme, f32) -> Vec<El>;

/// One screen. Its folder's `mod.rs` defines it as `SCREEN`.
pub struct Screen {
    pub route: Route,
    /// The folder's name, which is also the name of its goldens folder and of its first scene.
    #[cfg_attr(not(test), expect(dead_code, reason = "only the tests look it up"))]
    pub id: &'static str,
    pub title: &'static str,
    /// Adds the screen's own state, if it has any: `|states| states.insert(MyState::default())`.
    pub init: fn(&mut ScreenStates),
    pub view: fn(&AppState, &mut Cx<AppState>) -> El,
    /// Hears each change of the engine's data, whether the screen is on show or not. The view asks the engine for what it
    /// shows, so this is only for what the screen keeps itself.
    pub on_change: fn(&mut AppState, &Change, &mut Tx),
    /// Takes a command the shell doesn't answer; `false` passes it on.
    pub on_command: fn(&mut AppState, &Command, &mut Tx) -> bool,
    /// As a panel beside the board it draws its whole bar, with the title and the close button.
    pub draws_own_bar: bool,
    /// Runs after a wake that was asked for with `tx.wake_at`, with the time on `tx.clock()`: moves on what the screen times
    /// itself, and says whether anything changed.
    pub poll: fn(&mut AppState, f64, &mut Tx) -> bool,
    /// Whether something is typed or attached in it that would be lost if the app ended now.
    pub has_draft: fn(&AppState) -> bool,
    /// Whether it shows something modal: what is drawn with `.modal(…)`, with the same conditions. Asked only while the
    /// screen is on show.
    pub has_modal: fn(&AppState) -> bool,
    /// More states worth a snapshot.
    pub scenes: &'static [Scene],
    /// What it puts in the window's toolbar while it fills the window, after the title. The number is how wide the
    /// toolbar is.
    pub toolbar: Option<Tools>,
    /// How wide and tall it is, in points, where it is a sheet.
    pub size: (f32, f32),
}

impl Screen {
    /// A screen that keeps nothing and answers nothing.
    pub const fn new(
        route: Route,
        (id, title): (&'static str, &'static str),
        view: fn(&AppState, &mut Cx<AppState>) -> El,
    ) -> Self {
        Self {
            route,
            id,
            title,
            init: |_| {},
            view,
            on_change: |_, _, _| {},
            on_command: |_, _, _| false,
            draws_own_bar: false,
            poll: |_, _, _| false,
            has_draft: |_| false,
            has_modal: |_| false,
            scenes: &[],
            toolbar: None,
            size: (620.0, 480.0),
        }
    }
}

pub static ALL: [Screen; 21] = [
    board::SCREEN,
    board::link::SCREEN,
    card::SCREEN,
    card::labels::SCREEN,
    card::thread::SCREEN,
    card::ticket::SCREEN,
    captain::SCREEN,
    inbox::SCREEN,
    missions::SCREEN,
    canvases::SCREEN,
    bridge::SCREEN,
    yard::SCREEN,
    search::SCREEN,
    quick_task::SCREEN,
    prs::SCREEN,
    pr_review::SCREEN,
    import::SCREEN,
    board_settings::SCREEN,
    settings::SCREEN,
    tour::SCREEN,
    diagnostics::SCREEN,
];

/// The screen at `route`.
pub fn at(route: Route) -> &'static Screen {
    // A test checks that there is one for each.
    ALL.iter().find(|s| s.route == route).unwrap_or(&ALL[0])
}

/// Every scene of the app: the shell's, then each screen on its own, then what the screens add.
pub fn scenes() -> Vec<Scene> {
    let mut scenes = crate::shell::scenes::ALL.to_vec();
    scenes.extend(ALL.iter().flat_map(|screen| screen.scenes));
    scenes
}

/// Each screen's state, found by its type, so adding one touches no shared file.
#[derive(Default)]
pub struct ScreenStates(HashMap<TypeId, Box<dyn Any>>);

impl ScreenStates {
    pub fn new() -> Self {
        let mut states = Self::default();
        for screen in &ALL {
            (screen.init)(&mut states);
        }
        states
    }
}

impl ScreenStates {
    pub fn insert<T: 'static>(&mut self, state: T) {
        self.0.insert(TypeId::of::<T>(), Box::new(state));
    }

    /// The state the screen's `init` inserted, or `None` if it inserted none of this type.
    pub fn get<T: 'static>(&self) -> Option<&T> {
        self.0.get(&TypeId::of::<T>())?.downcast_ref()
    }

    pub fn get_mut<T: 'static>(&mut self) -> Option<&mut T> {
        self.0.get_mut(&TypeId::of::<T>())?.downcast_mut()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_route_has_one_screen_named_like_its_folder() {
        for route in Route::ALL {
            let screens = ALL.iter().filter(|s| s.route == route).count();
            assert_eq!(screens, 1, "{route:?}");
        }
        let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/screens");
        for screen in &ALL {
            assert!(
                source.join(screen.id).join("mod.rs").is_file(),
                "{}",
                screen.id
            );
        }
    }

    #[test]
    fn a_screens_state_is_found_by_its_type() {
        let mut states = ScreenStates::new();
        assert_eq!(states.get::<u8>(), None);
        states.insert(7_u8);
        *states.get_mut::<u8>().unwrap() += 1;
        assert_eq!(states.get::<u8>(), Some(&8));
    }
}
