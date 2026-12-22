//! A board's Inbox: what its minion has for the user, and what became of it.
//!
//! An answer has to reach the minion first, so sending it is the caller's job
//! ([`clawban_domain::inbox::messages`] has the words); then it gives the command that notes it.

use std::collections::BTreeSet;

use clawban_domain::board::Board;
use clawban_domain::ids::{BoardId, InboxItemId};
use clawban_domain::inbox::InboxItem;
use clawban_domain::inbox::messages::Responder;
use clawban_domain::time::Timestamp;

use super::{CommandError, Made};
use crate::engine::Draft;

/// How many resolved items a board keeps; the oldest go.
pub const RESOLVED_LIMIT: usize = 50;

/// What happened to some items.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InboxMark {
    /// They went to the captain in a digest.
    Digested(Digest),
    /// The captain finished a run after it got them, and left them for the user.
    Reviewed,
    /// The user got a notification.
    Notified,
    /// The captain was asked to bring them up with the user, who had its chat open.
    Presented,
    /// The user said something elsewhere that may answer them.
    UserSpoke,
}

/// Which time a digest had them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Digest {
    First,
    /// The user asked to send them again: the captain's review counts from now.
    Again,
    /// Clawban sent them again by itself, which it does once.
    AgainByItself,
}

#[derive(Clone, Debug)]
pub enum InboxCommand {
    Add {
        board: BoardId,
        item: Box<InboxItem>,
    },
    /// Resolves an open item with the answer the minion got.
    Answer {
        board: BoardId,
        item: InboxItemId,
        answer: String,
        by: Responder,
    },
    /// Resolves an open item without an answer.
    Dismiss {
        board: BoardId,
        item: InboxItemId,
        by: Responder,
    },
    /// The minion took its item back, with the reason. A captain that had heard of it hears that too.
    Withdraw {
        board: BoardId,
        item: InboxItemId,
        why: String,
    },
    /// "Discuss with captain": still open, but out of the user's count while the captain holds it.
    Hold {
        board: BoardId,
        item: InboxItemId,
        held: bool,
    },
    Mark {
        board: BoardId,
        items: BTreeSet<InboxItemId>,
        what: InboxMark,
    },
}

impl InboxCommand {
    pub(super) fn run(self, draft: &mut Draft<'_>) -> Result<Made, CommandError> {
        let now = draft.now;
        match self {
            Self::Add { board, item } => {
                let id = item.id.clone();
                draft.board_mut(board)?.inbox.push(*item);
                return Ok(Made::InboxItem(id));
            }
            Self::Answer {
                board,
                item,
                answer,
                by,
            } => {
                let words: Vec<_> = answer.split_whitespace().collect();
                if words.is_empty() {
                    return Err(CommandError::NoAnswer);
                }
                let answer = words.join(" ");
                let resolution = match by {
                    Responder::User => answer,
                    Responder::Captain => format!("Captain: {answer}"),
                };
                resolve(draft.board_mut(board)?, &item, resolution, now)?;
            }
            Self::Dismiss { board, item, by } => {
                let resolution = match by {
                    Responder::User => "Dismissed",
                    Responder::Captain => "Captain dismissed it",
                };
                resolve(draft.board_mut(board)?, &item, resolution.to_owned(), now)?;
            }
            Self::Withdraw { board, item, why } => {
                let board = draft.board_mut(board)?;
                let known = open(board, &item)?;
                if known.digested_at.is_some() || known.is_held() {
                    known.withdrawn_unheard_at = Some(now);
                }
                resolve(board, &item, why, now)?;
            }
            Self::Hold { board, item, held } => {
                let board = draft.board_mut(board)?;
                if held && board.captain.is_none() {
                    return Err(CommandError::NoCaptain);
                }
                let item = open(board, &item)?;
                if item.is_held() != held {
                    item.discussed_at = held.then_some(now);
                }
            }
            Self::Mark { board, items, what } => {
                let inbox = &mut draft.board_mut(board)?.inbox;
                for item in inbox.iter_mut().filter(|i| items.contains(&i.id)) {
                    mark(item, what, now);
                }
            }
        }
        Ok(Made::Nothing)
    }
}

fn open<'b>(board: &'b mut Board, id: &InboxItemId) -> Result<&'b mut InboxItem, CommandError> {
    let mut items = board.inbox.iter_mut();
    let found = items.find(|i| i.id == *id && i.is_open());
    found.ok_or(CommandError::ItemGone)
}

fn resolve(
    board: &mut Board,
    id: &InboxItemId,
    resolution: String,
    now: Timestamp,
) -> Result<(), CommandError> {
    let item = open(board, id)?;
    item.resolved_at = Some(now);
    item.resolution = Some(resolution);
    let mut resolved: Vec<_> = board.inbox.iter().filter(|i| !i.is_open()).collect();
    resolved.sort_by_key(|i| i.resolved_at);
    let extra = resolved.len().saturating_sub(RESOLVED_LIMIT);
    let old: BTreeSet<_> = resolved[..extra].iter().map(|i| i.id.clone()).collect();
    board.inbox.retain(|i| !old.contains(&i.id));
    Ok(())
}

fn mark(item: &mut InboxItem, what: InboxMark, now: Timestamp) {
    match what {
        InboxMark::Digested(digest) => {
            if item.digested_at.is_none() || digest != Digest::First {
                item.digested_at = Some(now);
            }
            if digest == Digest::AgainByItself {
                item.auto_resent_at.get_or_insert(now);
            }
            item.withdrawn_unheard_at = None;
        }
        InboxMark::Reviewed if item.is_open() && !item.is_held() => {
            item.reviewed_at.get_or_insert(now);
        }
        InboxMark::Notified => {
            item.notified_at.get_or_insert(now);
        }
        InboxMark::Presented => {
            item.presented_at.get_or_insert(now);
        }
        InboxMark::UserSpoke if item.is_open() => item.user_spoke_at = Some(now),
        InboxMark::Reviewed | InboxMark::UserSpoke => {}
    }
}
