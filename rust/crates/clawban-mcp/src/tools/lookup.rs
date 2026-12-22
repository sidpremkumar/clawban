//! Finds the board or card an agent means: by id, link, name, Linear identifier or pull request.

use std::cmp::Reverse;

use clawban_domain::board::Board;
use clawban_domain::board::column::{Column, ColumnRole};
use clawban_domain::board::link::DeepLink;
use clawban_domain::card::Card;
use clawban_domain::ids::{BoardId, CardId};
use clawban_domain::pr::link::GitHubRef;

use super::{Ask, ToolError};

/// Nothing, or more than one thing, is what the agent said.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub(crate) enum LookupError {
    #[error("Missing `board`. Pass a board id or name (see clawban_list_boards).")]
    MissingBoard,
    #[error("Several boards are named \"{0}\". Use the board id: {1}")]
    SameName(String, String),
    #[error("\"{0}\" matches several boards: {1}. Be more specific.")]
    SeveralBoards(String, String),
    #[error("Access denied or board \"{0}\" not found in caller's scope.")]
    NotInScope(String),
    #[error("No board \"{0}\". Boards: {1}.")]
    NoBoard(String, String),
    #[error("Caller's board no longer exists.")]
    OwnBoardGone,
    #[error(
        "Missing `card`. Pass a card id, Linear identifier (ENG-12), exact title, or a GitHub PR/branch URL."
    )]
    MissingCard,
    #[error("No column \"{name}\" on \"{board}\". Columns: {columns}.")]
    NoColumn {
        name: String,
        board: String,
        columns: String,
    },
    #[error("Board \"{0}\" has no columns yet{1}.")]
    NoColumns(String, &'static str),
    #[error("Several cards have an agent on {0}: {1}. Use the card id.")]
    SeveralOnRef(String, String),
    #[error("Several cards are titled \"{0}\". Use the card id: {1}")]
    SameTitle(String, String),
    #[error("No card \"{name}\"{on}. Use clawban_get_board to see card ids.{hint}")]
    NoCard {
        name: String,
        on: String,
        hint: &'static str,
    },
}

/// Letters without regard to case.
pub(super) fn is_same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

fn list<T>(items: &[T], say: impl Fn(&T) -> String) -> String {
    items.iter().map(say).collect::<Vec<_>>().join(", ")
}

fn quoted(boards: &[&Board]) -> String {
    list(boards, |b| format!("\"{}\"", b.name))
}

pub(super) fn given(text: Option<&str>) -> Option<&str> {
    text.map(str::trim).filter(|t| !t.is_empty())
}

/// Letters and digits only, without regard to case.
pub(super) fn plain(text: &str) -> String {
    let kept = text.chars().filter(|c| c.is_alphanumeric());
    kept.flat_map(char::to_lowercase).collect()
}

/// As agents and saved boards spell it.
const fn role_name(role: ColumnRole) -> &'static str {
    match role {
        ColumnRole::Triage => "triage",
        ColumnRole::Backlog => "backlog",
        ColumnRole::Todo => "todo",
        ColumnRole::InProgress => "inprogress",
        ColumnRole::Review => "review",
        ColumnRole::Done => "done",
        ColumnRole::Canceled => "canceled",
    }
}

fn role_named(name: &str) -> Option<ColumnRole> {
    let mut all = ColumnRole::ALL.into_iter();
    let is_named = |r: &ColumnRole| role_name(*r) == name || plain(r.label()) == name;
    all.find(is_named).or(match name {
        "doing" | "wip" | "started" => Some(ColumnRole::InProgress),
        "unstarted" => Some(ColumnRole::Todo),
        "completed" => Some(ColumnRole::Done),
        "cancelled" => Some(ColumnRole::Canceled),
        _ => None,
    })
}

/// The column `text` means: its id, its name or its role. Without one, where new cards go.
pub(super) fn column<'b>(text: Option<&str>, board: &'b Board) -> Result<&'b Column, LookupError> {
    let shown = || board.columns.iter().filter(|c| !c.hidden);
    let Some(text) = given(text) else {
        let usual = [ColumnRole::Todo, ColumnRole::Backlog];
        let usual = usual.into_iter().find_map(|r| board.column_for(r));
        return usual.or_else(|| shown().next()).ok_or_else(|| {
            let why = if board.linear.is_some() {
                " (Linear sync hasn't run; check the Linear connection in Settings)"
            } else {
                ""
            };
            LookupError::NoColumns(board.name.clone(), why)
        });
    };
    let id = text.parse().ok();
    let by_id = board.columns.iter().find(|c| Some(c.id) == id);
    let name = plain(text);
    by_id
        .or_else(|| board.columns.iter().find(|c| plain(&c.name) == name))
        .or_else(|| board.column_for(role_named(&name)?))
        .ok_or_else(|| LookupError::NoColumn {
            name: text.to_owned(),
            board: board.name.clone(),
            columns: list(&shown().collect::<Vec<_>>(), |c| c.name.clone()),
        })
}

impl Ask<'_> {
    /// The board a caller that is held to one is on.
    fn own_board(&self) -> Option<BoardId> {
        let caller = self.guard.caller;
        caller.who.board().filter(|_| caller.is_confined)
    }

    fn board_by_link(&self, text: &str) -> Option<&Board> {
        let of_card = |id: CardId| self.view.board(self.view.card(id)?.board_id);
        match DeepLink::parse(text)? {
            DeepLink::Board(id) | DeepLink::Captain(id) | DeepLink::Inbox(id) => {
                self.view.board(id)
            }
            DeepLink::Card(id) | DeepLink::AgentChat(id) => of_card(id),
            DeepLink::Mission(id) => self.view.mission(id).map(|(board, _)| board),
        }
    }

    /// The board `text` means. Whether the caller may touch it is still to be checked: [`Self::board_in_scope`] does
    /// both.
    fn find_board(&self, text: Option<&str>) -> Result<&Board, LookupError> {
        let text = given(text).ok_or(LookupError::MissingBoard)?;
        let by_id = || text.parse().ok().and_then(|id| self.view.board(id));
        if let Some(board) = self.board_by_link(text).or_else(by_id) {
            return Ok(board);
        }
        // Others' boards aren't even named to a caller that is held to its own.
        let own = self.own_board();
        let mut boards = self.view.boards();
        boards.retain(|b| own.is_none_or(|own| own == b.id));
        let named = |matches: &dyn Fn(&str) -> bool| -> Vec<&Board> {
            boards
                .iter()
                .copied()
                .filter(|b| matches(&b.name))
                .collect()
        };
        match named(&|name| is_same(name, text)).as_slice() {
            [] => {}
            [board] => return Ok(board),
            several => {
                let ids = list(several, |b| b.id.to_string());
                return Err(LookupError::SameName(text.to_owned(), ids));
            }
        }
        let part = text.to_lowercase();
        match named(&|name| name.to_lowercase().contains(&part)).as_slice() {
            [board] => Ok(board),
            _ if own.is_some() => Err(LookupError::NotInScope(text.to_owned())),
            [] if boards.is_empty() => Err(LookupError::NoBoard(text.to_owned(), "none".into())),
            [] => Err(LookupError::NoBoard(text.to_owned(), quoted(&boards))),
            several => Err(LookupError::SeveralBoards(text.to_owned(), quoted(several))),
        }
    }

    /// The board `text` means, when the caller may touch it.
    pub(super) fn board_in_scope(&self, text: Option<&str>) -> Result<&Board, ToolError> {
        let board = self.find_board(text)?;
        self.guard.board(board.id)?;
        Ok(board)
    }

    /// The board `text` means; without one, the caller's own.
    pub(super) fn board_or_own(&self, text: Option<&str>) -> Result<&Board, ToolError> {
        let own = self.guard.caller.who.board();
        if text.is_none()
            && let Some(board) = own.and_then(|id| self.view.board(id))
        {
            return Ok(board);
        }
        self.board_in_scope(text)
    }

    /// The board `text` means. Without one it is the board the caller works on, and an agent of no board has to say.
    pub(super) fn board_of_caller(&self, text: Option<&str>) -> Result<&Board, ToolError> {
        let own = self.guard.caller.who.board();
        match (given(text), own) {
            (None, Some(own)) => Ok(self.view.board(own).ok_or(LookupError::OwnBoardGone)?),
            (text, _) => self.board_in_scope(text),
        }
    }

    /// The card `card` means, on `board` if that is given, when the caller may touch it. A caller that is held to its
    /// board finds only cards there.
    pub(super) fn card_in_scope(
        &self,
        card: Option<&str>,
        board: Option<&str>,
    ) -> Result<&Card, ToolError> {
        let board = match (board, self.own_board()) {
            (Some(text), _) => Some(self.board_in_scope(Some(text))?),
            (None, Some(own)) => Some(self.view.board(own).ok_or(LookupError::OwnBoardGone)?),
            (None, None) => None,
        };
        let card = self.find_card(card, board)?;
        self.guard.card(card)?;
        Ok(card)
    }

    pub(super) fn find_card(
        &self,
        text: Option<&str>,
        board: Option<&Board>,
    ) -> Result<&Card, LookupError> {
        let text = given(text).ok_or(LookupError::MissingCard)?;
        let id = match DeepLink::parse(text) {
            Some(DeepLink::Card(id)) => Some(id),
            _ => text.parse().ok(),
        };
        let is_there = |c: &&Card| !c.pending_archive && board.is_none_or(|b| b.id == c.board_id);
        if let Some(card) = id.and_then(|id| self.view.card(id)).filter(is_there) {
            return Ok(card);
        }
        let all: Vec<&Card> = match board {
            Some(board) => self.view.cards_on(board.id).collect(),
            None => self.view.workspace().cards.iter().collect(),
        };
        let all: Vec<&Card> = all.into_iter().filter(is_there).collect();
        // The same issue can be on several boards: a "Due today" board is made each day.
        let about = |c: &&&Card| {
            c.linear_issue()
                .is_some_and(|l| is_same(&l.identifier, text))
        };
        let is_live = |c: &Card| {
            self.view
                .board(c.board_id)
                .is_some_and(|b| !b.is_completed())
        };
        let by_issue = all.iter().filter(about);
        if let Some(card) = by_issue.min_by_key(|c| Reverse((is_live(c), c.created_at))) {
            return Ok(card);
        }
        let on_github = GitHubRef::parse(text);
        if let Some(on_github) = &on_github {
            let found: Vec<_> = all.iter().filter(|c| on_github.matches(c)).collect();
            match found.as_slice() {
                [] => {}
                [card] => return Ok(card),
                several => {
                    let cards = list(several, |c| format!("\"{}\" ({})", c.title, c.id));
                    return Err(LookupError::SeveralOnRef(on_github.to_string(), cards));
                }
            }
        }
        let titled: Vec<_> = all.iter().filter(|c| is_same(&c.title, text)).collect();
        match titled.as_slice() {
            [card] => Ok(card),
            [] => Err(LookupError::NoCard {
                name: text.to_owned(),
                on: board.map_or_else(String::new, |b| format!(" on board \"{}\"", b.name)),
                hint: if on_github.is_some() {
                    " No card's agent has opened that PR or branch (only PRs Clawban has seen on an agent are searched)."
                } else {
                    ""
                },
            }),
            several => {
                let ids = list(several, |c| c.id.to_string());
                Err(LookupError::SameTitle(text.to_owned(), ids))
            }
        }
    }
}
