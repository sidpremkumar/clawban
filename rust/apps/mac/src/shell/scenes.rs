//! States of the window for `--scene` and goldens, and the way to any screen by its route.

use clawban_domain::board::Board;
use clawban_domain::board::review::ReviewPreset;
use clawban_domain::ids::BoardId;
use clawban_engine::command::{BoardCommand, PanelEdit, UiCommand};
use clawban_store::settings::ui_state::PanelTab;
use clawban_store::workspace::file::LoadError;

use super::dialogs::Dialog;
use super::integrations;
use super::route::{About, Area, Over, Route, Sheet};
use super::state::{AppState, Phase};
use crate::screens::Scene;
use crate::screens::settings::fixtures;
use crate::startup::StartupError;

macro_rules! scenes {
    ($($name:literal => $route:ident),+ $(,)?) => {
        pub const ALL: &[Scene] = &[
            ("shell", |_| {}),
            ("first-launch", first_launch),
            ("importing", |app| {
                app.integrations.clear();
                app.phase = Phase::Importing;
            }),
            ("store-error", store_error),
            ("took-over", took_over),
            ("sidebar/suggested", |app| {
                app.sidebar.sample_projects = fixtures::my_projects();
            }),
            ("sidebar/integrations", integrations::scenes::all),
            ("sidebar/rex-offer", integrations::scenes::rex_offer),
            $(($name, |app| app.show_route(Route::$route))),+
        ];
    };
}

scenes! {
    "board" => Board,
    "card" => Card,
    "captain" => Captain,
    "inbox" => Inbox,
    "missions" => Missions,
    "canvases" => Canvases,
    "bridge" => Bridge,
    "yard" => Yard,
    "search" => Search,
    "quick_task" => QuickTask,
    "prs" => Prs,
    "pr_review" => PrReview,
    "import" => Import,
    "board_settings" => BoardSettings,
    "settings" => Settings,
    "tour" => Tour,
    "diagnostics" => Diagnostics,
}

fn first_launch(app: &mut AppState) {
    app.integrations.clear();
    app.phase = Phase::FirstLaunch {
        locked: None,
        refused: None,
    };
}

/// A file from a newer Clawban, which this one leaves alone.
fn store_error(app: &mut AppState) {
    app.integrations.clear();
    let newer = LoadError::Newer { found: 99 };
    app.phase = Phase::Failed(StartupError::Boards(newer.into()));
}

/// The first start on the Swift app's boards is done.
fn took_over(app: &mut AppState) {
    let words = "2 boards, 31 cards and 1 mission came across, with 12 settings you had changed.\n\n\
                 Your old data wasn't changed, and there is a backup of it with a note on how to go back. Help → Show \
                 Backup from Before This Version finds it again.";
    app.dialog = Some(Dialog::TookOver(words.to_owned()));
}

impl AppState {
    /// Puts a screen on show, on a board that has it.
    pub fn show_route(&mut self, route: Route) {
        self.sheet = None;
        self.card = None;
        self.over = match route {
            Route::Bridge => Over::Bridge,
            Route::Prs => Over::PullRequests,
            Route::Diagnostics => Over::Diagnostics,
            _ => Over::Nothing,
        };
        if route.area() == Area::Sheet {
            let about = About::Nothing;
            self.sheet = Some(Sheet { route, about });
            return;
        }
        if route == Route::PrReview {
            self.have_a_review_board();
        }
        let Some(view) = self.view() else { return };
        let boards = view.boards();
        let first = |fits: &dyn Fn(&Board) -> bool| boards.iter().find(|b| fits(b)).map(|b| b.id);
        let plain = first(&|b| b.review.is_none());
        let board = match route {
            Route::PrReview => first(&|b| b.review.is_some()),
            Route::Missions => first(&|b| !view.missions_on(b.id).is_empty()),
            Route::Yard => first(&|b| b.captain.is_some()),
            _ => None,
        };
        let Some(board) = board.or(plain) else { return };
        self.selected = Some(board);
        self.show_panel(route, board);
        if route == Route::Card {
            self.card = view.cards_on(board).next().map(|card| card.id);
        }
    }

    /// The demo has none of its own.
    fn have_a_review_board(&self) {
        let Some(view) = self.view() else { return };
        if !view.boards().iter().any(|board| board.review.is_some()) {
            self.quietly(BoardCommand::AddReviewBoard(ReviewPreset::NeedsReview));
        }
    }

    fn show_panel(&self, route: Route, board: BoardId) {
        let mission = self
            .view()
            .and_then(|view| Some(view.missions_on(board).first()?.id));
        let edits = match route {
            Route::Captain => vec![PanelEdit::Select(None), PanelEdit::OpenOn(PanelTab::Chat)],
            Route::Missions => vec![
                PanelEdit::Select(mission),
                PanelEdit::OpenOn(PanelTab::Chat),
            ],
            Route::Inbox => vec![PanelEdit::OpenOn(PanelTab::Inbox)],
            Route::Canvases => vec![PanelEdit::OpenOn(PanelTab::Canvas)],
            Route::Yard => vec![PanelEdit::ShippingYard(true)],
            _ => vec![PanelEdit::Open(false), PanelEdit::ShippingYard(false)],
        };
        for edit in edits {
            self.quietly(UiCommand::Panel { board, edit });
        }
    }
}
