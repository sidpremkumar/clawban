//! Turning one issue into a card, or attaching it to a card that has none.
//!
//! On a Linear board of the issue's team the card links through `Card::linear` and syncs. On a personal board it links
//! through `Card::imported_from`, which nothing syncs. Whether the issue already has a card is the store's to check.

use clawban_domain::board::column::ColumnRole;
use clawban_domain::board::{Board, LinearLink};
use clawban_domain::card::{Card, LinearIssueLink};
use clawban_domain::ids::{CardId, ColumnId};
use clawban_domain::time::Timestamp;
use url::Url;

use super::dates::LocalTime;
use super::model::{IssueDetail, IssueHit};
use super::sync::columns::enter_column;
use super::urls::is_identifier;

/// Why an issue can't become, or join, a card.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ImportError {
    #[error(
        "{issue} is in team {team}, but this board syncs {board_team}. Import it onto a {team} board or a personal board."
    )]
    ImportTeam {
        issue: String,
        team: String,
        board_team: String,
    },
    #[error(
        "{issue} isn't in this board's project ({project}), so the next sync would drop it. Add it to the project in \
         Linear, or import it onto a personal board."
    )]
    ImportProject { issue: String, project: String },
    #[error(
        "{issue} is in team {team}, but this board syncs {board_team}. Only {board_team} tickets can be linked here."
    )]
    LinkTeam {
        issue: String,
        team: String,
        board_team: String,
    },
    #[error(
        "{issue} isn't in this board's project ({project}), so the next sync would drop it. Add it to the project in \
         Linear first."
    )]
    LinkProject { issue: String, project: String },
    #[error("This card is already linked to {0}.")]
    AlreadyLinked(String),
    #[error(
        "Only cards on a Linear board can be linked to a Linear ticket. Import the issue as a card instead."
    )]
    NotALinearBoard,
    #[error("Board \"{0}\" has no columns yet.")]
    NoColumns(String),
}

/// Notes on a personal board are cut to this many characters; the full text stays in Linear.
pub const NOTES_LIMIT: usize = 4000;

/// The identifier ("ENG-123") in what the user typed: an identifier in any case, or an issue's address. `None` for
/// anything else, which is text to search for.
pub fn parse_reference(input: &str) -> Option<String> {
    let text = input.trim();
    if is_identifier(text) {
        return Some(text.to_uppercase());
    }
    let url = if text.contains("://") {
        Url::parse(text)
    } else {
        Url::parse(&format!("https://{text}"))
    };
    let url = url.ok()?;
    let host = url.host_str()?;
    if host != "linear.app" && !host.ends_with(".linear.app") {
        return None;
    }
    let mut parts = url.path_segments()?.skip_while(|p| *p != "issue").skip(1);
    let id = parts.next()?;
    is_identifier(id).then(|| id.to_uppercase())
}

/// A description as notes, cut to `limit` characters at a line or word break, with a pointer to the full text.
pub fn notes(description: &str, url: &str, limit: usize) -> String {
    let text = description.trim();
    let Some((end, _)) = text.char_indices().nth(limit) else {
        return text.to_owned();
    };
    let head = &text[..end];
    let cut = head.rfind('\n').or_else(|| head.rfind(' '));
    let kept = cut
        .map(|at| &head[..at])
        .filter(|kept| kept.chars().count() > limit / 2)
        .unwrap_or(head);
    format!(
        "{}\n\n… (cut short; the full description is in Linear: {url})",
        kept.trim()
    )
}

/// Why an issue can't sync on a Linear board.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutOfScope {
    Team,
    Project,
}

/// Whether `issue` is outside the team or project a board syncs.
pub fn scope_problem(issue: &IssueDetail, link: &LinearLink) -> Option<OutOfScope> {
    if link.team_id != issue.team.id {
        Some(OutOfScope::Team)
    } else if link.project_id.is_some() && link.project_id != issue.project {
        Some(OutOfScope::Project)
    } else {
        None
    }
}

/// Whether a search result could be on a board syncing `link`. One that names no team passes: the full issue is checked
/// before anything changes.
pub fn in_scope(hit: &IssueHit, link: &LinearLink) -> bool {
    let team_fits = hit.team.as_ref().is_none_or(|t| *t == link.team_id);
    let project_fits = match (&link.project_id, &hit.project) {
        (Some(wanted), Some(project)) => wanted == project,
        (Some(_), None) => hit.team.is_none(),
        (None, _) => true,
    };
    team_fits && project_fits
}

/// The board that would sync `issue`: one limited to its project if there is one, else the first of its team.
pub fn syncing_board<'b>(issue: &IssueDetail, boards: &'b [Board]) -> Option<&'b Board> {
    let mut matching = boards.iter().filter(|b| {
        let link = b.linear.as_ref();
        link.is_some_and(|l| scope_problem(issue, l).is_none())
    });
    let limited = |b: &&Board| b.linear.as_ref().is_some_and(|l| l.project_id.is_some());
    matching.clone().find(limited).or_else(|| matching.next())
}

fn link_to(issue: &IssueDetail) -> LinearIssueLink {
    LinearIssueLink {
        remote_updated_at: issue.updated_at,
        assignee: issue.assignee.clone(),
        ..LinearIssueLink::new(issue.id.clone(), &issue.identifier, &issue.url)
    }
}

fn state_column(issue: &IssueDetail, board: &Board) -> Option<ColumnId> {
    let state = Some(&issue.state.id);
    let mut columns = board.columns.iter();
    columns
        .find(|c| c.linear_state_id.as_ref() == state)
        .map(|c| c.id)
}

fn project_name(link: &LinearLink) -> String {
    link.project_name
        .clone()
        .unwrap_or("its project".to_owned())
}

/// What a new card gets besides what the issue says.
#[derive(Clone, Copy, Debug)]
pub struct Placing {
    pub id: CardId,
    /// `None` is the board's To Do column.
    pub column: Option<ColumnId>,
    pub sort_order: f64,
    pub now: Timestamp,
}

/// A new card for `issue` on `board`. A Linear board must sync the issue, and the card goes to its state's column
/// whatever was asked for.
pub fn card_from_issue(
    issue: &IssueDetail,
    board: &Board,
    placing: Placing,
    zone: &dyn LocalTime,
) -> Result<Card, ImportError> {
    let columns = &board.columns;
    let asked = placing
        .column
        .filter(|id| columns.iter().any(|c| c.id == *id));
    let shown = || columns.iter().find(|c| !c.hidden).or(columns.first());
    let fallback = asked.or_else(|| {
        let todo = board.column_for(ColumnRole::Todo).or_else(shown);
        todo.map(|c| c.id)
    });
    let column = state_column(issue, board)
        .filter(|_| board.linear.is_some())
        .or(fallback)
        .ok_or_else(|| ImportError::NoColumns(board.name.clone()))?;
    let mut card = Card::new(placing.id, board.id, column, &issue.title, placing.now);
    if let Some(link) = &board.linear {
        match scope_problem(issue, link) {
            Some(OutOfScope::Team) => {
                return Err(ImportError::ImportTeam {
                    issue: issue.identifier.clone(),
                    team: issue.team.name.clone(),
                    board_team: link.team_name.clone(),
                });
            }
            Some(OutOfScope::Project) => {
                return Err(ImportError::ImportProject {
                    issue: issue.identifier.clone(),
                    project: project_name(link),
                });
            }
            None => {}
        }
        // The full text: a later push sends the notes back to Linear.
        card.notes.clone_from(&issue.description);
        card.linear = Some(link_to(issue));
    } else {
        card.notes = notes(&issue.description, &issue.url, NOTES_LIMIT);
        card.imported_from = Some(link_to(issue));
    }
    card.priority = issue.priority;
    card.labels.clone_from(&issue.labels);
    card.due_date = issue.due.map(|d| d.noon(zone));
    card.parent_identifier = issue.parent.as_ref().map(|p| p.identifier.clone());
    card.sort_order = placing.sort_order;
    Ok(card)
}

/// `card`, on the Linear board `board` with no issue yet, linked to `issue`. It takes everything from the issue, and its
/// title when `use_ticket_title`, so nothing has to be pushed. `top` is the sort order for the top of a column.
pub fn linked(
    card: &Card,
    issue: &IssueDetail,
    board: &Board,
    use_ticket_title: bool,
    top: impl Fn(ColumnId) -> f64,
    now: Timestamp,
    zone: &dyn LocalTime,
) -> Result<Card, ImportError> {
    if let Some(link) = card.linear_issue() {
        return Err(ImportError::AlreadyLinked(link.identifier.clone()));
    }
    let link = board.linear.as_ref().ok_or(ImportError::NotALinearBoard)?;
    match scope_problem(issue, link) {
        Some(OutOfScope::Team) => {
            return Err(ImportError::LinkTeam {
                issue: issue.identifier.clone(),
                team: issue.team.name.clone(),
                board_team: link.team_name.clone(),
            });
        }
        Some(OutOfScope::Project) => {
            return Err(ImportError::LinkProject {
                issue: issue.identifier.clone(),
                project: project_name(link),
            });
        }
        None => {}
    }
    let mut card = card.clone();
    card.linear = Some(link_to(issue));
    card.local_only = false;
    card.dirty = false;
    if use_ticket_title {
        take_title(&mut card, issue);
    }
    card.notes.clone_from(&issue.description);
    card.priority = issue.priority;
    card.due_date = issue.due.map(|d| d.noon(zone));
    card.labels.clone_from(&issue.labels);
    card.parent_identifier = issue.parent.as_ref().map(|p| p.identifier.clone());
    card.parent_card_id = None;
    if let Some(column) = state_column(issue, board).filter(|c| *c != card.column_id) {
        let by = "linking the Linear ticket (its status)";
        enter_column(&mut card, board, column, top(column), by, now);
    }
    card.updated_at = now;
    Ok(card)
}

/// `card`, on a personal board, with `issue` attached for reference. Nothing syncs there, so it keeps what it says; it
/// takes the ticket's title only when `use_ticket_title`.
pub fn referenced(
    card: &Card,
    issue: &IssueDetail,
    use_ticket_title: bool,
    now: Timestamp,
) -> Result<Card, ImportError> {
    if let Some(link) = card.linear_issue() {
        return Err(ImportError::AlreadyLinked(link.identifier.clone()));
    }
    let mut card = card.clone();
    card.imported_from = Some(link_to(issue));
    if let Some(parent) = &issue.parent {
        card.parent_identifier = Some(parent.identifier.clone());
        card.parent_card_id = None;
    }
    if use_ticket_title {
        take_title(&mut card, issue);
    }
    card.updated_at = now;
    Ok(card)
}

fn take_title(card: &mut Card, issue: &IssueDetail) {
    card.title.clone_from(&issue.title);
    // The thread's title would replace the ticket's, and push it to Linear.
    card.title_follows_thread = false;
}

#[cfg(test)]
#[path = "import_tests.rs"]
mod tests;
