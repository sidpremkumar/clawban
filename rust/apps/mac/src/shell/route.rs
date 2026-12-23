//! Every place the window can show, and which of them is on show.

use clawban_domain::ids::{BoardId, CardId, ColumnId};
use clawban_domain::search::settings::SettingsSection;
use clawban_engine::sync::suggest::Prefill;
use clawban_integrations::http::status::Service;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Route {
    Board,
    Card,
    /// A card's own pull request labels.
    CardLabels,
    /// Which thread a card follows.
    CardThread,
    /// The Linear ticket for a card.
    CardTicket,
    /// A canvas for the board on show.
    LinkCanvas,
    Captain,
    Inbox,
    Missions,
    Canvases,
    Bridge,
    Yard,
    Search,
    QuickTask,
    Prs,
    PrReview,
    Import,
    BoardSettings,
    Settings,
    Tour,
    Diagnostics,
}

impl Route {
    #[cfg(test)]
    pub const ALL: [Self; 21] = [
        Self::Board,
        Self::Card,
        Self::CardLabels,
        Self::CardThread,
        Self::CardTicket,
        Self::LinkCanvas,
        Self::Captain,
        Self::Inbox,
        Self::Missions,
        Self::Canvases,
        Self::Bridge,
        Self::Yard,
        Self::Search,
        Self::QuickTask,
        Self::Prs,
        Self::PrReview,
        Self::Import,
        Self::BoardSettings,
        Self::Settings,
        Self::Tour,
        Self::Diagnostics,
    ];

    pub const fn area(self) -> Area {
        match self {
            Self::Board
            | Self::Bridge
            | Self::Yard
            | Self::Prs
            | Self::PrReview
            | Self::Diagnostics => Area::Main,
            Self::Card | Self::Captain | Self::Inbox | Self::Missions | Self::Canvases => {
                Area::Panel
            }
            Self::CardLabels
            | Self::CardThread
            | Self::CardTicket
            | Self::LinkCanvas
            | Self::Search
            | Self::QuickTask
            | Self::Import
            | Self::BoardSettings
            | Self::Settings
            | Self::Tour => Area::Sheet,
        }
    }
}

/// Where a screen goes in the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Area {
    /// Beside the sidebar.
    Main,
    /// At the board's trailing edge.
    Panel,
    /// Over the window, until it is closed.
    Sheet,
}

/// Where new cards come from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImportSource {
    /// One Linear issue.
    Linear,
    /// A thread the user started in T3 Code.
    T3,
    /// A pane the user started in Rex.
    Rex,
    /// The tickets due on a "Due Today" board's day.
    DueToday,
}

/// What a sheet was opened for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum About {
    #[default]
    Nothing,
    NewBoard,
    /// A new board filled in for a suggested project.
    NewBoardFor(Box<Prefill>),
    Board(BoardId),
    Card(CardId),
    /// A new session, and the column its card goes into.
    NewSession {
        board: BoardId,
        column: ColumnId,
    },
    /// What to search for.
    Text(String),
    /// A part of the settings for a service.
    Service(Service),
    /// One section of the settings, opened directly.
    Section(SettingsSection),
    /// What to bring onto the board that was on show then.
    Import {
        source: ImportSource,
        board: Option<BoardId>,
        /// Where the card goes; `None` leaves that to the sheet.
        column: Option<ColumnId>,
    },
}

/// A screen over the window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sheet {
    pub route: Route,
    pub about: About,
}

/// What covers the board on show.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Over {
    #[default]
    Nothing,
    Bridge,
    PullRequests,
    Diagnostics,
}
