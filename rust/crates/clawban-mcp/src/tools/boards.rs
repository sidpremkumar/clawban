//! Reading boards and what they can be linked to.

use std::collections::BTreeMap;

use clawban_domain::board::link::DeepLink;
use serde::{Deserialize, Serialize};

use super::show::{BoardInfo, CardInfo, InboxInfo};
use super::{Answer, Ask, Tool, ToolError};

/// Takes no arguments; those that come along are ignored.
#[derive(Deserialize)]
pub(super) struct Nothing {}

pub(super) struct ListBoards;

#[derive(Serialize)]
pub(super) struct Boards {
    boards: Vec<Listed>,
}

#[derive(Serialize)]
struct Listed {
    #[serde(flatten)]
    board: BoardInfo,
    /// Left out unless it is.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    selected_in_app: bool,
}

impl Tool for ListBoards {
    type Args = Nothing;
    type Output = Boards;

    fn run(_: Nothing, ask: &Ask<'_>) -> Result<Answer<Boards>, ToolError> {
        let shown = ask.wiring.window.as_ref().and_then(|w| w.board());
        let boards = ask.view.boards().into_iter().map(|board| Listed {
            board: BoardInfo::of(board, &ask.view),
            selected_in_app: Some(board.id) == shown,
        });
        let boards: Vec<_> = boards.collect();
        let summary = format!("{} board(s).", boards.len());
        Ok(Answer::Fenced(summary, Boards { boards }))
    }
}

pub(super) struct GetBoard;

#[derive(Deserialize)]
pub(super) struct GetBoardArgs {
    board: Option<String>,
}

#[derive(Serialize)]
pub(super) struct WholeBoard {
    #[serde(flatten)]
    board: BoardInfo,
    columns: Vec<ColumnInfo>,
    inbox: Vec<InboxInfo>,
}

#[derive(Serialize)]
struct ColumnInfo {
    name: String,
    role: clawban_domain::board::column::ColumnRole,
    cards: Vec<CardInfo>,
}

impl Tool for GetBoard {
    type Args = GetBoardArgs;
    type Output = WholeBoard;

    fn run(args: GetBoardArgs, ask: &Ask<'_>) -> Result<Answer<WholeBoard>, ToolError> {
        let board = ask.board_or_own(args.board.as_deref())?;
        let shown = ask.view.board_columns(board.id, None);
        let (columns, mut relations) = shown.map_or_else(
            || (Vec::new(), BTreeMap::new()),
            |shown| (shown.columns, shown.relations),
        );
        let columns = columns.into_iter().filter(|c| !c.column.hidden);
        let columns = columns.map(|shown| ColumnInfo {
            name: shown.column.name.clone(),
            role: shown.column.role,
            cards: shown
                .cards
                .into_iter()
                .map(|c| CardInfo::of(c, board, relations.remove(&c.id), &ask.view, ask))
                .collect(),
        });
        let whole = WholeBoard {
            board: BoardInfo::of(board, &ask.view),
            columns: columns.collect(),
            inbox: board.open_inbox().map(|i| InboxInfo::of(i, ask)).collect(),
        };
        let link = DeepLink::Board(board.id).markdown();
        let summary = format!("Board \"{}\". {link}", board.name);
        Ok(Answer::Fenced(summary, whole))
    }
}

pub(super) struct ListRepos;

#[derive(Serialize)]
pub(super) struct Repos {
    repos: Vec<RepoInfo>,
}

#[derive(Serialize)]
struct RepoInfo {
    path: String,
    title: String,
    default_branch: String,
    clove_initialized: bool,
}

impl Tool for ListRepos {
    type Args = Nothing;
    type Output = Repos;

    fn run(_: Nothing, ask: &Ask<'_>) -> Result<Answer<Repos>, ToolError> {
        let settings = ask.engine.settings();
        let repos = settings.rex.local_repos.iter().map(|repo| RepoInfo {
            path: repo.path.clone(),
            title: repo.title.clone(),
            default_branch: repo.default_branch.clone(),
            clove_initialized: repo.uses_clove,
        });
        let repos: Vec<_> = repos.collect();
        let summary = format!("{} local repo(s).", repos.len());
        Ok(Answer::Fenced(summary, Repos { repos }))
    }
}
