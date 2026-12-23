//! What a board's captain panel shows, going by how it was left and by what is still there.

use clawban_domain::board::Board;
use clawban_domain::card::Card;
use clawban_domain::card::agent::CardAgent;
use clawban_domain::ids::{BoardId, CardId, MissionId};
use clawban_domain::mission::model::board_filter;
use clawban_store::settings::panel_width::Panel;
use clawban_store::settings::ui_state::{CaptainPanel, PanelTab, UiState};

use super::View;

/// What a board's docked captain panel shows, when it is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelPage {
    AgentChat(CardId),
    Captain,
    Mission,
    Inbox,
    Canvas,
}

/// Whether the panel shows the board's own captain chat, and not a mission's, an agent's or the message board.
pub fn captain_chat_shows(panel: &CaptainPanel) -> bool {
    let is_on_show = panel.open && panel.tab == PanelTab::Chat || panel.shipping_yard;
    is_on_show && panel.mission.is_none() && panel.agent_card.is_none() && !panel.crew_open
}

/// The panel's width on a board: what the user dragged it to there, else the width new boards get.
pub fn captain_width(ui: &UiState, board: BoardId) -> f64 {
    let own = ui.boards.captain_panels.get(&board).and_then(|p| p.width);
    match own {
        Some(width) => Panel::Captain.limits().clamp(width, None),
        None => ui.panels.width(Panel::Captain),
    }
}

/// Whether the captain takes the window instead of the board, which it only can once there is one.
pub fn shows_shipping_yard(ui: &UiState, board: &Board) -> bool {
    let panel = ui.boards.captain_panels.get(&board.id);
    board.captain.is_some() && panel.is_some_and(|p| p.shipping_yard)
}

/// The mission whose cards are the only ones the board shows.
pub fn mission_filter(ui: &UiState, view: &View, board: BoardId) -> Option<MissionId> {
    let panel = ui.boards.captain_panels.get(&board)?;
    let mission = board_filter(panel.filter_mission, view.missions_on(board));
    mission.map(|m| m.id)
}

impl View {
    /// The card whose agent's chat the panel shows. `None`, the captain, once the agent or the card is gone.
    pub fn agent_chat_card(&self, board: BoardId, panel: &CaptainPanel) -> Option<&Card> {
        let card = self.card(panel.agent_card?)?;
        let can_chat = card.agent.as_ref().is_some_and(CardAgent::can_chat);
        (card.board_id == board && !card.pending_archive && can_chat).then_some(card)
    }

    /// What a board's docked captain panel shows, when it is open.
    ///
    /// An active agent's chat stands over every tab and mission, so the header and the body agree even if remembered
    /// state still names another tab.
    pub fn panel_page(&self, board: BoardId, panel: &CaptainPanel) -> Option<PanelPage> {
        if !panel.open {
            return None;
        }
        if let Some(card) = self.agent_chat_card(board, panel) {
            return Some(PanelPage::AgentChat(card.id));
        }
        Some(match panel.tab {
            PanelTab::Chat | PanelTab::Minion if panel.mission.is_some() => PanelPage::Mission,
            PanelTab::Chat | PanelTab::Minion => PanelPage::Captain,
            PanelTab::Inbox => PanelPage::Inbox,
            PanelTab::Canvas => PanelPage::Canvas,
        })
    }
}
