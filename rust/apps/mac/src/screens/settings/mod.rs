//! Settings. S21's second part builds the sections; the rows they share with the other sheets are here.

pub mod fixtures;
pub mod form;
pub mod label_picker;
pub mod outside;
pub mod repos;
#[cfg(test)]
pub mod testing;

use rune::{Cx, El};

use super::Screen;
use super::stub::stub;
use crate::shell::route::Route;
use crate::shell::state::AppState;

pub const SCREEN: Screen = Screen {
    init: |states| states.insert(form::OpenMenu::default()),
    ..Screen::new(Route::Settings, ("settings", "Settings"), view)
};

fn view(app: &AppState, _: &mut Cx<AppState>) -> El {
    stub(app, Route::Settings, "S21")
}
