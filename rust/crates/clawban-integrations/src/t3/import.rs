//! Importing a T3 thread the user started in T3 Code as a card: which threads to offer, and where they land. The thread
//! itself is never renamed or messaged.

use std::collections::HashMap;

use clawban_domain::agent_runtime::RuntimeKind;
use clawban_domain::board::Board;
use clawban_domain::board::column::{Column, ColumnRole};
use clawban_domain::board::workspace::T3Project;
use clawban_domain::card::Card;
use clawban_domain::card::agent::CardAgent;
use clawban_domain::card::title::stripped;
use clawban_domain::ids::{BoardId, CardId, ColumnId, ThreadId};
use clawban_domain::search::fuzzy::{Query, STRONG};
use clawban_domain::time::Timestamp;
use url::Url;

use super::cli::ThreadSummary;

/// Where a thread already is in Clawban.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Claim<'a> {
    /// It is the board's captain or minion, which can't be imported.
    Coordinator(&'a Board),
    /// It is the agent of a card.
    Card { card: CardId, board: &'a Board },
}

/// A thread's id without the `prefix:` T3 puts on some, to compare by.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ThreadKey(String);

impl From<&ThreadId> for ThreadKey {
    fn from(id: &ThreadId) -> Self {
        let id = id.as_str().trim();
        let bare = id.rsplit(':').find(|part| !part.is_empty()).unwrap_or(id);
        Self(bare.to_lowercase())
    }
}

/// The thread meant by `text`: its id, or a link to it.
pub fn thread_reference(text: &str) -> Option<ThreadId> {
    let text = text.trim();
    let url = Url::parse(text)
        .ok()
        .filter(|url| url.scheme().starts_with("http"));
    let id = match &url {
        Some(url) => {
            let parts: Vec<_> = url.path_segments()?.filter(|p| !p.is_empty()).collect();
            let named = parts.iter().position(|part| *part == "threads");
            let named = named.and_then(|at| parts.get(at + 1));
            named.or(parts.last()).copied().unwrap_or_default()
        }
        None => text,
    };
    (!id.is_empty()).then(|| ThreadId::from(id))
}

/// Every T3 thread Clawban already holds: the coordinators of `boards`, and the agents of `cards` that aren't being
/// deleted.
pub fn claims<'a>(boards: &'a [Board], cards: &[Card]) -> HashMap<ThreadKey, Claim<'a>> {
    let by_id: HashMap<BoardId, &Board> = boards.iter().map(|board| (board.id, board)).collect();
    let on_cards = cards.iter().filter_map(|card| {
        let agent = card.agent.as_ref().filter(|_| !card.pending_archive)?;
        let claim = Claim::Card {
            card: card.id,
            board: by_id.get(&card.board_id)?,
        };
        let is_t3 = agent.effective_runtime() == RuntimeKind::T3;
        is_t3.then(|| (ThreadKey::from(&agent.thread_id), claim))
    });
    let coordinators = boards.iter().flat_map(|board| {
        let captain = board.captain.as_ref().map(|captain| &captain.thread);
        let minion = board.minion.as_ref().map(|minion| &minion.thread);
        let threads = [captain, minion].into_iter().flatten();
        threads
            .filter(|thread| thread.effective_runtime() == RuntimeKind::T3)
            .map(move |thread| {
                (
                    ThreadKey::from(&thread.thread_id),
                    Claim::Coordinator(board),
                )
            })
    });
    // A coordinator wins over a card with the same thread.
    on_cards.chain(coordinators).collect()
}

/// A thread offered for import.
#[derive(Clone, Debug, PartialEq)]
pub struct ImportRow<'a> {
    pub thread: &'a ThreadSummary,
    pub project: Option<&'a T3Project>,
    /// The card it is on already, and that card's board. Picking the row shows that card.
    pub on_card: Option<(CardId, &'a Board)>,
}

/// The threads to offer, last active first. Coordinators and threads that another thread started are left out.
pub fn rows<'a>(
    threads: &'a [ThreadSummary],
    projects: &'a [T3Project],
    claims: &HashMap<ThreadKey, Claim<'a>>,
) -> Vec<ImportRow<'a>> {
    let mut threads: Vec<_> = threads.iter().filter(|t| t.parent.is_none()).collect();
    threads.sort_by_key(|thread| std::cmp::Reverse(thread.updated_at));
    let row = |thread: &'a ThreadSummary| {
        let on_card = match claims.get(&ThreadKey::from(&thread.id)) {
            Some(Claim::Coordinator(_)) => return None,
            Some(Claim::Card { card, board }) => Some((*card, *board)),
            None => None,
        };
        let project = thread.project.as_ref();
        Some(ImportRow {
            thread,
            project: project.and_then(|id| projects.iter().find(|p| p.id == *id)),
            on_card,
        })
    };
    threads.into_iter().filter_map(row).collect()
}

impl ImportRow<'_> {
    /// Every word of `query` is in the title, the project's name, the status or the id.
    pub fn matches(&self, query: &str) -> bool {
        let fields = [
            self.thread.title.as_str(),
            self.project.map_or("", |project| &project.title),
            self.thread.status.as_str(),
            self.thread.id.as_str(),
        ];
        let contains =
            |field: &&str, word: &Query| word.score(field).is_some_and(|score| score >= STRONG);
        query
            .split_whitespace()
            .filter_map(Query::new)
            .all(|word| fields.iter().any(|field| contains(field, &word)))
    }
}

/// The column the thread's state suggests: working or waiting on the user is In Progress, an open pull request In
/// Review, every one merged Done, and otherwise To Do.
pub fn suggested_role(thread: &ThreadSummary) -> ColumnRole {
    let agent = agent(thread, Timestamp::from_unix(0));
    if agent.is_live() {
        ColumnRole::InProgress
    } else if agent.open_pr_count() > 0 {
        ColumnRole::Review
    } else if agent.all_prs_done() {
        ColumnRole::Done
    } else {
        ColumnRole::Todo
    }
}

/// The column to import the thread to: the one the user picked if `board` has it, else the suggested one. A board
/// without In Review uses In Progress for it, and one with neither its To Do, else its first shown column.
pub fn column<'b>(
    thread: &ThreadSummary,
    board: &'b Board,
    picked: Option<ColumnId>,
) -> Option<&'b Column> {
    let picked = picked.and_then(|id| board.columns.iter().find(|column| column.id == id));
    let role = suggested_role(thread);
    let in_review = (role == ColumnRole::Review).then_some(ColumnRole::InProgress);
    let mut roles = [Some(role), in_review, Some(ColumnRole::Todo)]
        .into_iter()
        .flatten();
    picked
        .or_else(|| roles.find_map(|role| board.column_for(role)))
        .or_else(|| board.columns.iter().find(|column| !column.hidden))
        .or(board.columns.first())
}

/// The card's agent, filled in from the list so the first refresh sees no changes. The user started this thread, so
/// Clawban neither marks its title nor limits its tools.
pub fn agent(thread: &ThreadSummary, now: Timestamp) -> CardAgent {
    CardAgent {
        link: thread.link.clone(),
        pull_requests: thread.pull_requests.clone(),
        updated_at: thread.updated_at,
        settled: thread.settled == Some(true),
        thread_title: Some(thread.title.clone()),
        launched_by_clawban: Some(false),
        ..CardAgent::new(
            thread.id.clone(),
            thread.status,
            thread.created_at.unwrap_or(now),
        )
    }
}

/// The card's notes: where it came from, so an issue made of it isn't empty.
pub fn notes(thread: &ThreadSummary) -> String {
    match &thread.link {
        Some(link) => format!("Imported from T3: {link}"),
        None => format!("Imported from T3: thread {}", thread.id),
    }
}

/// The card's title: the thread's, without Clawban's mark.
pub fn card_title(thread: &ThreadSummary) -> &str {
    match stripped(&thread.title) {
        "" => "Untitled T3 session",
        title => title,
    }
}

#[cfg(test)]
mod tests;
