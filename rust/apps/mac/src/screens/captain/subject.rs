//! Whose chat is on show, and where it runs.

use std::path::PathBuf;

use clawban_domain::agent_runtime::{RuntimeError, RuntimeKind, SendRequest};
use clawban_domain::board::Board;
use clawban_domain::board::review::PrName;
use clawban_domain::card::Card;
use clawban_domain::card::agent::CardAgent;
use clawban_domain::coordinator::CoordinatorThread;
use clawban_domain::ids::{BoardId, BuddyId, CardId, MissionId, ThreadId};
use clawban_domain::mission::Mission;
use clawban_engine::outbound::{Answer, Outbound, OutboundError};
use clawban_engine::query::View;
use clawban_store::settings::ui_state::{CaptainPanel, PanelTab};

use super::recovery::Role;
use super::source::Key;
use crate::shell::state::AppState;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Who {
    Captain,
    Minion,
    MissionMate(MissionId),
    Agent(CardId),
    /// The thread about one pull request of a review board.
    PrChat(PrName),
    /// A review board's named reviewer, kept across pull requests.
    ReviewBuddy(BuddyId),
}

impl Who {
    pub const fn role(&self) -> Role {
        match self {
            Self::Captain => Role::Captain,
            Self::Minion => Role::Minion,
            Self::MissionMate(_) => Role::MissionMate,
            Self::Agent(_) => Role::Agent,
            Self::PrChat(_) => Role::PrChat,
            Self::ReviewBuddy(_) => Role::ReviewBuddy,
        }
    }

    /// "captain", "mission mate": what the chat calls whom it is with.
    pub const fn name(&self) -> &'static str {
        match self {
            Self::PrChat(_) | Self::ReviewBuddy(_) => Role::Agent.name(),
            _ => self.role().name(),
        }
    }

    /// A chat of PR Review's, which is not in the captain's panel.
    pub const fn is_review(&self) -> bool {
        matches!(self, Self::PrChat(_) | Self::ReviewBuddy(_))
    }

    /// Whether a new session is told what couldn't be sent with its opening, rather than after it.
    pub const fn hears_with_opening(&self) -> bool {
        matches!(self, Self::Agent(_) | Self::PrChat(_))
    }
}

/// Whom a message goes to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum To {
    Agent(Box<CardAgent>),
    Coordinator(CoordinatorThread),
}

impl To {
    /// Sends what the user wrote. Blocks.
    pub fn send(
        &self,
        out: &Outbound,
        message: String,
    ) -> Result<Answer<()>, OutboundError<RuntimeError>> {
        let request = SendRequest {
            message,
            automated: false,
        };
        match self {
            Self::Agent(agent) => out.send(agent, &request),
            Self::Coordinator(thread) => out.send_to_coordinator(thread, &request),
        }
    }
}

/// A chat that can be shown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Subject {
    pub who: Who,
    pub board: BoardId,
    pub to: To,
    pub runtime: RuntimeKind,
    pub key: Key,
}

impl Subject {
    /// `None` when there is no such thread.
    pub fn of(view: &View, board: &Board, who: Who) -> Option<Self> {
        let coordinator = |thread: &CoordinatorThread| {
            let folder = board.rex.as_ref().map(|rex| rex.repo_path.clone());
            let rex = thread
                .rex
                .clone()
                .filter(|_| is_rex(thread.effective_runtime()));
            Self {
                who: who.clone(),
                board: board.id,
                runtime: thread.effective_runtime(),
                key: Key {
                    thread: thread.thread_id.clone(),
                    rex: rex.map(|rex| (rex, PathBuf::from(folder.unwrap_or_default()))),
                },
                to: To::Coordinator(thread.clone()),
            }
        };
        match &who {
            Who::Captain => board.captain.as_ref().map(|c| coordinator(&c.thread)),
            Who::Minion => board.minion.as_ref().map(|m| coordinator(&m.thread)),
            Who::MissionMate(id) => {
                let (_, mission) = view.mission(*id)?;
                mission.live_mate().map(|m| coordinator(&m.thread))
            }
            Who::Agent(id) => {
                let agent = view.card(*id)?.agent.as_ref()?;
                let runtime = agent.effective_runtime();
                let folder = agent.worktree_path.clone();
                let folder = folder.or_else(|| board.rex.as_ref().map(|rex| rex.repo_path.clone()));
                let rex = agent.rex.clone().filter(|_| is_rex(runtime));
                Some(Self {
                    who,
                    board: board.id,
                    runtime,
                    key: Key {
                        thread: agent.thread_id.clone(),
                        rex: rex.map(|rex| (rex, PathBuf::from(folder.unwrap_or_default()))),
                    },
                    to: To::Agent(Box::new(agent.clone())),
                })
            }
            Who::PrChat(pr) => board.review.as_ref()?.threads.get(pr).map(coordinator),
            Who::ReviewBuddy(id) => {
                let mut buddies = board.review.as_ref()?.buddies.iter();
                buddies
                    .find(|buddy| buddy.id == *id)
                    .map(|buddy| coordinator(&buddy.thread))
            }
        }
    }

    /// Whether its thread or pane can be opened in its own app.
    pub fn can_open(&self) -> bool {
        match &self.to {
            To::Agent(agent) => crate::shell::open::can_open(agent),
            To::Coordinator(thread) => {
                thread.rex.is_some() || thread.link.as_ref().is_some_and(|link| !link.is_empty())
            }
        }
    }

    pub const fn thread(&self) -> &ThreadId {
        &self.key.thread
    }
}

/// Whether `thread` is still the one of whom it was with, so that its chat can be opened.
pub fn is_thread_of(view: &View, (board, who): &(BoardId, Who), thread: &ThreadId) -> bool {
    let board = match who {
        // A card can have moved to another board.
        Who::Agent(card) => view.card(*card).map(|card| card.board_id),
        _ => Some(*board),
    };
    let board = board.and_then(|board| view.board(board));
    let subject = board.and_then(|board| Subject::of(view, board, who.clone()));
    subject.is_some_and(|subject| subject.thread() == thread)
}

fn is_rex(runtime: RuntimeKind) -> bool {
    runtime == RuntimeKind::Rex
}

/// The panel as it was left on `board`.
pub fn panel(app: &AppState, board: BoardId) -> CaptainPanel {
    let ui = app.ui();
    ui.boards
        .captain_panels
        .get(&board)
        .cloned()
        .unwrap_or_default()
}

/// The tab on show. The minion's goes to the captain's once the minion is gone.
pub fn tab(panel: &CaptainPanel, board: &Board) -> PanelTab {
    match panel.tab {
        PanelTab::Minion if board.minion.is_none() => PanelTab::Chat,
        tab => tab,
    }
}

/// Whose chat the panel shows on `board`, a card's agent before a coordinator.
pub fn on_panel(view: &View, board: &Board, panel: &CaptainPanel) -> Who {
    if let Some(card) = view.agent_chat_card(board.id, panel) {
        return Who::Agent(card.id);
    }
    // The Shipping Yard has no tabs: beside the agents it shows the board's chat and the missions'.
    if tab(panel, board) == PanelTab::Minion && !panel.shipping_yard {
        return Who::Minion;
    }
    mission(view, board, panel)
        .filter(|mission| mission.live_mate().is_some())
        .map_or(Who::Captain, |mission| Who::MissionMate(mission.id))
}

/// The mission whose tab is picked, while it is under way.
pub fn mission<'v>(view: &'v View, board: &Board, panel: &CaptainPanel) -> Option<&'v Mission> {
    let (on, mission) = view.mission(panel.mission?)?;
    (on.id == board.id && mission.phase.is_started()).then_some(mission)
}

/// The board on show and whose chat its panel has.
pub fn on_show(app: &AppState) -> Option<Subject> {
    let view = app.view()?;
    let board = app.board(&view)?;
    let who = on_panel(&view, board, &panel(app, board.id));
    Subject::of(&view, board, who)
}

/// Where a chat's agent works, for its project's own skills.
pub fn workspace(board: &Board, card: Option<&Card>, runtime: RuntimeKind) -> Option<PathBuf> {
    let t3 = |t3: &clawban_domain::board::workspace::T3Workspace| t3.workspace_root.clone();
    let rex = |rex: &clawban_domain::board::workspace::RexWorkspace| rex.repo_path.clone();
    let own = card.and_then(|card| {
        let own = card.rex.as_ref().map(rex);
        own.or_else(|| card.t3.as_ref().map(t3))
    });
    let (in_t3, in_rex) = (board.t3.as_ref().map(t3), board.rex.as_ref().map(rex));
    let of_board = if card.is_some() || is_rex(runtime) {
        in_rex.or(in_t3)
    } else {
        in_t3.or(in_rex)
    };
    own.or(of_board).map(PathBuf::from)
}
