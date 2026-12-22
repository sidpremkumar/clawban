//! How the user left the windows: widths, scroll positions, what is folded. Losing it costs nothing but comfort.

use std::collections::BTreeMap;

use clawban_domain::ids::{BoardId, CanvasId, CardId, LinearProjectId, MissionId};
use serde::{Deserialize, Serialize};

use super::panel_width::Panel;

/// The smallest and largest zoom.
const ZOOM: (f64, f64) = (0.7, 1.8);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct UiState {
    pub zoom: f64,
    pub panels: PanelWidths,
    pub collapsed: Collapsed,
    pub dismissed: Dismissed,
    pub bridge: BridgeState,
    pub boards: BoardStates,
}

impl Default for UiState {
    fn default() -> Self {
        Self {
            zoom: 1.0,
            panels: PanelWidths::default(),
            collapsed: Collapsed::default(),
            dismissed: Dismissed::default(),
            bridge: BridgeState::default(),
            boards: BoardStates::default(),
        }
    }
}

impl UiState {
    /// The zoom to use, whatever the file says.
    pub fn effective_zoom(&self) -> f64 {
        if self.zoom.is_finite() {
            self.zoom.clamp(ZOOM.0, ZOOM.1)
        } else {
            1.0
        }
    }
}

/// The width each kind of panel was dragged to; `None` until it is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PanelWidths {
    pub card: Option<f64>,
    /// For boards whose captain panel has no width of its own.
    pub captain: Option<f64>,
    pub sidebar: Option<f64>,
    pub review_chat: Option<f64>,
}

impl PanelWidths {
    /// The saved width, within the panel's limits; its ideal one when none was saved.
    pub fn width(&self, panel: Panel) -> f64 {
        let saved = match panel {
            Panel::Card => self.card,
            Panel::Captain => self.captain,
            Panel::Sidebar => self.sidebar,
        };
        let limits = panel.limits();
        saved.map_or(limits.ideal, |width| limits.clamp(width, None))
    }

    /// Saves a width, rounded and within the panel's limits.
    pub fn set_width(&mut self, panel: Panel, width: f64) {
        let width = Some(panel.limits().clamp(width, None).round());
        match panel {
            Panel::Card => self.card = width,
            Panel::Captain => self.captain = width,
            Panel::Sidebar => self.sidebar = width,
        }
    }
}

/// Sidebar sections that are folded.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Collapsed {
    pub suggested_captains: bool,
    pub completed_boards: bool,
    pub active_agents: bool,
}

impl Default for Collapsed {
    fn default() -> Self {
        Self {
            suggested_captains: false,
            completed_boards: true,
            active_agents: false,
        }
    }
}

/// What the user waved away.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Dismissed {
    pub rex_banner: bool,
    /// Linear projects not to suggest a captain for.
    pub suggested_captains: Vec<LinearProjectId>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct BridgeState {
    pub group_by_board: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct BoardStates {
    /// How far each board is scrolled sideways.
    pub scroll_x: BTreeMap<BoardId, f64>,
    pub captain_panels: BTreeMap<BoardId, CaptainPanel>,
}

/// The captain panel's tabs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PanelTab {
    #[default]
    Chat,
    Minion,
    Inbox,
    Canvas,
}

/// How one board's captain panel was left.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CaptainPanel {
    pub open: bool,
    pub tab: PanelTab,
    /// `None` until the user drags it.
    pub width: Option<f64>,
    /// The mission the chat shows; `None` is the board's chat.
    pub mission: Option<MissionId>,
    /// The board shows only this mission's cards.
    pub filter_mission: Option<MissionId>,
    /// The Shipping Yard: the captain takes the window instead of the board.
    pub shipping_yard: bool,
    pub mission_collapsed: bool,
    /// The canvas the Canvas tab opens on; `None` is the board's preferred one.
    pub canvas: Option<CanvasId>,
    /// The card whose agent's chat is shown instead of the captain's.
    pub agent_card: Option<CardId>,
    /// The Chat tab shows the board's message board.
    pub crew_open: bool,
    /// The Shipping Yard hides the board's canvas.
    pub board_canvas_hidden: bool,
}
