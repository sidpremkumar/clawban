//! Who is calling, and what they may touch.
//!
//! A pane's own token says who it is. The main token says nothing, so for it the call's context counts: a Rex pane or a
//! T3 thread that is on a board. A T3 thread's word isn't proof, since every T3 agent has the main token; holding a card
//! agent there to its role's list is one more fence, not the only one.

pub mod roles;
#[cfg(test)]
mod tests;

use clawban_domain::board::Board;
use clawban_domain::card::Card;
use clawban_domain::coordinator::CoordinatorThread;
use clawban_domain::ids::{AgentId, BoardId, CardId, MissionId, RexBlockId, ThreadId};
use clawban_engine::for_mcp::PaneRole;
use clawban_engine::query::View;

use crate::auth::{Bearer, PaneCaller};
use crate::wiring::Audit;

/// What a call says about where it comes from.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Context {
    /// `T3CODE_THREAD_ID`
    pub thread: Option<ThreadId>,
    /// `REX_BLOCK`
    pub block: Option<RexBlockId>,
}

/// The part a caller plays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Who {
    /// The user, or an agent of theirs that no board knows.
    User,
    Card {
        board: BoardId,
        /// `None` when its token doesn't say, and then no card is its own.
        card: Option<CardId>,
    },
    Captain {
        board: BoardId,
    },
    MissionMate {
        board: BoardId,
        mission: MissionId,
    },
    Minion {
        board: BoardId,
    },
}

impl Who {
    /// As it is said to agents, who know a captain as a mate too.
    pub const fn role(self) -> &'static str {
        match self {
            Self::User => "interactive",
            Self::Card { .. } => "card",
            Self::Captain { .. } | Self::MissionMate { .. } => "mate",
            Self::Minion { .. } => "minion",
        }
    }

    pub const fn board(self) -> Option<BoardId> {
        match self {
            Self::User => None,
            Self::Card { board, .. }
            | Self::Captain { board }
            | Self::MissionMate { board, .. }
            | Self::Minion { board } => Some(board),
        }
    }

    pub const fn card(self) -> Option<CardId> {
        match self {
            Self::Card { card, .. } => card,
            _ => None,
        }
    }
}

/// Who makes a call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Caller {
    pub who: Who,
    pub agent: Option<AgentId>,
    pub block: Option<RexBlockId>,
    /// Held to its role's tools, and to its own board and card.
    pub is_confined: bool,
}

/// What somebody was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    WrongPane,
    InteractiveOnly,
    NotInRole,
    OtherBoard,
    OtherBoardsCard,
    OtherCard,
    AutoMove,
    ImagePath,
    MinionDecides,
}

impl Reason {
    /// As the log says it.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::WrongPane => "rex_block_mismatch",
            Self::InteractiveOnly => "interactive_only",
            Self::NotInRole => "role_allowlist",
            Self::OtherBoard => "cross_board",
            Self::OtherBoardsCard => "cross_board_card",
            Self::OtherCard => "cross_card",
            Self::AutoMove => "card_cannot_toggle_auto_move",
            Self::ImagePath => "image_path_interactive_only",
            Self::MinionDecides => "minion_cannot_approve_or_hold",
        }
    }
}

/// A call that was refused, for the log.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Denial {
    pub caller: Caller,
    pub tool: String,
    pub reason: Reason,
}

/// A call that was refused, for the caller.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Denied {
    #[error("Access denied: REX_BLOCK ({}) does not match this token's bound block.",
        .0.as_ref().map_or("missing", |b| b.as_str()))]
    WrongPane(Option<RexBlockId>),
    #[error("`{0}` is restricted to interactive callers.")]
    InteractiveOnly(String),
    #[error("Tool \"{tool}\" is not allowed for role \"{role}\".")]
    NotInRole { tool: String, role: &'static str },
    #[error("Access denied: this {0} caller is scoped to its own board.")]
    OtherBoard(&'static str),
    #[error("Access denied: this {0} caller cannot access cards on another board.")]
    OtherBoardsCard(&'static str),
    #[error("Access denied: a card agent can only access its own card.")]
    OtherCard,
    #[error("Card agents cannot change `auto_move`.")]
    AutoMove,
    #[error("`image_path` is restricted to interactive callers.")]
    ImagePath,
    #[error("The minion can only withdraw its own inbox items (omit `by` and `hold`).")]
    MinionDecides,
}

fn is_in(coordinator: &CoordinatorThread, block: &RexBlockId) -> bool {
    coordinator
        .rex
        .as_ref()
        .is_some_and(|r| r.block_id == *block)
}

/// The mission whose mate `is_mate` picks out, on `board`.
fn mission_of(
    view: &View,
    board: &Board,
    is_mate: impl Fn(&CoordinatorThread) -> bool,
) -> Option<MissionId> {
    let mut missions = view.missions_on(board.id).iter();
    let found = missions.find(|m| m.mate.as_ref().is_some_and(|mate| is_mate(&mate.thread)));
    found.map(|m| m.id)
}

/// The coordinator `is_it` picks out, on any board. A mission's mate comes first.
fn coordinator(view: &View, is_it: impl Fn(&CoordinatorThread) -> bool) -> Option<Who> {
    let boards = || view.workspace().boards.iter();
    let mission = boards().find_map(|b| Some((b.id, mission_of(view, b, &is_it)?)));
    if let Some((board, mission)) = mission {
        return Some(Who::MissionMate { board, mission });
    }
    let minion = boards().find(|b| b.minion.as_ref().is_some_and(|m| is_it(&m.thread)));
    if let Some(board) = minion {
        return Some(Who::Minion { board: board.id });
    }
    let captain = boards().find(|b| b.captain.as_ref().is_some_and(|c| is_it(&c.thread)));
    captain.map(|board| Who::Captain { board: board.id })
}

fn on_card(card: &Card) -> Who {
    Who::Card {
        board: card.board_id,
        card: Some(card.id),
    }
}

impl Caller {
    /// Works out who is calling.
    pub fn of(bearer: &Bearer, context: &Context, view: &View) -> Self {
        if let Bearer::Pane(pane) = bearer {
            return Self::with_token(pane, view);
        }
        if let Some(block) = &context.block {
            let who = coordinator(view, |c| is_in(c, block))
                .or_else(|| view.card_with_rex_block(block).map(on_card));
            if let Some(who) = who {
                return Self {
                    agent: agent_in(view, who, block),
                    who,
                    block: Some(block.clone()),
                    is_confined: true,
                };
            }
            // A pane no board knows is no way around what the thread is.
        }
        if let Some(thread) = &context.thread {
            if let Some(who) = coordinator(view, |c| c.thread_id == *thread) {
                return Self::in_t3(who, false);
            }
            if let Some(card) = view.card_with_thread(thread) {
                let agent = card.agent.as_ref();
                // A thread the user started and imported stays theirs.
                let is_ours = agent.is_some_and(|a| a.is_clawban_launched_t3());
                return Self::in_t3(on_card(card), is_ours);
            }
        }
        Self {
            who: Who::User,
            agent: None,
            block: context.block.clone(),
            is_confined: false,
        }
    }

    fn with_token(pane: &PaneCaller, view: &View) -> Self {
        let owner = &pane.owner;
        let board = owner.board;
        let who = match owner.role {
            PaneRole::Card => Who::Card {
                board,
                card: owner.card,
            },
            PaneRole::Minion => Who::Minion { board },
            PaneRole::Captain => {
                let is_mate = |c: &CoordinatorThread| {
                    let rex = c.rex.as_ref();
                    rex.is_some_and(|r| r.agent_id == owner.agent || r.block_id == pane.block)
                };
                let mission = view.board(board).and_then(|b| mission_of(view, b, is_mate));
                mission.map_or(Who::Captain { board }, |mission| Who::MissionMate {
                    board,
                    mission,
                })
            }
        };
        Self {
            who,
            agent: Some(owner.agent.clone()),
            block: Some(pane.block.clone()),
            is_confined: true,
        }
    }

    const fn in_t3(who: Who, is_confined: bool) -> Self {
        Self {
            who,
            agent: None,
            block: None,
            is_confined,
        }
    }
}

/// The agent in a pane a board knows.
fn agent_in(view: &View, who: Who, block: &RexBlockId) -> Option<AgentId> {
    let board = view.board(who.board()?)?;
    let missions = view.missions_on(board.id).iter();
    let coordinators = missions
        .filter_map(|m| Some(&m.mate.as_ref()?.thread))
        .chain(board.captain.as_ref().map(|c| &c.thread))
        .chain(board.minion.as_ref().map(|m| &m.thread));
    let panes = coordinators.filter_map(|c| c.rex.as_ref());
    let card = view
        .card_with_rex_block(block)
        .and_then(|c| c.agent.as_ref());
    let mut panes = panes.chain(card.and_then(|a| a.rex.as_ref()));
    let pane = panes.find(|r| r.block_id == *block);
    pane.map(|r| r.agent_id.clone())
}

/// Checks one call, and writes down what it refuses.
#[derive(Clone, Copy)]
pub struct Guard<'a> {
    pub caller: &'a Caller,
    pub tool: &'a str,
    pub audit: &'a dyn Audit,
}

impl Guard<'_> {
    fn deny(&self, reason: Reason, why: Denied) -> Denied {
        self.audit.denied(&Denial {
            caller: self.caller.clone(),
            tool: self.tool.to_owned(),
            reason,
        });
        why
    }

    /// Whether the caller may use the tool at all.
    pub fn tool(&self, bearer: &Bearer, context: &Context) -> Result<(), Denied> {
        // A token works only in the pane it was made for: not beside it, and not with the pane's name taken away.
        if let Bearer::Pane(pane) = bearer
            && context.block.as_ref() != Some(&pane.block)
        {
            let why = Denied::WrongPane(context.block.clone());
            return Err(self.deny(Reason::WrongPane, why));
        }
        let who = self.caller.who;
        if who != Who::User && roles::INTERACTIVE_ONLY.contains(&self.tool) {
            let why = Denied::InteractiveOnly(self.tool.to_owned());
            return Err(self.deny(Reason::InteractiveOnly, why));
        }
        if self.caller.is_confined && !roles::allows(who, self.tool) {
            let why = Denied::NotInRole {
                tool: self.tool.to_owned(),
                role: who.role(),
            };
            return Err(self.deny(Reason::NotInRole, why));
        }
        Ok(())
    }

    /// Whether the caller may touch the board.
    pub fn board(&self, board: BoardId) -> Result<(), Denied> {
        let who = self.caller.who;
        if self.caller.is_confined && who.board().is_some_and(|own| own != board) {
            let why = Denied::OtherBoard(who.role());
            return Err(self.deny(Reason::OtherBoard, why));
        }
        Ok(())
    }

    /// Whether the caller may touch the card.
    pub fn card(&self, card: &Card) -> Result<(), Denied> {
        let who = self.caller.who;
        if !self.caller.is_confined {
            return Ok(());
        }
        if who.board().is_some_and(|own| own != card.board_id) {
            let why = Denied::OtherBoardsCard(who.role());
            return Err(self.deny(Reason::OtherBoardsCard, why));
        }
        if matches!(who, Who::Card { .. }) && who.card() != Some(card.id) {
            return Err(self.deny(Reason::OtherCard, Denied::OtherCard));
        }
        Ok(())
    }

    /// Whether the caller may say if a card moves with its agent.
    pub(crate) fn auto_move(&self) -> Result<(), Denied> {
        if self.caller.is_confined && matches!(self.caller.who, Who::Card { .. }) {
            return Err(self.deny(Reason::AutoMove, Denied::AutoMove));
        }
        Ok(())
    }

    /// The minion wants to answer in the user's or the captain's place.
    pub(crate) fn minion_decides(&self) -> Denied {
        self.deny(Reason::MinionDecides, Denied::MinionDecides)
    }

    /// Whether the caller may have Clawban read a file on this Mac. No agent of a board may, confined or not.
    pub(crate) fn image_path(&self) -> Result<(), Denied> {
        if self.caller.who != Who::User {
            return Err(self.deny(Reason::ImagePath, Denied::ImagePath));
        }
        Ok(())
    }
}
