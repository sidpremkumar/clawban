//! The Shipping Yard. A stub: S20 builds it, in this folder.

use rune::{Cx, El};

use super::Screen;
use super::stub::stub;
use crate::shell::route::Route;
use crate::shell::state::AppState;

pub const SCREEN: Screen = Screen::new(Route::Yard, ("yard", "The Shipping Yard"), view);

fn view(app: &AppState, _: &mut Cx<AppState>) -> El {
    stub(app, Route::Yard, "S20")
}
