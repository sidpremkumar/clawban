//! Missions: their tabs over the captain's chat, and the mission on show with its plan, decisions, build and checks.
//!
//! The captain's screen draws the chat; this draws what stands over it ([`over_chat`]). Both routes show the same panel.

mod act;
mod amendments;
mod approve;
pub mod asks;
mod build;
mod checks;
pub mod crew;
mod header;
mod overview;
mod parts;
mod plan_facts;
mod proposal;
mod review;
pub mod scenes;
mod stages;
mod state;
mod tabs;
mod tray;
pub mod workbench;

#[cfg(test)]
mod crew_tests;
#[cfg(test)]
mod goldens;
#[cfg(test)]
pub mod tests;

use clawban_domain::board::Board;
use clawban_domain::mission::Mission;
use clawban_engine::query::View;
use clawban_kit::theme::Theme;
use rune::{El, col};

use self::state::Missions;
use super::{Screen, captain};
use crate::shell::route::Route;
use crate::shell::state::AppState;

pub const SCREEN: Screen = Screen {
    init: |states| states.insert(Missions::default()),
    on_change: act::hear,
    poll: |app: &mut AppState, now, tx| {
        let claw = &mut app.missions_mut().bench.claw;
        let is_changed = claw.poll(now);
        claw.arm(tx);
        is_changed
    },
    has_draft: |app| {
        let Some(view) = app.view() else { return false };
        let is_there = |board| view.board(board).is_some();
        app.missions()
            .is_some_and(|missions| missions.has_draft(is_there))
    },
    has_modal: captain::has_modal,
    draws_own_bar: true,
    scenes: scenes::ALL,
    ..Screen::new(Route::Missions, ("missions", "Missions"), captain::view)
};

/// The message board under the tabs, in a panel `width` wide.
pub fn message_board(
    app: &AppState,
    theme: &Theme,
    (view, board): (&View, &Board),
    width: f32,
    layer: &mut Vec<El>,
) -> El {
    let in_yard = captain::subject::panel(app, board.id).shipping_yard;
    let tabs = (!in_yard).then(|| tabs::view(app, theme, (view, board), None));
    col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .children(tabs.flatten())
        .child(crew::view(app, theme, (view, board), width, layer))
}

/// The tabs, and what the mission or the board has to say, over a chat in a panel `height` tall. The Shipping Yard lists
/// the missions itself, so there are no tabs in it.
pub fn over_chat(
    app: &AppState,
    theme: &Theme,
    (view, board): (&View, &Board),
    mission: Option<&Mission>,
    height: f32,
    layer: &mut Vec<El>,
) -> Vec<El> {
    let in_yard = captain::subject::panel(app, board.id).shipping_yard;
    let tabs = (!in_yard).then(|| tabs::view(app, theme, (view, board), mission));
    let tray = tray::view(app, theme, (view, board), mission, height, layer);
    layer.extend(asks::view(app, theme));
    tabs.flatten().into_iter().chain(tray).collect()
}
