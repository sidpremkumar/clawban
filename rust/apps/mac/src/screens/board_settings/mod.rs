//! Board settings. A stub: S21 builds it, in this folder.

use rune::{Cx, El};

use super::Screen;
use super::stub::stub;
use crate::shell::route::Route;
use crate::shell::state::AppState;

pub const SCREEN: Screen = Screen::new(
    Route::BoardSettings,
    ("board_settings", "Board settings"),
    view,
);

fn view(app: &AppState, _: &mut Cx<AppState>) -> El {
    stub(app, Route::BoardSettings, "S21")
}
