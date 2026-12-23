//! What the user can tell the app to do, from a menu, a shortcut, a button or a link. A screen gets the ones the shell
//! doesn't know, so nothing is sent by name.

use clawban_domain::board::link::DeepLink;
use clawban_domain::board::review::ReviewPreset;
use clawban_domain::ids::{BoardId, CardId};
use clawban_integrations::http::status::Service;
use clawban_store::settings::AppearanceMode;

use super::route::Route;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ZoomStep {
    Bigger,
    Smaller,
    Actual,
}

#[allow(dead_code, reason = "S18 and S20 send the ones the shell doesn't")]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    // Clawban
    CheckForUpdates,
    InstallUpdate,
    SwitchUpdateTrack,
    Settings(Option<Service>),
    Diagnostics,
    /// The Swift app's data as it was before this app took it over.
    ShowBackup,
    GettingStarted,
    Quit,

    // View
    Zoom(ZoomStep),
    Theme(String),
    Appearance(AppearanceMode),
    ToggleSidebar,

    // File. A board on show makes the thing itself.
    NewBoard,
    NewSection,
    /// A session on the board on show, or a new board when there is none.
    NewTask,
    ImportSession,
    NewCard,
    ImportLinearIssue,
    LinkCanvas,

    // Board
    Back,
    Forward,
    /// Again goes back to the board underneath.
    ToggleBridge,
    /// The captain takes the window. Again goes back to the board.
    ToggleShippingYard,
    /// Again closes it. With text, it opens on what that finds.
    FindAgent(Option<String>),
    SyncLinear,
    /// `None`: the board on show.
    BoardSettings(Option<BoardId>),
    AddReviewBoard(ReviewPreset),
    PullRequests,

    OpenBoard(BoardId),
    OpenCard(CardId),
    /// The agent's chat, or the app it runs in when it can't chat here.
    OpenAgent(CardId),
    /// The agent in the app it runs in.
    OpenAgentApp(CardId),
    OpenPullRequest {
        url: String,
        on: PrSite,
    },
    OpenLink(DeepLink),
    ClosePanel,
    /// Any screen, by its route: the demo's Screens menu.
    Show(Route),

    // The board's and the card's own: S18 answers these.
    LinkLinearIssue(CardId),
    EditCardLabels(CardId),
    SwitchCardThread(CardId),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrSite {
    Linear,
    GitHub,
}
