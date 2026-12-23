//! Cards: adding, editing, moving and deleting them, their Linear tickets, and what is known of their agents.

use clawban_domain::board::Board;
use clawban_domain::board::workspace::{RexWorkspace, T3Workspace};
use clawban_domain::card::agent::CardAgent;
use clawban_domain::card::{Card, Priority, place, threads, title};
use clawban_domain::ids::{BoardId, CardId, ColumnId, LinearIssueId, MissionId, ThreadId};
use clawban_domain::pr::ids::PrId;
use clawban_domain::pr::labels;
use clawban_domain::time::Timestamp;
use clawban_domain::yard::AgentGroup;
use clawban_integrations::linear::import::{self, Placing};
use clawban_integrations::linear::model::IssueDetail;
use clawban_store::workspace::Cards;

use super::card_move::{self, By, MoveTo};
use super::{CommandError, Made};
use crate::engine::Draft;
use crate::events::Errand;
use crate::query::Seen;

/// A new card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CardDraft {
    pub board: BoardId,
    pub column: ColumnId,
    pub title: String,
    pub notes: String,
    pub priority: Priority,
    /// Never becomes a Linear issue by itself. Means nothing on a personal board.
    pub local_only: bool,
}

/// One thing the user or an agent can change on a card.
#[derive(Clone, Debug)]
pub enum CardField {
    Title(String),
    Notes(String),
    /// Notes that came through a tool instead of the user's own typing. A slash at their start is then no command to the
    /// agent.
    NotesFromTool(String),
    Priority(Priority),
    Due(Option<Timestamp>),
    /// Its own labels. Linear's come back with the next sync.
    Labels(Vec<String>),
    /// The labels its agent's pull requests get: `None` follows the board, an empty list means none.
    PrLabels(Option<Vec<String>>),
    /// The project its agent works in instead of the board's.
    T3(Option<T3Workspace>),
    Rex(Option<RexWorkspace>),
    Mission(Option<MissionId>),
    /// Its title is the thread's, as long as the user doesn't write one.
    TitleFollowsThread(bool),
}

#[derive(Clone, Debug)]
pub enum CardCommand {
    /// Adds a card at the bottom of a column. On a Linear board it becomes an issue with the next sync.
    Add(CardDraft),
    /// Changes some of what a card says. A synced card is pushed to Linear.
    Edit(CardId, Vec<CardField>),
    Move {
        card: CardId,
        to: MoveTo,
        by: By,
    },
    /// "Move to Board": its Linear side follows.
    MoveToBoard {
        card: CardId,
        board: BoardId,
    },
    /// Deletes a card. One that syncs stays, out of sight, until its issue is archived in Linear.
    Delete(CardId),
    /// Turns a local card on a Linear board into one that syncs.
    CreateTicket(CardId),
    /// Links an existing Linear issue to a card that has none. Nothing is pushed to Linear.
    LinkIssue {
        card: CardId,
        issue: Box<IssueDetail>,
        /// Take the ticket's title over the card's.
        use_ticket_title: bool,
        /// Move the card to this Linear board first.
        board: Option<BoardId>,
    },
    /// Adds a Linear issue as a card, or finds the card it has on the board.
    ImportIssue {
        board: BoardId,
        issue: Box<IssueDetail>,
        column: Option<ColumnId>,
    },
    /// "Auto-move with agent". Turned back on, the card goes where Linear has it.
    SetAutoMove(CardId, bool),
    /// Its thread was taken out of the archive, which put the card back to work: only the user moves it to Done now.
    StopAutoMove(CardId),
    /// Takes the card from the coordinators, or gives it back.
    SetHandsOff(CardId, bool),
    /// What is known of the card's agent now; `None` detaches it. A thread that is replaced goes into the history.
    SetAgent(CardId, Option<Box<CardAgent>>),
    /// A pull request of the card's agent got its labels.
    MarkPrLabelled(CardId, String),
    /// Takes the card out of "Your turn" until its agent works again, or puts it back.
    DismissTurn(CardId, bool),
    /// The user has seen that its agent finished.
    MarkFinishRead(CardId),
    /// "Clear All" in Recently Finished.
    MarkAllFinishesRead,
    /// When threads last finished and were last looked at in T3.
    RecordVisits(Vec<Visit>),
}

/// When a thread's last run ended, and when the user last looked at it in T3.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Visit {
    pub thread: ThreadId,
    pub finished_at: Option<Timestamp>,
    pub visited_at: Option<Timestamp>,
}

impl CardCommand {
    pub(super) fn run(self, draft: &mut Draft<'_>) -> Result<Made, CommandError> {
        match self {
            Self::Add(card) => return add(draft, &card).map(Made::Card),
            Self::Edit(card, fields) => edit(draft, card, fields)?,
            Self::Move { card, to, by } => card_move::shift(draft, card, to, &by)?,
            Self::MoveToBoard { card, board } => {
                let card = draft.card(card)?;
                let (from, to) = (draft.board(card.board_id)?, draft.board(board)?);
                let moved = card.moved_to_board(from, to, &draft.work.cards, draft.now)?;
                draft.put(moved);
            }
            Self::Delete(card) => delete(draft, card)?,
            Self::CreateTicket(card) => create_ticket(draft, card)?,
            Self::LinkIssue {
                card,
                issue,
                use_ticket_title,
                board,
            } => link_issue(draft, card, &issue, use_ticket_title, board)?,
            Self::ImportIssue {
                board,
                issue,
                column,
            } => return import_issue(draft, board, &issue, column),
            Self::SetAutoMove(card, on) => set_auto_move(draft, card, on)?,
            Self::StopAutoMove(card) => draft.edit_card(card, |card| {
                card.moves_with_agent = false;
                card.auto_move_off_by_move = true;
            })?,
            Self::SetHandsOff(card, on) => set_hands_off(draft, card, on)?,
            Self::SetAgent(card, agent) => draft.edit_card(card, |card| {
                let agent = agent.map(|a| *a);
                if let (Some(old), Some(new)) = (&card.agent, &agent)
                    && old.thread_id != new.thread_id
                {
                    let history = &card.past_thread_ids;
                    card.past_thread_ids =
                        threads::remember(&old.thread_id, history, &new.thread_id);
                }
                card.agent = agent;
            })?,
            Self::MarkPrLabelled(card, url) => draft.edit_card(card, |card| {
                if !card.labelled_prs.contains(&url) {
                    card.labelled_prs.push(url);
                }
            })?,
            Self::DismissTurn(card, dismissed) => draft.edit_card(card, |card| {
                if let Some(agent) = &mut card.agent {
                    agent.turn_dismissed = dismissed;
                }
            })?,
            Self::MarkFinishRead(card) => mark_finish_read(draft, card)?,
            Self::MarkAllFinishesRead => {
                let read = recently_finished(draft);
                for card in &read {
                    mark_finish_read(draft, *card)?;
                }
                return Ok(Made::Cards(read));
            }
            Self::RecordVisits(visits) => record_visits(&mut draft.work.cards, &visits),
        }
        Ok(Made::Nothing)
    }
}

/// A new card at the bottom of a column. The caller fills in the rest and adds it with [`insert`].
pub(super) fn new_card(
    draft: &mut Draft<'_>,
    board: BoardId,
    column: ColumnId,
    title: &str,
) -> Card {
    let id = CardId::random_from(draft.seed.bytes());
    let mut card = Card::new(id, board, column, title, draft.now);
    card.sort_order = place::bottom(draft.work.cards.on(board), column);
    card
}

/// Adds a card. `local_only` counts only on a Linear board; without it, the next sync makes an issue.
pub(super) fn insert(
    draft: &mut Draft<'_>,
    mut card: Card,
    local_only: bool,
) -> Result<CardId, CommandError> {
    let board = draft.board(card.board_id)?;
    card.local_only = board.linear.is_some() && local_only;
    card.dirty = card.syncs_on(board);
    let id = card.id;
    draft.work.cards.push(card);
    Ok(id)
}

fn add(draft: &mut Draft<'_>, new: &CardDraft) -> Result<CardId, CommandError> {
    let title = new.title.trim();
    if title.is_empty() {
        return Err(CommandError::NoTitle);
    }
    let mut columns = draft.board(new.board)?.columns.iter();
    if columns.all(|c| c.id != new.column) {
        return Err(CommandError::ColumnGone);
    }
    let mut card = new_card(draft, new.board, new.column, title);
    card.notes.clone_from(&new.notes);
    card.priority = new.priority;
    insert(draft, card, new.local_only)
}

fn edit(draft: &mut Draft<'_>, id: CardId, fields: Vec<CardField>) -> Result<(), CommandError> {
    let old = draft.card(id)?;
    let mut card = old.clone();
    for field in fields {
        match field {
            CardField::Title(title) => {
                card.title = title::typed(&title).ok_or(CommandError::NoTitle)?;
            }
            CardField::Notes(notes) => card.notes = notes,
            CardField::NotesFromTool(notes) => {
                card.notes = notes;
                card.allow_slash_passthrough = false;
            }
            CardField::Priority(priority) => card.priority = priority,
            CardField::Due(due) => card.due_date = due,
            CardField::Labels(labels) => card.labels = labels,
            CardField::PrLabels(names) => {
                card.pr_label_override = names.map(labels::normalize);
                card.pr_labels.clear();
            }
            CardField::T3(workspace) => card.t3 = workspace,
            CardField::Rex(workspace) => card.rex = workspace,
            CardField::Mission(mission) => {
                if let Some(mission) = mission {
                    draft.mission(card.board_id, mission)?;
                }
                card.mission_id = mission;
            }
            CardField::TitleFollowsThread(on) => card.title_follows_thread = on,
        }
    }
    let content = |c: &Card| (c.title.clone(), c.notes.clone(), c.priority, c.due_date);
    if content(old) != content(&card) {
        card.updated_at = draft.now;
        card.dirty |= card.syncs_on(draft.board(card.board_id)?);
    }
    draft.put(card);
    Ok(())
}

fn delete(draft: &mut Draft<'_>, id: CardId) -> Result<(), CommandError> {
    let card = draft.card(id)?.clone();
    // A ticket the user removes from a Due Today board stays off it.
    if let Some(issue) = card.linear_issue()
        && let Some(day) = &mut draft.board_mut(card.board_id)?.due_today
        && !day.dismissed_issue_ids.contains(&issue.issue_id)
    {
        day.dismissed_issue_ids.push(issue.issue_id.clone());
    }
    if card.linear.is_some() && !card.local_only {
        draft.edit_card(id, |c| c.pending_archive = true)?;
    } else {
        draft.work.cards.remove(id);
    }
    Ok(())
}

fn create_ticket(draft: &mut Draft<'_>, id: CardId) -> Result<(), CommandError> {
    let now = draft.now;
    let card = draft.card(id)?;
    let is_linear = draft.board(card.board_id)?.linear.is_some();
    if !is_linear || !card.local_only || card.linear.is_some() || card.pending_archive {
        return Err(CommandError::NotATicketToBe);
    }
    draft.edit_card(id, |card| {
        card.local_only = false;
        card.dirty = true;
        card.updated_at = now;
    })
}

fn is_being_archived(cards: &Cards, issue: &LinearIssueId, but: Option<CardId>) -> bool {
    let syncs = |c: &Card| c.linear.as_ref().is_some_and(|l| l.issue_id == *issue);
    let mut others = cards.iter().filter(|c| Some(c.id) != but);
    others.any(|c| c.pending_archive && syncs(c))
}

/// The card that syncs with an issue, on any board.
fn syncing<'c>(cards: &'c Cards, issue: &LinearIssueId, but: Option<CardId>) -> Option<&'c Card> {
    let syncs = |c: &&Card| c.linear.as_ref().is_some_and(|l| l.issue_id == *issue);
    cards.iter().filter(|c| Some(c.id) != but).find(syncs)
}

/// The card on a board that syncs with an issue or refers to it.
fn having<'c>(
    cards: &'c Cards,
    board: BoardId,
    issue: &LinearIssueId,
    but: Option<CardId>,
) -> Option<&'c Card> {
    let has = |c: &&Card| c.linear_issue().is_some_and(|l| l.issue_id == *issue);
    let here = |c: &&Card| !c.pending_archive && Some(c.id) != but;
    cards.on(board).iter().filter(here).find(has)
}

fn link_issue(
    draft: &mut Draft<'_>,
    id: CardId,
    issue: &IssueDetail,
    use_ticket_title: bool,
    to: Option<BoardId>,
) -> Result<(), CommandError> {
    let card = draft.card(id)?;
    if card.pending_archive {
        return Err(CommandError::CardGone);
    }
    let cards = &draft.work.cards;
    let current = draft.board(card.board_id)?;
    let board: &Board = match to.filter(|to| *to != current.id) {
        Some(to) => {
            let target = draft.board(to)?;
            if target.linear.is_none() {
                return Err(CommandError::CannotSyncThere(target.name.clone()));
            }
            target
        }
        None => current,
    };
    let name = || issue.identifier.clone();
    if is_being_archived(cards, &issue.id, Some(id)) {
        return Err(CommandError::BeingArchived(name()));
    }
    let there = |place: String, other: &Card| CommandError::AlreadyOnBoard {
        issue: name(),
        place,
        card: other.title.clone(),
    };
    if board.linear.is_none() {
        let linked = import::referenced(card, issue, use_ticket_title, draft.now)?;
        if let Some(other) = having(cards, board.id, &issue.id, Some(id)) {
            return Err(there("this board".to_owned(), other));
        }
        draft.put(linked);
        return Ok(());
    }
    let moved = card.moved(current, board, cards, draft.now)?;
    let top = |column| place::top(cards.on(board.id), column, Some(id));
    let linked = import::linked(
        &moved,
        issue,
        board,
        use_ticket_title,
        top,
        draft.now,
        draft.zone,
    )?;
    if let Some(other) = syncing(cards, &issue.id, Some(id)) {
        if other.board_id != board.id {
            return Err(CommandError::SyncsElsewhere {
                issue: name(),
                board: draft.board(other.board_id)?.name.clone(),
                card: other.title.clone(),
            });
        }
        let place = if board.id == current.id {
            "this board".to_owned()
        } else {
            format!("\"{}\"", board.name)
        };
        return Err(there(place, other));
    }
    draft.put(linked);
    Ok(())
}

fn import_issue(
    draft: &mut Draft<'_>,
    board: BoardId,
    issue: &IssueDetail,
    column: Option<ColumnId>,
) -> Result<Made, CommandError> {
    let id = CardId::random_from(draft.seed.bytes());
    let cards = &draft.work.cards;
    let board = draft.board(board)?;
    if let Some(card) = having(cards, board.id, &issue.id, None) {
        return Ok(Made::AlreadyThere(card.id));
    }
    if is_being_archived(cards, &issue.id, None) {
        return Err(CommandError::BeingArchived(issue.identifier.clone()));
    }
    // Sync finds cards by issue across boards, so a second one that syncs would fight the first.
    if board.linear.is_some()
        && let Some(other) = syncing(cards, &issue.id, None)
    {
        return Err(CommandError::ImportSyncsElsewhere {
            issue: issue.identifier.clone(),
            board: draft.board(other.board_id)?.name.clone(),
        });
    }
    let placing = Placing {
        id,
        column,
        sort_order: 0.0,
        now: draft.now,
    };
    let mut card = import::card_from_issue(issue, board, placing, draft.zone)?;
    card.sort_order = place::bottom(cards.on(board.id), card.column_id);
    draft.work.cards.push(card);
    Ok(Made::Card(id))
}

fn set_auto_move(draft: &mut Draft<'_>, id: CardId, on: bool) -> Result<(), CommandError> {
    let card = draft.card(id)?.clone();
    let behind = card
        .pinned_linear_column(draft.board(card.board_id)?)
        .map(|c| c.id);
    draft.edit_card(id, |card| {
        card.moves_with_agent = on;
        card.auto_move_off_by_move = false;
        if let Some(issue) = card.linear.as_mut().filter(|_| on) {
            issue.pinned_state_id = None;
        }
    })?;
    if !on {
        return Ok(());
    }
    // Catches up with what Linear did while the card stood still.
    match behind {
        Some(column) => {
            let by = By::Other("turning auto-move back on (follows Linear)".to_owned());
            card_move::shift(draft, id, MoveTo::Column(column), &by)
        }
        None => Ok(()),
    }
}

fn set_hands_off(draft: &mut Draft<'_>, id: CardId, on: bool) -> Result<(), CommandError> {
    let card = draft.card(id)?;
    if card.hands_off == on {
        return Ok(());
    }
    let board = card.board_id;
    let mut urls = Vec::new();
    draft.edit_card(id, |card| {
        card.hands_off = on;
        if let Some(agent) = card.agent.as_mut().filter(|_| on) {
            agent.nudge = None;
            for pr in &agent.pull_requests {
                urls.extend(PrId::parse(&pr.url).map(|id| id.url()));
                urls.push(pr.url.clone());
            }
        }
    })?;
    let mut watches = 0;
    if on {
        let watched = &mut draft.board_mut(board)?.watched_prs;
        let before = watched.len();
        watched.retain(|w| match w.card_id {
            Some(card) => card != id,
            None => !urls.contains(&w.url),
        });
        watches = before - watched.len();
    }
    draft.errands.push(Errand::HandsOff {
        card: id,
        on,
        watches,
    });
    Ok(())
}

fn mark_finish_read(draft: &mut Draft<'_>, id: CardId) -> Result<(), CommandError> {
    let now = draft.now;
    draft.edit_card(id, |card| {
        if let Some(agent) = &mut card.agent {
            agent.finish_acked_at = Some(now);
        }
    })
}

fn recently_finished(draft: &Draft<'_>) -> Vec<CardId> {
    let work = &draft.work;
    let mut out = Vec::new();
    for board in &work.boards {
        let facts = crate::query::facts(work, board, Seen::at(draft.now));
        let on = board.with(&facts);
        let here = work.cards.on(board.id).iter();
        let finished =
            here.filter(|c| AgentGroup::of(c, on, draft.now) == Some(AgentGroup::RecentlyFinished));
        out.extend(finished.map(|c| c.id));
    }
    out
}

fn record_visits(cards: &mut Cards, visits: &[Visit]) {
    let seen = cards.iter().filter_map(|card| {
        let agent = card.agent.as_ref()?;
        let visit = visits.iter().find(|v| v.thread == agent.thread_id)?;
        let is_new = (agent.last_finished_at, agent.last_visited_at)
            != (visit.finished_at, visit.visited_at);
        is_new.then_some((card.id, visit))
    });
    for (card, visit) in seen.collect::<Vec<_>>() {
        cards.edit(card, |card| {
            if let Some(agent) = &mut card.agent {
                agent.last_finished_at = visit.finished_at;
                agent.last_visited_at = visit.visited_at;
            }
        });
    }
}
