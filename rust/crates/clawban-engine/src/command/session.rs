//! Cards made for an agent: a quick task to start one on, or a session that is already running in T3 or Rex.

use clawban_domain::agent_runtime::{RexAgentRef, RuntimeKind, WorktreeKind};
use clawban_domain::board::workspace::{RexWorkspace, T3Workspace};
use clawban_domain::board::{Board, PERSONAL_COLUMNS};
use clawban_domain::card::agent::{AgentStatus, CardAgent};
use clawban_domain::card::session::{self, REX_BOARD, check_rex_pane, is_safe_path, title_from};
use clawban_domain::card::threads::{self, Claim, ThreadSummary};
use clawban_domain::ids::{AgentId, BoardId, CardId, ColumnId, ProjectId, ThreadId};

use super::card::{insert, new_card};
use super::{CommandError, Made, board};
use crate::engine::Draft;

/// Where a new agent works.
#[derive(Clone, Debug, PartialEq)]
pub enum WorksIn {
    T3(T3Workspace),
    Rex(RexWorkspace),
}

/// What the user can choose for a card made for an agent.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SessionOptions {
    pub column: Option<ColumnId>,
    /// `None` goes by what the board remembers.
    pub create_ticket: Option<bool>,
}

/// A prompt to start an agent with.
#[derive(Clone, Debug, PartialEq)]
pub struct QuickTask {
    pub board: BoardId,
    pub prompt: String,
    pub works_in: WorksIn,
    pub options: SessionOptions,
    /// The coordinators leave it alone.
    pub hands_off: bool,
}

/// A running Rex pane.
#[derive(Clone, Debug, PartialEq)]
pub struct RexSession {
    /// Its agent id is made up here, whatever this says.
    pub pane: RexAgentRef,
    pub title: String,
    pub repo_path: Option<String>,
    /// `None` puts it on "Rex Sessions", which is made when it isn't there.
    pub board: Option<BoardId>,
    pub options: SessionOptions,
}

#[derive(Clone, Debug)]
pub enum SessionCommand {
    /// Adds the card for a prompt; the caller starts the agent.
    QuickTask(Box<QuickTask>),
    /// Adds a card for a thread the user started in T3.
    ImportThread {
        thread: Box<ThreadSummary>,
        works_in: Option<T3Workspace>,
        board: BoardId,
        options: SessionOptions,
        /// The coordinators leave it alone, as the session is the user's.
        hands_off: bool,
    },
    /// Adds a card for a pane the user started in Rex.
    ImportRex(Box<RexSession>),
    /// Points a card at another of its threads. Nothing is sent, and the card stays where it is.
    SwitchThread {
        card: CardId,
        thread: Box<ThreadSummary>,
    },
}

impl SessionCommand {
    pub(super) fn run(self, draft: &mut Draft<'_>) -> Result<Made, CommandError> {
        match self {
            Self::QuickTask(task) => quick_task(draft, *task).map(Made::Card),
            Self::ImportThread {
                thread,
                works_in,
                board,
                options,
                hands_off,
            } => {
                let id = import_thread(draft, &thread, works_in, board, options)?;
                draft.edit_card(id, |c| c.hands_off = hands_off)?;
                Ok(Made::Card(id))
            }
            Self::ImportRex(session) => import_rex(draft, *session).map(Made::Card),
            Self::SwitchThread { card, thread } => {
                switch_thread(draft, card, &thread)?;
                Ok(Made::Nothing)
            }
        }
    }
}

fn column(board: &Board, asked: Option<ColumnId>) -> Result<ColumnId, CommandError> {
    let column = session::column(board, asked).map(|c| c.id);
    column.ok_or_else(|| CommandError::NoColumns(board.name.clone()))
}

fn is_local(board: &Board, options: SessionOptions) -> bool {
    !options
        .create_ticket
        .unwrap_or(board.create_ticket_for_sessions)
}

fn quick_task(draft: &mut Draft<'_>, task: QuickTask) -> Result<CardId, CommandError> {
    let title = title_from(&task.prompt);
    if title.is_empty() {
        return Err(CommandError::NoTitle);
    }
    let options = task.options;
    let on = draft.board(task.board)?;
    let (column, is_local) = (column(on, options.column)?, is_local(on, options));
    let mut card = new_card(draft, task.board, column, &title);
    task.prompt.trim().clone_into(&mut card.notes);
    card.hands_off = task.hands_off;
    let project = match task.works_in {
        WorksIn::T3(t3) => {
            card.title_follows_thread = true;
            card.allow_slash_passthrough = card.notes.starts_with('/');
            card.t3.insert(t3).project_id.clone()
        }
        WorksIn::Rex(rex) => {
            card.allow_slash_passthrough = true;
            ProjectId::new(&card.rex.insert(rex).repo_path)
        }
    };
    draft.board_mut(task.board)?.last_task_project_id = Some(project);
    insert(draft, card, is_local)
}

/// Fails when a coordinator or a card has the thread already.
fn check_is_free(
    draft: &Draft<'_>,
    thread: &ThreadId,
    but: Option<CardId>,
) -> Result<(), CommandError> {
    let claims = threads::claims(&draft.work.boards, &draft.work.cards);
    match claims.get(&threads::key(thread)) {
        Some(Claim::Coordinator { board }) => Err(CommandError::ThreadIsCaptain(board.clone())),
        Some(Claim::Card { card, board }) if Some(*card) != but => {
            Err(CommandError::ThreadOnCard {
                board: board.clone(),
                card: draft.card(*card)?.title.clone(),
            })
        }
        _ => Ok(()),
    }
}

fn import_thread(
    draft: &mut Draft<'_>,
    thread: &ThreadSummary,
    works_in: Option<T3Workspace>,
    board: BoardId,
    options: SessionOptions,
) -> Result<CardId, CommandError> {
    let now = draft.now;
    let on = draft.board(board)?;
    check_is_free(draft, &thread.id, None)?;
    let column = thread.column(on, options.column, now).map(|c| c.id);
    let column = column.ok_or_else(|| CommandError::NoColumns(on.name.clone()))?;
    let is_local = is_local(on, options);
    let mut card = new_card(draft, board, column, &thread.card_title());
    card.notes = thread.notes();
    card.t3 = works_in;
    card.agent = Some(thread.agent(now));
    card.title_follows_thread = true;
    insert(draft, card, is_local)
}

fn switch_thread(
    draft: &mut Draft<'_>,
    id: CardId,
    thread: &ThreadSummary,
) -> Result<(), CommandError> {
    check_is_free(draft, &thread.id, Some(id))?;
    let now = draft.now;
    draft.edit_card(id, |card| {
        let agent = thread.agent_replacing(card.agent.as_ref(), now);
        if let Some(old) = &card.agent {
            card.past_thread_ids =
                threads::remember(&old.thread_id, &card.past_thread_ids, &agent.thread_id);
        }
        card.agent = Some(agent);
    })
}

fn is_same_pane(pane: &RexAgentRef, other: Option<&RexAgentRef>) -> bool {
    let place = |p: &RexAgentRef| (p.session_id.clone(), p.block_id.clone());
    other.is_some_and(|other| place(pane) == place(other))
}

fn import_rex(draft: &mut Draft<'_>, session: RexSession) -> Result<CardId, CommandError> {
    let mut pane = session.pane;
    check_rex_pane(&pane)?;
    let repo = session.repo_path.map(|p| p.trim().to_owned());
    let repo = repo.filter(|p| !p.is_empty());
    if repo.as_deref().is_some_and(|p| !is_safe_path(p)) {
        return Err(CommandError::UnsafePath);
    }
    let has_pane = |c: &&clawban_domain::card::Card| {
        is_same_pane(&pane, c.agent.as_ref().and_then(|a| a.rex.as_ref()))
    };
    if let Some(card) = draft.work.cards.iter().find(has_pane) {
        return Err(CommandError::PaneOnCard {
            board: draft.board(card.board_id)?.name.clone(),
            card: card.title.clone(),
        });
    }
    let coordinates = |b: &&Board| {
        let captain = b.captain.as_ref().map(|c| &c.thread);
        let minion = b.minion.as_ref().map(|m| &m.thread);
        let mut threads = captain.into_iter().chain(minion);
        threads.any(|t| is_same_pane(&pane, t.rex.as_ref()))
    };
    if let Some(board) = draft.work.boards.iter().find(coordinates) {
        return Err(CommandError::PaneIsCoordinator(board.name.clone()));
    }
    let boards = &draft.work.boards;
    let asked = boards.iter().find(|b| Some(b.id) == session.board);
    let shared = || {
        let mut plain = boards.iter().filter(|b| b.linear.is_none());
        plain.find(|b| b.name == REX_BOARD)
    };
    let found = asked.or_else(shared).map(|b| b.id);
    let id = found.unwrap_or_else(|| board::add(draft, REX_BOARD, "terminal", &PERSONAL_COLUMNS));
    let on = draft.board(id)?;
    let column = column(on, session.options.column)?;
    let is_local = is_local(on, session.options);
    let title = match session.title.trim() {
        "" => format!("Rex session {}", pane.block_id),
        title => title.to_owned(),
    };
    let secret = u128::from_be_bytes(draft.seed.bytes());
    pane.agent_id = AgentId::new(format!("cb_{secret:032x}"));
    pane.worktree_kind = WorktreeKind::None;
    let mut card = new_card(draft, id, column, &title);
    if let Some(path) = &repo {
        card.rex = Some(RexWorkspace::new(path));
    }
    let thread = ThreadId::new(format!("rex:{}", pane.block_id));
    card.agent = Some(CardAgent {
        worktree_path: repo,
        runtime: Some(RuntimeKind::Rex),
        rex: Some(pane),
        ..CardAgent::new(thread, AgentStatus::Running, draft.now)
    });
    // The session is the user's.
    card.hands_off = true;
    insert(draft, card, is_local)
}
