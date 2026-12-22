//! What stands in for a screen until its stage builds it.

use clawban_kit::ui::EmptyState;
use rune::El;

use super::at;
use crate::shell::route::{Area, Route};
use crate::shell::state::AppState;
use crate::shell::views;

pub fn stub(app: &AppState, route: Route, stage: &str) -> El {
    let screen = at(route);
    let body = format!("Stage {stage} of the Rune port builds this screen.");
    let empty = EmptyState::new(views::icon("hammer"), screen.title).body(body);
    let empty = if route.area() == Area::Sheet {
        empty.action(views::close_sheet())
    } else {
        empty
    };
    let built = empty.build(&app.theme());
    rune::col().key(screen.id).w_full().h_full().child(built)
}
