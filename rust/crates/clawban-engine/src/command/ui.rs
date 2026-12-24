//! The view state that is remembered: how each board's captain panel was left, widths, zoom, what is folded.
//!
//! What a window shows now (its board, its card) is the window's, so the caller says which.

use clawban_domain::ids::{BoardId, CanvasId, CardId, MissionId};
use clawban_store::settings::panel_width::Panel;
use clawban_store::settings::ui_state::{
    BridgeState, CaptainPanel, Collapsed, Dismissed, PanelTab,
};

use super::card::CardCommand;
use super::{CommandError, Made};
use crate::engine::Draft;

/// One thing that can change on a board's captain panel.
#[derive(Clone, Debug, PartialEq)]
pub enum PanelEdit {
    Open(bool),
    /// Opens it on a tab, with the captain rather than an agent.
    OpenOn(PanelTab),
    Tab(PanelTab),
    /// The user dragged it.
    Width(f64),
    /// Shows a mission's chat, or the board's own. What the board is narrowed to goes along.
    Select(Option<MissionId>),
    /// Shows a chat one can write in, for a mention of a card that was ⌘-clicked.
    ComposerForMention,
    /// The captain takes the window. Only one board can be that way.
    ShippingYard(bool),
    /// "Show on board": only this mission's cards.
    FilterBy(Option<MissionId>),
    FoldMission(bool),
    /// The canvas the Canvas tab opens on.
    Canvas(Option<CanvasId>),
    /// Back from an agent's chat to the captain's.
    ShowCaptain,
    /// The board's message board, in place of a chat.
    ShowCrew(bool),
    HideBoardCanvas(bool),
}

#[derive(Clone, Debug, PartialEq)]
pub enum UiCommand {
    Panel {
        board: BoardId,
        edit: PanelEdit,
    },
    /// The window went to another board. A Shipping Yard goes along if that one has a captain.
    BoardSelected {
        from: Option<BoardId>,
        to: Option<BoardId>,
    },
    /// The user opened a card, which the Shipping Yard would cover.
    CardSelected(CardId),
    /// Shows the chat of a card's agent in its board's panel. A finish the user hadn't seen is read then.
    OpenAgentChat(CardId),
    /// At the start: only the board on show may have its Shipping Yard open.
    CloseOtherYards {
        shown: Option<BoardId>,
    },
    Zoom(f64),
    Width(Panel, f64),
    ReviewChatWidth(f64),
    Collapsed(Collapsed),
    Dismissed(Dismissed),
    Bridge(BridgeState),
    ScrollX {
        board: BoardId,
        x: f64,
    },
}

impl UiCommand {
    pub(super) fn run(self, draft: &mut Draft<'_>) -> Result<Made, CommandError> {
        match self {
            Self::Panel { board, edit } => {
                draft.board(board)?;
                let opens_yard = edit == PanelEdit::ShippingYard(true);
                draft.panel(board, |panel| change(panel, edit));
                if opens_yard {
                    close_yards(draft, Some(board));
                }
            }
            Self::BoardSelected { from, to } => board_selected(draft, from, to),
            Self::CardSelected(card) => {
                let board = draft.card(card)?.board_id;
                draft.panel(board, |panel| panel.shipping_yard = false);
            }
            Self::OpenAgentChat(card) => open_agent_chat(draft, card)?,
            Self::CloseOtherYards { shown } => {
                let kept = shown.filter(|id| has_captain(draft, *id));
                close_yards(draft, kept);
            }
            Self::Zoom(zoom) => {
                draft.ui.zoom = zoom;
                draft.ui.zoom = draft.ui.effective_zoom();
            }
            Self::Width(panel, width) => draft.ui.panels.set_width(panel, width),
            Self::ReviewChatWidth(width) => draft.ui.panels.review_chat = Some(width.round()),
            Self::Collapsed(collapsed) => draft.ui.collapsed = collapsed,
            Self::Dismissed(dismissed) => draft.ui.dismissed = dismissed,
            Self::Bridge(bridge) => draft.ui.bridge = bridge,
            Self::ScrollX { board, x } => {
                draft.board(board)?;
                draft.ui.boards.scroll_x.insert(board, x);
            }
        }
        Ok(Made::Nothing)
    }
}

/// Shows a mission's chat, or the board's own (`None`).
pub(super) fn select(panel: &mut CaptainPanel, mission: Option<MissionId>) {
    panel.mission = mission;
    panel.agent_card = None;
    panel.crew_open = false;
    if panel.filter_mission.is_some() {
        panel.filter_mission = mission;
    }
}

fn change(panel: &mut CaptainPanel, edit: PanelEdit) {
    match edit {
        PanelEdit::Open(open) => panel.open = open,
        PanelEdit::OpenOn(tab) => {
            panel.open = true;
            panel.tab = tab;
            panel.agent_card = None;
        }
        PanelEdit::Tab(tab) => {
            panel.tab = tab;
            panel.agent_card = None;
        }
        PanelEdit::Width(width) => {
            let limits = Panel::Captain.limits();
            panel.width = Some(limits.clamp(width, None).round());
        }
        PanelEdit::Select(mission) => select(panel, mission),
        PanelEdit::ComposerForMention => {
            if matches!(panel.tab, PanelTab::Canvas | PanelTab::Inbox) {
                panel.tab = PanelTab::Chat;
            }
            if panel.tab == PanelTab::Chat {
                panel.crew_open = false;
            }
        }
        PanelEdit::ShippingYard(on) => panel.shipping_yard = on,
        PanelEdit::FilterBy(mission) => panel.filter_mission = mission,
        PanelEdit::FoldMission(folded) => panel.mission_collapsed = folded,
        PanelEdit::Canvas(canvas) => panel.canvas = canvas,
        PanelEdit::ShowCaptain => {
            panel.agent_card = None;
            if !panel.shipping_yard {
                panel.tab = PanelTab::Chat;
            }
        }
        PanelEdit::ShowCrew(on) => {
            panel.crew_open = on;
            if on {
                panel.agent_card = None;
            }
        }
        PanelEdit::HideBoardCanvas(hidden) => panel.board_canvas_hidden = hidden,
    }
}

fn has_captain(draft: &Draft<'_>, id: BoardId) -> bool {
    draft.board(id).is_ok_and(|b| b.captain.is_some())
}

fn has_yard(draft: &Draft<'_>, id: BoardId) -> bool {
    let panel = draft.ui.boards.captain_panels.get(&id);
    panel.is_some_and(|p| p.shipping_yard)
}

fn close_yards(draft: &mut Draft<'_>, but: Option<BoardId>) {
    let panels = draft.ui.boards.captain_panels.keys();
    let others: Vec<_> = panels.filter(|id| Some(**id) != but).copied().collect();
    for board in others {
        draft.panel(board, |panel| panel.shipping_yard = false);
    }
}

fn board_selected(draft: &mut Draft<'_>, from: Option<BoardId>, to: Option<BoardId>) {
    let Some(from) = from.filter(|from| Some(*from) != to && has_yard(draft, *from)) else {
        return;
    };
    // A board that was just deleted counts as having shown it.
    let showed_it = has_captain(draft, from) || draft.board(from).is_err();
    draft.panel(from, |panel| panel.shipping_yard = false);
    if let Some(to) = to.filter(|to| showed_it && has_captain(draft, *to)) {
        draft.panel(to, |panel| panel.shipping_yard = true);
        close_yards(draft, Some(to));
    }
}

fn open_agent_chat(draft: &mut Draft<'_>, id: CardId) -> Result<(), CommandError> {
    let card = draft.card(id)?;
    let board = card.board_id;
    let agent = card.agent.as_ref().filter(|a| a.can_chat());
    let agent = agent.ok_or(CommandError::NoAgentChat)?;
    if agent.has_unread_finish(draft.now) {
        CardCommand::MarkFinishRead(id).run(draft)?;
    }
    let has_captain = has_captain(draft, board);
    draft.panel(board, |panel| {
        panel.agent_card = Some(id);
        if !has_captain || !panel.shipping_yard {
            panel.open = true;
            panel.tab = PanelTab::Chat;
        }
    });
    Ok(())
}
