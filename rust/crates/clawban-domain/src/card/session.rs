//! Cards made from a prompt or from a session that is already running.

use super::Card;
use crate::agent_runtime::{RexAgentRef, RuntimeKind};
use crate::board::Board;
use crate::board::column::{Column, ColumnRole};
use crate::board::workspace::{RexWorkspace, T3Project, T3Workspace};
use crate::ids::{ColumnId, ProjectId};

/// Longest title made from a prompt.
const TITLE_LIMIT: usize = 80;

/// The board Rex sessions land on when no board was picked.
pub const REX_BOARD: &str = "Rex Sessions";

/// A quick task's title: the prompt's first line with a letter or number in it, else its first line with anything.
pub fn title_from(prompt: &str) -> String {
    let lines = || prompt.lines().map(str::trim).filter(|l| !l.is_empty());
    // A pasted block opens with a bare ``` fence, which says nothing.
    let line = lines()
        .find(|l| l.contains(char::is_alphanumeric))
        .or_else(|| lines().next())
        .unwrap_or_default();
    crate::chat::text::cap(line, TITLE_LIMIT)
}

/// The project a new quick task starts with: the board's last one, else the board's own, else the first.
pub fn default_project<'p>(board: &Board, projects: &'p [T3Project]) -> Option<&'p T3Project> {
    let known = |id: &ProjectId| projects.iter().find(|p| p.id == *id);
    let last = board.last_task_project_id.as_ref().and_then(known);
    last.or_else(|| board.t3.as_ref().and_then(|t| known(&t.project_id)))
        .or_else(|| projects.first())
}

/// The column a new session's card goes in: the one asked for, else In Progress, else To Do, else the first.
pub fn column(board: &Board, asked: Option<ColumnId>) -> Option<&Column> {
    board
        .columns
        .iter()
        .find(|c| Some(c.id) == asked)
        .or_else(|| board.column_for(ColumnRole::InProgress))
        .or_else(|| board.column_for(ColumnRole::Todo))
        .or_else(|| board.columns.first())
}

/// Whether an agent gets a worktree of its own: what was asked, else what the workspace says. Never outside a git repo.
pub const fn uses_worktree(asked: Option<bool>, project_folder: bool, is_repo: bool) -> bool {
    let wanted = match asked {
        Some(asked) => asked,
        None => !project_folder,
    };
    is_repo && wanted
}

/// Where a card's agent works: the card's own workspace, else its board's.
#[derive(Clone, Copy, Debug)]
pub struct Workspace<'a> {
    pub t3: Option<&'a T3Workspace>,
    pub rex: Option<&'a RexWorkspace>,
    pub runtime: RuntimeKind,
    board: Option<&'a Board>,
}

impl<'a> Workspace<'a> {
    pub fn of(card: &'a Card, board: Option<&'a Board>) -> Self {
        let running = card.agent.as_ref().map(|a| a.effective_runtime());
        Self {
            t3: card.t3.as_ref().or(board.and_then(|b| b.t3.as_ref())),
            rex: card.rex.as_ref().or(board.and_then(|b| b.rex.as_ref())),
            runtime: running
                .or_else(|| card.effective_runtime())
                .or(board.map(Board::effective_runtime))
                .unwrap_or(RuntimeKind::T3),
            board,
        }
    }

    /// The folder it works from.
    pub fn root(&self) -> Option<&'a str> {
        let t3 = self.t3.map(|t| t.workspace_root.as_str());
        let rex = self.rex.map(|r| r.repo_path.as_str());
        match self.runtime {
            RuntimeKind::T3 => t3.or(rex),
            RuntimeKind::Rex => rex.or(t3),
        }
    }

    /// The card moves between columns as its agent works.
    pub fn auto_moves(&self) -> bool {
        match self.runtime {
            RuntimeKind::T3 => self.t3.is_some_and(|t| t.auto_move_cards),
            RuntimeKind::Rex => self.rex.is_some_and(|r| r.auto_move_cards),
        }
    }

    /// A run that ends well without a pull request still moves the card to In Review.
    pub fn moves_to_review_on_finish(&self) -> bool {
        match self.runtime {
            RuntimeKind::T3 => {
                let board = self.board.and_then(|b| b.t3.as_ref());
                [self.t3, board]
                    .iter()
                    .flatten()
                    .any(|t| t.move_to_review_on_finish)
            }
            RuntimeKind::Rex => {
                let board = self.board.and_then(|b| b.rex.as_ref());
                [self.rex, board]
                    .iter()
                    .flatten()
                    .any(|r| r.move_to_review_on_finish)
            }
        }
    }
}

/// What names a Rex pane isn't something Rex would write.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("Invalid Rex id: {0}")]
pub struct InvalidRexId(pub String);

/// Checks the ids that name a Rex pane before they're saved or reach a command line: `session:`, `window:` or `block:`
/// and up to 64 lowercase hex digits and dashes.
pub fn check_rex_pane(pane: &RexAgentRef) -> Result<(), InvalidRexId> {
    let ids = [
        (pane.session_id.as_str(), "session:"),
        (pane.window_id.as_str(), "window:"),
        (pane.block_id.as_str(), "block:"),
    ];
    for (id, prefix) in ids {
        let ok = id.strip_prefix(prefix).is_some_and(|rest| {
            (1..=64).contains(&rest.len())
                && rest
                    .bytes()
                    .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f' | b'-'))
        });
        if !ok {
            return Err(InvalidRexId(id.to_owned()));
        }
    }
    Ok(())
}

/// `path` starts at the root and can be passed to another program.
pub fn is_safe_path(path: &str) -> bool {
    path.starts_with('/') && !path.contains('\0')
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent_runtime::{RexCli, WorktreeKind};
    use crate::board::fixtures::{T0, board_id, card_in, column as new_column, personal_board};

    fn project(id: &str) -> T3Project {
        T3Project {
            id: id.into(),
            title: id.to_owned(),
            workspace_root: format!("/nonexistent/{id}"),
        }
    }

    fn link(id: &str) -> T3Workspace {
        T3Workspace::for_project(&project(id), None, None)
    }

    #[test]
    fn quick_task_title() {
        assert_eq!(
            title_from("Fix the login bug\nIt fails on Safari."),
            "Fix the login bug"
        );
        assert_eq!(title_from("\n\n   Bump deps  \nmore"), "Bump deps");
        assert_eq!(title_from("   \n "), "");
        assert_eq!(
            title_from("```\nDeploy Bot [12:54 PM]\nMerges blocked"),
            "Deploy Bot [12:54 PM]"
        );
        assert_eq!(title_from("```"), "```");
        let long = title_from(&"word ".repeat(40));
        assert!(long.chars().count() <= 80 && long.ends_with('…'), "{long}");
        assert_eq!(title_from(&"a".repeat(80)), "a".repeat(80));
    }

    #[test]
    fn quick_task_default_project() {
        let mut board = personal_board("B");
        let projects = [project("p-repo"), project("p-other")];
        let picked = |board: &Board| {
            default_project(board, &projects)
                .unwrap()
                .id
                .as_str()
                .to_owned()
        };
        assert_eq!(picked(&board), "p-repo", "the first");
        assert_eq!(default_project(&board, &[]), None);
        board.t3 = Some(link("p-other"));
        assert_eq!(picked(&board), "p-other", "the board's");
        board.last_task_project_id = Some("p-repo".into());
        assert_eq!(picked(&board), "p-repo", "the last used");
        board.last_task_project_id = Some("gone".into());
        assert_eq!(picked(&board), "p-other", "the last used is gone");
    }

    #[test]
    fn effective_project_prefers_card() {
        let mut board = personal_board("B");
        let mut card = card_in(&board, ColumnRole::Todo, "C");
        let project = |card: &Card, board: Option<&Board>| {
            let t3 = Workspace::of(card, board).t3;
            t3.map(|t| t.project_id.as_str().to_owned())
        };
        assert_eq!(project(&card, Some(&board)), None);
        board.t3 = Some(link("p-repo"));
        assert_eq!(project(&card, Some(&board)).as_deref(), Some("p-repo"));
        card.t3 = Some(link("p-other"));
        assert_eq!(project(&card, Some(&board)).as_deref(), Some("p-other"));
        assert_eq!(project(&card, None).as_deref(), Some("p-other"));
    }

    #[test]
    fn a_session_goes_in_progress_else_to_do_else_first() {
        let columns = vec![
            new_column("Backlog", ColumnRole::Backlog),
            new_column("Next", ColumnRole::Todo),
            new_column("Later", ColumnRole::Todo),
        ];
        let mut board = Board::new(board_id(), "NoDoing", columns, T0);
        let backlog = board.columns[0].id;
        assert_eq!(column(&board, None).unwrap().name, "Next");
        assert_eq!(column(&board, Some(backlog)).unwrap().name, "Backlog");
        board.columns.truncate(1);
        assert_eq!(column(&board, None).unwrap().name, "Backlog");
        board.columns.clear();
        assert_eq!(column(&board, None), None);
    }

    #[test]
    fn an_agent_gets_a_worktree_unless_the_workspace_says_not_to() {
        assert!(uses_worktree(None, false, true));
        assert!(!uses_worktree(None, true, true), "the project folder");
        assert!(
            uses_worktree(Some(true), true, true),
            "asked for this agent"
        );
        assert!(!uses_worktree(Some(false), false, true));
        assert!(!uses_worktree(Some(true), false, false), "not a git repo");
    }

    #[test]
    fn rex_ids_and_paths_are_checked() {
        let pane = |session: &str| RexAgentRef {
            agent_id: "cb_1".into(),
            session_id: session.into(),
            window_id: "window:ab-1".into(),
            block_id: "block:ab-2".into(),
            cli: RexCli::Claude,
            model: None,
            worktree_kind: WorktreeKind::None,
            pane_count: None,
        };
        assert_eq!(check_rex_pane(&pane("session:ab-0")), Ok(()));
        for bad in [
            "ab-0",
            "session:",
            "session:AB",
            "session:a;b",
            "window:ab-0",
        ] {
            assert_eq!(check_rex_pane(&pane(bad)), Err(InvalidRexId(bad.into())));
        }
        assert!(is_safe_path("/tmp/repo"));
        assert!(!is_safe_path("tmp/repo") && !is_safe_path("/tmp\0/repo"));
    }
}
