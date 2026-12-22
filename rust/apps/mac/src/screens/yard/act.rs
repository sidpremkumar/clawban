//! What a press in the yard does.

use clawban_domain::board::link::DeepLink;
use clawban_domain::ids::{BoardId, CardId, MissionId};
use clawban_domain::mission::mates::MateStart;
use clawban_domain::mission::strings::planning::board_canvas_request;
use clawban_domain::yard::{Section, Step};
use clawban_engine::command::{MissionCommand, PanelEdit, UiCommand};
use clawban_engine::engine::Engine;
use rune::Tx;

use super::Yard;
use crate::shell::command::Command;
use crate::shell::route::Route;
use crate::shell::state::AppState;

/// Opens the yard of the board on show, or closes it.
pub fn take(app: &mut AppState, command: &Command, tx: &mut Tx) -> bool {
    if *command != Command::ToggleShippingYard {
        return false;
    }
    if let Some(board) = app.yard_board() {
        let is_open = app.main_route() == Some(Route::Yard);
        app.yard_edit(board, PanelEdit::ShippingYard(!is_open), tx);
    }
    true
}

impl AppState {
    /// The board on show, when it has a captain to give the window to.
    pub fn yard_board(&self) -> Option<BoardId> {
        let is_shown = matches!(
            self.main_route()?,
            Route::Board | Route::PrReview | Route::Yard
        );
        let view = self.view()?;
        let board = self.board(&view)?;
        (is_shown && board.captain.is_some()).then_some(board.id)
    }

    fn yard_edit(&mut self, board: BoardId, edit: PanelEdit, tx: &mut Tx) {
        self.apply(UiCommand::Panel { board, edit }, tx);
    }

    /// Back to the board.
    pub(super) fn close_yard(&mut self, board: BoardId, tx: &mut Tx) {
        self.yard_edit(board, PanelEdit::ShippingYard(false), tx);
    }

    pub(super) fn is_toggled(&self, section: Section) -> bool {
        let yard = self.screens.get::<Yard>();
        yard.is_some_and(|yard| yard.toggled.contains(&section))
    }

    pub(super) fn toggle_section(&mut self, section: Section) {
        if let Some(yard) = self.screens.get_mut::<Yard>()
            && !yard.toggled.remove(&section)
        {
            yard.toggled.insert(section);
        }
    }

    /// Shows a mission's chat, or the board's own. The mission becomes the live one.
    pub(super) fn show_chat(&mut self, board: BoardId, mission: Option<MissionId>, tx: &mut Tx) {
        // One that couldn't start is left alone for a while, and one on its way isn't started twice.
        let desk = self.engine().and_then(Engine::services);
        let mate = desk
            .zip(mission)
            .map_or(MateStart::NotTried, |(desk, mission)| {
                desk.errands.mate_start(mission)
            });
        self.apply(
            MissionCommand::Switch {
                board,
                mission,
                mate,
            },
            tx,
        );
    }

    pub(super) fn show_agent(&mut self, card: CardId, tx: &mut Tx) {
        self.apply(UiCommand::OpenAgentChat(card), tx);
    }

    pub(super) fn show_crew(&mut self, board: BoardId, tx: &mut Tx) {
        self.yard_edit(board, PanelEdit::ShowCrew(true), tx);
    }

    pub(super) fn hide_board_canvas(&mut self, board: BoardId, is_hidden: bool, tx: &mut Tx) {
        self.yard_edit(board, PanelEdit::HideBoardCanvas(is_hidden), tx);
    }

    /// Opens what a step is about: the chat where it is answered, or the board's inbox.
    pub(super) fn take_step(&mut self, board: BoardId, step: &Step, tx: &mut Tx) {
        match step {
            Step::Answer { mission_id, .. } | Step::Approve { mission_id, .. } => {
                self.show_chat(board, Some(*mission_id), tx);
            }
            Step::Card { card_id, .. } => self.show_agent(*card_id, tx),
            Step::Inbox { .. } => {
                // The inbox is docked beside the board.
                self.close_yard(board, tx);
                self.run(Command::OpenLink(DeepLink::Inbox(board)), tx);
            }
        }
    }

    /// Asks the captain for the board's canvas, or to bring it up to date.
    pub(super) fn ask_for_canvas(&mut self, is_there: bool, tx: &mut Tx) {
        let what = if is_there {
            "ask the captain to bring the board's canvas up to date"
        } else {
            "ask the captain to draw the board's canvas"
        };
        let view = self.view();
        let board = view.as_ref().and_then(|view| self.board(view));
        let Some((view, board)) = view.as_ref().zip(board) else {
            return;
        };
        let Some(captain) = &board.captain else {
            self.warn("This board has no captain yet.", tx);
            return;
        };
        let facts = view.facts(board, self.seen());
        let request = board_canvas_request(board.with(&facts), is_there);
        self.tell_coordinator(&captain.thread, request, what.to_owned(), |_, _| {}, tx);
    }
}
