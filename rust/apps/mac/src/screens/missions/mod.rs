//! Missions. A stub: S19 builds it, in this folder.

use rune::{Cx, El};

use super::Screen;
use super::stub::stub;
use crate::shell::route::Route;
use crate::shell::state::AppState;

pub const SCREEN: Screen = Screen::new(Route::Missions, ("missions", "Missions"), view);

fn view(app: &AppState, _: &mut Cx<AppState>) -> El {
    stub(app, Route::Missions, "S19")
}
