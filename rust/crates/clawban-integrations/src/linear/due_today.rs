//! The board of the user's Linear tickets due on one day: what it is called, its columns, and which tickets are missing
//! from it. When to look for new ones is the engine's.

use std::collections::BTreeMap;

use clawban_domain::board::column::{Column, ColumnRole, LinearStateKind};
use clawban_domain::board::workspace::{
    ByRole, RexCliChoice, RexWorkspace, T3Workspace, ThreadModel,
};
use clawban_domain::board::{Board, BoardIcon, DueTodayLink, PERSONAL_COLUMNS};
use clawban_domain::card::Card;
use clawban_domain::ids::{BoardId, CardId, ColumnId, LinearIssueId, LinearTeamId};
use clawban_domain::time::Timestamp;

use super::dates::{Day, LocalTime};
use super::import::{Placing, card_from_issue};
use super::model::{IssueDetail, WorkflowState};
use super::{LinearApi, LinearError};

/// Every day board starts with this icon.
pub const ICON: &str = "📅";

/// Sixteen random bytes for each new id.
pub type NewIds<'a> = &'a mut dyn FnMut() -> [u8; 16];

/// Why no board was built.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum DueTodayError {
    #[error("No open tickets assigned to you are due today.")]
    NothingDue,
}

/// "Due Thu, Dec 10". A day that can't be read is today.
pub fn board_name(day: &str) -> String {
    day.parse::<Day>()
        .map_or("Due Today".to_owned(), |day| format!("Due {}", day.short()))
}

/// Where a new board's agents work.
#[derive(Clone, Debug, PartialEq)]
pub enum Workspace {
    T3(T3Workspace),
    Rex(RexWorkspace),
}

/// What the user asked for. The empty parts come from an earlier day board, or the board named "Misc".
#[derive(Clone, Debug)]
pub struct Request {
    pub day: Day,
    pub include_overdue: bool,
    pub name: Option<String>,
    /// What the captain should do with the day's tickets.
    pub instructions: Option<String>,
    pub workspace: Option<Workspace>,
    pub models: ByRole<ThreadModel>,
    pub rex_models: ByRole<RexCliChoice>,
}

impl Request {
    /// The open tickets due on `day` and nothing special.
    pub fn new(day: Day) -> Self {
        Self {
            day,
            include_overdue: false,
            name: None,
            instructions: None,
            workspace: None,
            models: ByRole::default(),
            rex_models: ByRole::default(),
        }
    }
}

/// What Linear says is due.
#[derive(Clone, Debug, Default)]
pub struct Due {
    pub issues: Vec<IssueDetail>,
    /// The states of the tickets' teams, which become a new board's columns.
    pub states: BTreeMap<LinearTeamId, Vec<WorkflowState>>,
}

/// Asks Linear what is due. The states are only needed for a new board; without them it gets plain columns.
pub fn fetch(
    api: &dyn LinearApi,
    day: Day,
    include_overdue: bool,
    for_new_board: bool,
) -> Result<Due, LinearError> {
    let issues = api.due_issues(day, include_overdue)?;
    let mut teams: Vec<_> = issues.iter().map(|i| i.team.id.clone()).collect();
    teams.sort();
    teams.dedup();
    let states = if for_new_board {
        api.team_states(&teams).unwrap_or_default()
    } else {
        BTreeMap::new()
    };
    Ok(Due { issues, states })
}

fn merged<T: Clone>(over: &ByRole<T>, under: Option<&ByRole<T>>) -> Option<ByRole<T>> {
    let pick = |role: fn(&ByRole<T>) -> &Option<T>| {
        role(over)
            .clone()
            .or_else(|| under.and_then(|u| role(u).clone()))
    };
    let out = ByRole {
        captain: pick(|r| &r.captain),
        minion: pick(|r| &r.minion),
        agent: pick(|r| &r.agent),
    };
    let is_empty = out.captain.is_none() && out.minion.is_none() && out.agent.is_none();
    (!is_empty).then_some(out)
}

fn trimmed(text: Option<&String>) -> Option<String> {
    let text = text.map(|t| t.trim().to_owned());
    text.filter(|t| !t.is_empty())
}

/// A new day board without cards.
pub fn new_board(
    request: &Request,
    states: &BTreeMap<LinearTeamId, Vec<WorkflowState>>,
    boards: &[Board],
    ids: NewIds<'_>,
    now: Timestamp,
) -> Board {
    let day = request.day.to_string();
    let from = inherited_board(boards, &day);
    let mut columns = columns(states.values(), ids);
    if columns.is_empty() {
        let plain = PERSONAL_COLUMNS.iter();
        columns = plain
            .map(|(name, role)| Column::new(ColumnId::random_from(ids()), *name, *role))
            .collect();
    }
    let name = trimmed(request.name.as_ref()).unwrap_or_else(|| board_name(&day));
    let mut board = Board::new(BoardId::random_from(ids()), name, columns, now);
    "calendar.badge.clock".clone_into(&mut board.symbol);
    board.icon = Some(BoardIcon::Emoji(ICON.to_owned()));
    board.due_today = Some(DueTodayLink {
        day,
        include_overdue: request.include_overdue,
        dismissed_issue_ids: Vec::new(),
    });
    board.captain_instructions = trimmed(request.instructions.as_ref());
    let old_models = from.and_then(|b| b.models.as_ref());
    let old_rex = from.and_then(|b| b.rex.as_ref());
    let old_rex_models = old_rex.and_then(|r| r.models.as_ref());
    board.models = merged(&request.models, old_models);
    match &request.workspace {
        Some(Workspace::T3(t3)) => board.t3 = Some(t3.clone()),
        Some(Workspace::Rex(rex)) => {
            // Models asked for, over the workspace's own, over the earlier board's.
            let own = merged(&rex.models.clone().unwrap_or_default(), old_rex_models);
            board.rex = Some(RexWorkspace {
                models: merged(&request.rex_models, own.as_ref()),
                ..rex.clone()
            });
            // The earlier board's T3 models mean nothing there.
            board.models = merged(&request.models, None);
        }
        None => {
            board.t3 = from.and_then(|b| b.t3.clone());
            board.rex = old_rex.map(|rex| RexWorkspace {
                models: merged(&request.rex_models, old_rex_models),
                ..rex.clone()
            });
        }
    }
    board
}

/// Columns that copy Linear's workflow states: every name the teams use once, in workflow order.
fn columns<'s>(
    teams: impl Iterator<Item = &'s Vec<WorkflowState>>,
    ids: NewIds<'_>,
) -> Vec<Column> {
    let mut states: Vec<WorkflowState> = Vec::new();
    for state in teams.flatten() {
        let name = state.state.name.to_lowercase();
        let seen = states
            .iter_mut()
            .find(|s| s.state.name.to_lowercase() == name);
        match seen {
            Some(seen) => seen.color = seen.color.or(state.color),
            None => states.push(state.clone()),
        }
    }
    states.sort_by(|a, b| {
        let rank = |s: &WorkflowState| match s.state.kind {
            LinearStateKind::Triage => 0,
            LinearStateKind::Backlog => 1,
            LinearStateKind::Unstarted => 2,
            LinearStateKind::Started => 3,
            LinearStateKind::Completed => 4,
            LinearStateKind::Canceled => 5,
            LinearStateKind::Other => 6,
        };
        let by_position = a.position.total_cmp(&b.position);
        rank(a).cmp(&rank(b)).then(by_position)
    });
    let columns = states.into_iter().map(|s| {
        let role = s.state.role();
        Column {
            color_hex: s.color,
            color_from_linear: s.color.is_some(),
            hidden: role == ColumnRole::Canceled,
            ..Column::new(ColumnId::random_from(ids()), s.state.name, role)
        }
    });
    columns.collect()
}

/// The column a ticket belongs in: the one named like its state, else the first shown with the state's role.
fn column_for(issue: &IssueDetail, board: &Board) -> Option<ColumnId> {
    let name = issue.state.name.to_lowercase();
    let role = issue.state.role();
    let columns = board.columns.iter();
    let named = columns.clone().find(|c| c.name.to_lowercase() == name);
    named
        .or_else(|| columns.clone().find(|c| c.role == role && !c.hidden))
        .map(|c| c.id)
}

/// The board a new day takes its workspace and models from: the latest other day's, else "Misc".
fn inherited_board<'b>(boards: &'b [Board], day: &str) -> Option<&'b Board> {
    let usable = boards.iter().filter(|b| b.t3.is_some() || b.rex.is_some());
    let day_of = |b: &&Board| b.due_today.as_ref().map(|d| d.day.clone());
    let earlier = usable
        .clone()
        .filter(|b| day_of(b).is_some_and(|d| d != day))
        .max_by_key(day_of);
    earlier.or_else(|| usable.clone().find(|b| b.name.to_lowercase() == "misc"))
}

fn issue_of(card: &Card) -> Option<&LinearIssueId> {
    card.linear_issue().map(|l| &l.issue_id)
}

/// A ticket due on the board's day that isn't on it.
#[derive(Clone, Debug, PartialEq)]
pub struct Missing {
    pub issue: IssueDetail,
    /// The user deleted it from the board earlier.
    pub was_removed: bool,
}

/// The tickets that aren't on `board`.
pub fn missing(board: &Board, cards: &[Card], issues: Vec<IssueDetail>) -> Vec<Missing> {
    let dismissed = board.due_today.as_ref().map(|d| &d.dismissed_issue_ids);
    let has = |id: &LinearIssueId| {
        let mut here = cards.iter().filter(|c| c.board_id == board.id);
        here.any(|c| !c.pending_archive && issue_of(c) == Some(id))
    };
    let out = issues.into_iter().filter(|i| !has(&i.id));
    out.map(|issue| Missing {
        was_removed: dismissed.is_some_and(|d| d.contains(&issue.id)),
        issue,
    })
    .collect()
}

/// Which tickets [`add`] takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Take {
    /// Not those the user deleted from the board.
    New,
    /// All of them: the user picked them.
    Chosen,
}

/// New cards for the tickets that aren't on `board`, most urgent first, below what is there. Ones the user had deleted
/// and now chose are no longer marked as such.
pub fn add(
    board: &mut Board,
    cards: &[Card],
    issues: &[IssueDetail],
    take: Take,
    ids: NewIds<'_>,
    now: Timestamp,
    zone: &dyn LocalTime,
) -> Vec<Card> {
    let here = || cards.iter().filter(|c| c.board_id == board.id);
    let dismissed = |id| {
        let day = board.due_today.as_ref();
        day.is_some_and(|d| d.dismissed_issue_ids.contains(id))
    };
    let mut fresh: Vec<_> = issues
        .iter()
        .filter(|i| here().all(|c| issue_of(c) != Some(&i.id)))
        .filter(|i| take == Take::Chosen || !dismissed(&i.id))
        .collect();
    fresh.sort_by_key(|i| (i.priority.rank(), &i.identifier));
    let last = here().map(|c| c.sort_order + 1.0).fold(0.0, f64::max);
    let mut added: Vec<Card> = Vec::new();
    for issue in fresh {
        let placing = Placing {
            id: CardId::random_from(ids()),
            column: column_for(issue, board),
            sort_order: added.last().map_or(last, |c| c.sort_order + 1.0),
            now,
        };
        added.extend(card_from_issue(issue, board, placing, zone));
    }
    if let Some(day) = &mut board.due_today {
        day.dismissed_issue_ids
            .retain(|id| added.iter().all(|c| issue_of(c) != Some(id)));
    }
    added
}

/// What a refresh did.
#[derive(Clone, Debug)]
pub struct Refreshed {
    /// The day's board, new or as it was.
    pub board: Board,
    pub was_created: bool,
    /// The cards to put on it.
    pub added: Vec<Card>,
    /// How many tickets are due.
    pub total: usize,
}

impl Refreshed {
    /// Start a captain: the board is new, there are instructions for it and somewhere for it to work.
    pub const fn wants_captain(&self) -> bool {
        let board = &self.board;
        self.was_created
            && board.captain.is_none()
            && board.captain_instructions.is_some()
            && (board.t3.is_some() || board.rex.is_some())
    }

    /// "Built Due Thu, Dec 10 with 3 tickets."
    pub fn summary(&self) -> String {
        match (self.was_created, self.added.len()) {
            (true, count) => format!("Built {} with {count} tickets.", self.board.name),
            (false, 0) => "Up to date.".to_owned(),
            (false, count) => format!("Added {count} new tickets."),
        }
    }
}

/// The board for a day in `boards`.
pub fn board_for(boards: &[Board], day: Day) -> Option<&Board> {
    let day = day.to_string();
    let mut boards = boards.iter();
    boards.find(|b| b.due_today.as_ref().is_some_and(|d| d.day == day))
}

/// Builds the day's board, or adds newly due tickets to it.
pub fn refresh(
    request: &Request,
    due: &Due,
    boards: &[Board],
    cards: &[Card],
    ids: NewIds<'_>,
    now: Timestamp,
    zone: &dyn LocalTime,
) -> Result<Refreshed, DueTodayError> {
    let existing = board_for(boards, request.day).cloned();
    if existing.is_none() && due.issues.is_empty() {
        return Err(DueTodayError::NothingDue);
    }
    let was_created = existing.is_none();
    let mut board = existing.unwrap_or_else(|| new_board(request, &due.states, boards, ids, now));
    let added = add(&mut board, cards, &due.issues, Take::New, ids, now, zone);
    Ok(Refreshed {
        board,
        was_created,
        added,
        total: due.issues.len(),
    })
}

#[cfg(test)]
#[path = "due_today_tests.rs"]
mod tests;
