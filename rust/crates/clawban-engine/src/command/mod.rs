//! Every change to the workspace, the settings and the view state, as a value.
//!
//! There is one enum per area. A command carries what the caller knows and nothing it could look up; the rules it
//! follows are the domain's. The subscribers of the engine hear what changed and what is left to do
//! ([`crate::events`]).

mod board;
mod canvas;
mod card;
mod card_move;
mod coordinator;
mod inbox;
mod linear;
mod mission;
mod section;
mod session;
mod settings;
mod subtask;
#[cfg(test)]
mod tests;
mod ui;

pub use board::{
    BoardCommand, BoardDraft, BoardField, ColumnField, ColumnsDraft, DueTodayPlan, FIRST_BOARD,
    ReviewEdit, WatchEdit,
};
pub use canvas::{CanvasCommand, CanvasDraft, HTML_LIMIT};
pub use card::{CardCommand, CardDraft, CardField, Visit};
pub use card_move::{By, MoveTo};
pub use coordinator::{CoordinatorCommand, Seat};
pub use inbox::{Digest, InboxCommand, InboxMark, RESOLVED_LIMIT};
pub use linear::{LinearCommand, MilestoneResult, SyncPass, agreed};
pub use mission::{MissionCommand, Observed};
pub use section::SectionCommand;
pub use session::{QuickTask, RexSession, SessionCommand, SessionOptions, WorksIn};
pub use settings::SettingsCommand;
pub use subtask::{ParentRef, SubtaskCommand};
pub use ui::{PanelEdit, UiCommand};

use clawban_domain::board::canvas::Canvas;
use clawban_domain::board::icon::IconError;
use clawban_domain::card::place::MoveError;
use clawban_domain::card::session::InvalidRexId;
use clawban_domain::ids::{BoardId, CardId, InboxItemId, MissionId, SectionId};
use clawban_domain::mission::strings::refusals::{MissionError, ProposeError};
use clawban_integrations::linear::due_today::DueTodayError;
use clawban_integrations::linear::import::ImportError;
use clawban_store::files::FileError;

use crate::engine::Draft;
use crate::events::{Change, Errand};
use crate::services::PANICKED;

/// A change to make with [`crate::engine::Engine::apply`].
#[derive(Clone, Debug)]
pub enum Command {
    Board(BoardCommand),
    Section(SectionCommand),
    Card(CardCommand),
    Session(SessionCommand),
    Subtask(SubtaskCommand),
    Inbox(InboxCommand),
    Canvas(CanvasCommand),
    Mission(MissionCommand),
    Coordinator(CoordinatorCommand),
    Linear(LinearCommand),
    Settings(SettingsCommand),
    Ui(UiCommand),
}

macro_rules! commands {
    ($($area:ident($command:ident)),+ $(,)?) => {
        $(impl From<$command> for Command {
            fn from(command: $command) -> Self {
                Self::$area(command)
            }
        })+

        impl Command {
            pub(crate) fn run(self, draft: &mut Draft<'_>) -> Result<Made, CommandError> {
                match self {
                    $(Self::$area(command) => command.run(draft)),+
                }
            }
        }
    };
}

commands! {
    Board(BoardCommand),
    Section(SectionCommand),
    Card(CardCommand),
    Session(SessionCommand),
    Subtask(SubtaskCommand),
    Inbox(InboxCommand),
    Canvas(CanvasCommand),
    Mission(MissionCommand),
    Coordinator(CoordinatorCommand),
    Linear(LinearCommand),
    Settings(SettingsCommand),
    Ui(UiCommand),
}

impl Command {
    /// Applying it writes or removes canvas pages or icons, so it belongs on a background thread.
    pub const fn touches_files(&self) -> bool {
        matches!(
            self,
            Self::Canvas(CanvasCommand::Publish { .. } | CanvasCommand::Delete { .. })
                | Self::Board(
                    BoardCommand::SetIconImage { .. }
                        | BoardCommand::Delete(_)
                        | BoardCommand::Edit(_, BoardField::Icon(_))
                )
        )
    }
}

/// What a command made or found, so the caller can go there.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Made {
    #[default]
    Nothing,
    Board(BoardId),
    Section(SectionId),
    Card(CardId),
    Cards(Vec<CardId>),
    /// The card was there already.
    AlreadyThere(CardId),
    InboxItem(InboxItemId),
    Canvas(Box<Canvas>),
    Mission(MissionId),
    /// An open mission with the same goal was there already.
    MissionThere(MissionId),
    /// What Linear refused in a pass, and what became of it. For the user.
    Refused(Vec<String>),
    /// The board of the day, and what was done to it.
    DueToday(DueTodayMade),
}

/// What filling a "Due Today" board did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DueTodayMade {
    pub board: BoardId,
    pub added: Vec<CardId>,
    /// "Added 2 new tickets."
    pub summary: String,
    /// Start a captain on it.
    pub wants_captain: bool,
}

impl Made {
    pub const fn card(&self) -> Option<CardId> {
        match self {
            Self::Card(id) | Self::AlreadyThere(id) => Some(*id),
            _ => None,
        }
    }

    pub const fn board(&self) -> Option<BoardId> {
        match self {
            Self::Board(id) => Some(*id),
            Self::DueToday(day) => Some(day.board),
            _ => None,
        }
    }
}

/// What came of a command. The subscribers heard the changes and errands too.
#[derive(Clone, Debug, PartialEq)]
pub struct Outcome {
    pub made: Made,
    /// Empty when everything was that way already.
    pub changes: Vec<Change>,
    pub errands: Vec<Errand>,
    /// What the coordinator that asked for it is told, in order. Nobody else hears it. See [`Observed::by`].
    pub told: Vec<String>,
}

/// Why a command was refused, in words for the user or an agent.
#[derive(Debug, thiserror::Error)]
pub enum CommandError {
    /// The change panicked, so nothing came of it.
    #[error("{PANICKED}")]
    Broke,
    #[error("That board no longer exists.")]
    BoardGone,
    #[error("That section no longer exists.")]
    SectionGone,
    #[error("That column no longer exists.")]
    ColumnGone,
    #[error("That card no longer exists.")]
    CardGone,
    #[error("That mission no longer exists.")]
    MissionGone,
    #[error("That inbox item isn't open any more.")]
    ItemGone,
    #[error("That canvas no longer exists.")]
    CanvasGone,
    #[error("Give it a title.")]
    NoTitle,
    #[error("Give it a name.")]
    NoName,
    #[error("Write the answer first.")]
    NoAnswer,
    #[error("A Linear board's columns follow the team's workflow, so they can't be renamed here.")]
    LinearColumn,
    #[error("Board \"{0}\" has no columns yet.")]
    NoColumns(String),
    #[error("A board needs a column.")]
    NoColumnLeft,
    #[error("Only a local card on a Linear board can become a ticket.")]
    NotATicketToBe,
    #[error("Another thread has taken over in the meantime.")]
    SeatTaken,
    #[error("This board has no captain to talk it through with.")]
    NoCaptain,
    #[error("This board isn't a review board.")]
    NotAReviewBoard,
    #[error("\"{0}\" isn't a Linear board, so the card can't sync there.")]
    CannotSyncThere(String),
    #[error(
        "{0} was just deleted here and is still being archived in Linear. Try again after the next sync."
    )]
    BeingArchived(String),
    #[error("{issue} is already on {place} (card \"{card}\").")]
    AlreadyOnBoard {
        issue: String,
        /// "this board", or a board's name in quotes.
        place: String,
        card: String,
    },
    #[error("{issue} already syncs on \"{board}\" (card \"{card}\").")]
    SyncsElsewhere {
        issue: String,
        board: String,
        card: String,
    },
    #[error("{issue} already syncs on \"{board}\". Import it onto a personal board instead.")]
    ImportSyncsElsewhere { issue: String, board: String },
    #[error("That thread is the captain of \"{0}\", so it can't be a card.")]
    ThreadIsCaptain(String),
    #[error("That thread is already on \"{board}\" (card \"{card}\").")]
    ThreadOnCard { board: String, card: String },
    #[error("That Rex pane is already on \"{board}\" (card \"{card}\").")]
    PaneOnCard { board: String, card: String },
    #[error("That Rex pane is already the captain/minion of \"{0}\".")]
    PaneIsCoordinator(String),
    #[error("Repository path must be a valid absolute path.")]
    UnsafePath,
    #[error("\"{parent}\" can't be the parent of \"{card}\": it would be under itself.")]
    ParentLoop { parent: String, card: String },
    #[error(
        "\"{0}\" syncs with Linear, so its parent is the issue's parent in Linear: change it there."
    )]
    ParentIsLinears(String),
    #[error("The parent has to be on the same board.")]
    ParentElsewhere,
    #[error("The canvas HTML is over 2 MB. Make it smaller (no embedded images or fonts).")]
    CanvasTooLarge,
    #[error("A canvas id is letters, digits and dashes only.")]
    BadCanvasId,
    /// Pages are kept by id alone, and macOS takes "a" and "A" for one file.
    #[error("Another canvas already has the id \"{0}\". Leave the id out to make a new one.")]
    CanvasIdTaken(String),
    #[error("That card has no agent to chat with.")]
    NoAgentChat,
    #[error(transparent)]
    RexId(#[from] InvalidRexId),
    #[error(transparent)]
    Move(#[from] MoveError),
    #[error(transparent)]
    Icon(#[from] IconError),
    #[error(transparent)]
    Import(#[from] ImportError),
    #[error(transparent)]
    DueToday(#[from] DueTodayError),
    #[error(transparent)]
    Propose(#[from] ProposeError),
    #[error(transparent)]
    Mission(#[from] MissionError),
    #[error(transparent)]
    File(#[from] FileError),
}
