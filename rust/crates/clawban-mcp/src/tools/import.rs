//! Cards for what is there already: a Linear issue, a T3 thread, a Rex pane.

use clawban_domain::agent_runtime::{RexAgentRef, RexCli, WorktreeKind};
use clawban_domain::board::Board;
use clawban_domain::board::link::DeepLink;
use clawban_domain::board::workspace::T3Workspace;
use clawban_domain::card::threads::{self, Claim};
use clawban_domain::ids::{AgentId, CardId, ColumnId, RexBlockId, RexSessionId, RexWindowId};
use clawban_domain::pr::link::linear_identifier;
use clawban_engine::command::{
    CardCommand, CommandError, RexSession, SessionCommand, SessionOptions,
};
use clawban_engine::for_mcp::Inspection;
use serde::{Deserialize, Serialize};

use super::config::cli;
use super::lookup::{LookupError, column, given};
use super::refusal::Refusal;
use super::show::CardInfo;
use super::{Answer, Ask, Tool, ToolError};

impl Ask<'_> {
    /// The board to import to: the one `text` means, else the caller's own, else the one open in the app.
    fn board_to_fill(&self, text: Option<&str>) -> Result<&Board, ToolError> {
        let own = self.guard.caller.who.board();
        let window = self.wiring.window.as_ref();
        let open = || own.or_else(|| window?.board());
        if text.is_none()
            && let Some(board) = open().and_then(|id| self.view.board(id))
        {
            self.guard.board(board.id)?;
            return Ok(board);
        }
        self.board_in_scope(text)
    }

    /// The name of the column a card is in now.
    fn column_of(&self, card: CardId) -> String {
        let view = self.engine.view();
        let name = view.card(card).and_then(|card| {
            let mut columns = view.board(card.board_id)?.columns.iter();
            columns.find(|c| c.id == card.column_id)
        });
        name.map_or_else(String::new, |c| c.name.clone())
    }

    /// The card without its notes, as it is now.
    fn imported(&self, card: CardId) -> Result<CardInfo, CommandError> {
        let info = CardInfo::now(card, &self.engine.view(), self);
        info.map(CardInfo::without_notes)
            .ok_or(CommandError::CardGone)
    }
}

fn asked_column(text: Option<&str>, board: &Board) -> Result<Option<ColumnId>, LookupError> {
    let text = given(text);
    text.map(|text| column(Some(text), board).map(|c| c.id))
        .transpose()
}

pub(super) struct ImportLinearIssue;

#[derive(Deserialize)]
pub(super) struct IssueArgs {
    issue: Option<String>,
    board: Option<String>,
    column: Option<String>,
}

#[derive(Serialize)]
pub(super) struct ImportedIssue {
    board: String,
    added: bool,
    card: CardInfo,
}

impl Tool for ImportLinearIssue {
    type Args = IssueArgs;
    type Output = ImportedIssue;

    fn run(args: IssueArgs, ask: &Ask<'_>) -> Result<Answer<ImportedIssue>, ToolError> {
        let text = given(args.issue.as_deref()).ok_or(Refusal::NoIssue)?;
        let named = linear_identifier(text).ok_or_else(|| Refusal::NotAnIssue(text.to_owned()))?;
        let board = ask.board_to_fill(args.board.as_deref())?;
        // Looked at before Linear is asked. A Linear board places the card by the issue's state.
        let column = asked_column(args.column.as_deref(), board)?;
        let issue = ask.linear()?.issue(&named, false).map_err(Refusal::from)?;
        let identifier = issue.identifier.clone();
        let import = CardCommand::ImportIssue {
            board: board.id,
            issue: Box::new(issue),
            column,
        };
        let made = ask.engine.apply(import)?.made;
        let id = made.card().ok_or(CommandError::CardGone)?;
        let added = matches!(made, clawban_engine::command::Made::Card(_));
        let (name, link) = (&board.name, DeepLink::Card(id).markdown());
        let said = if added {
            let after = if board.linear.is_some() {
                "It syncs with Linear like the board's other cards."
            } else {
                "It stays local: edits don't sync and deleting it doesn't touch Linear."
            };
            let column = ask.column_of(id);
            format!("Imported {identifier} to \"{name}\" · {column}. {link}\n{after}")
        } else {
            format!("{identifier} is already on \"{name}\"; nothing added. {link}")
        };
        let card = CardInfo::now(id, &ask.engine.view(), ask).ok_or(CommandError::CardGone)?;
        let board = board.name.clone();
        Ok(Answer::Fenced(said, ImportedIssue { board, added, card }))
    }
}

pub(super) struct ImportT3Thread;

#[derive(Deserialize)]
pub(super) struct ThreadArgs {
    thread: Option<String>,
    board: Option<String>,
    column: Option<String>,
    hands_off: Option<bool>,
    create_linear_issue: Option<bool>,
}

#[derive(Serialize)]
pub(super) struct ImportedThread {
    #[serde(flatten)]
    card: CardInfo,
    thread_id: String,
}

impl Tool for ImportT3Thread {
    type Args = ThreadArgs;
    type Output = ImportedThread;

    fn run(args: ThreadArgs, ask: &Ask<'_>) -> Result<Answer<ImportedThread>, ToolError> {
        let wanted = given(args.thread.as_deref()).and_then(threads::reference);
        let wanted = wanted.ok_or(Refusal::NoThread)?;
        let board = ask.board_to_fill(args.board.as_deref())?;
        let column = asked_column(args.column.as_deref(), board)?;
        let key = threads::key(&wanted);
        // Looked at before T3 is asked, which takes a while.
        let work = ask.view.workspace();
        match threads::claims(&work.boards, &work.cards).remove(&key) {
            Some(Claim::Coordinator { board }) => {
                return Err(Refusal::ThreadCoordinates(wanted, board).into());
            }
            Some(Claim::Card { card, board }) => {
                let link = DeepLink::Card(card).markdown();
                return Err(Refusal::ThreadOnCard(wanted, board, card, link).into());
            }
            None => {}
        }

        let projects = ask.t3_projects()?;
        let lookups = &ask.engine.ports().lookups;
        let listing = lookups.t3_threads(&projects);
        let mut listed = listing.threads.into_iter();
        let Some(thread) = listed.find(|t| threads::key(&t.id) == key) else {
            let errors = listing.errors.iter();
            let errors: Vec<_> = errors
                .map(|(title, why)| format!("{title}: {why}"))
                .collect();
            return Err(Refusal::UnknownThread(wanted, errors).into());
        };
        let project = projects
            .iter()
            .find(|p| Some(&p.id) == thread.project.as_ref());
        let project = project.ok_or(Refusal::ThreadWithoutProject(wanted))?;
        let branch = lookups.default_branch(&project.workspace_root);
        let works_in = T3Workspace::for_project(project, board.t3.as_ref(), branch.as_deref());
        let (thread_id, hands_off) = (thread.id.to_string(), args.hands_off.unwrap_or(true));
        let import = SessionCommand::ImportThread {
            thread: Box::new(thread.into()),
            works_in: Some(works_in),
            board: board.id,
            options: SessionOptions {
                column,
                create_ticket: args.create_linear_issue,
            },
            hands_off,
        };
        let id = ask.engine.apply(import)?.made.card();
        let id = id.ok_or(CommandError::CardGone)?;

        let view = ask.engine.view();
        let card = view.card(id).ok_or(CommandError::CardGone)?;
        let mode = if hands_off {
            "as a hands-off card (the thread wasn't renamed or messaged)"
        } else {
            "managed by the board's captain (hands-off off; the thread wasn't renamed or messaged)"
        };
        let ticket = match (&board.linear, card.syncs_on(board)) {
            (None, _) => "",
            (Some(_), true) => " It becomes a Linear issue on the next sync.",
            (Some(_), false) => " It's local-only: no Linear issue.",
        };
        let said = format!(
            "Imported T3 thread \"{}\" to \"{}\" · {} {mode}.{ticket} {}",
            card.title,
            board.name,
            ask.column_of(id),
            DeepLink::Card(id).markdown()
        );
        let card = ask.imported(id)?;
        Ok(Answer::Fenced(said, ImportedThread { card, thread_id }))
    }
}

pub(super) struct ImportRexSession;

#[derive(Deserialize)]
pub(super) struct PaneArgs {
    session_id: Option<String>,
    window_id: Option<String>,
    block_id: Option<String>,
    board: Option<String>,
    column: Option<String>,
    title: Option<String>,
    cli: Option<String>,
    create_linear_issue: Option<bool>,
}

/// The pane to track: the block asked for, else the one in front in the window asked for, else in the session's.
fn pane_in(
    found: &Inspection,
    window: Option<RexWindowId>,
    block: Option<RexBlockId>,
    cli: RexCli,
) -> Result<(RexAgentRef, String), Refusal> {
    let session = || found.session.id.clone();
    let (window, block) = if let Some(block) = block {
        let window = found.window_of(&block);
        let window = window.ok_or_else(|| Refusal::NoBlock(block.clone(), session()))?;
        (window, block)
    } else {
        let by_id = |id: &RexWindowId| found.windows.iter().find(|w| w.id == *id);
        let chosen = match &window {
            Some(id) => by_id(id),
            None => (found.active_window.as_ref())
                .and_then(by_id)
                .or_else(|| found.windows.first()),
        };
        let front = chosen.and_then(|w| {
            let first = || w.blocks.first().map(|b| b.id.clone());
            Some((w, w.focused.clone().or_else(first)?))
        });
        front.ok_or_else(|| match window {
            Some(id) => Refusal::NoWindow(id, session()),
            None => Refusal::EmptySession(session()),
        })?
    };
    let title = match window.label.trim() {
        "" => &found.session.label,
        label => label,
    };
    let pane = RexAgentRef {
        // The engine makes up its own.
        agent_id: AgentId::new(""),
        session_id: session(),
        window_id: window.id.clone(),
        block_id: block,
        cli,
        model: None,
        worktree_kind: WorktreeKind::None,
        pane_count: u32::try_from(window.blocks.len()).ok(),
    };
    Ok((pane, title.to_owned()))
}

impl Tool for ImportRexSession {
    type Args = PaneArgs;
    type Output = CardInfo;

    fn run(args: PaneArgs, ask: &Ask<'_>) -> Result<Answer<CardInfo>, ToolError> {
        if !ask.engine.settings().rex.enabled {
            return Err(Refusal::RexIsOff.into());
        }
        let session = given(args.session_id.as_deref()).ok_or(Refusal::NoSession)?;
        let session = RexSessionId::new(session);
        let board = ask.board_to_fill(args.board.as_deref())?;
        let column = asked_column(args.column.as_deref(), board)?;
        let cli = given(args.cli.as_deref()).map(cli).transpose()?;
        // It checks the id's form before Rex sees it. A window and a block have to be ones the session has.
        let found = ask.engine.ports().lookups.rex_session(&session);
        let found = found.map_err(|why| Refusal::UnreadableSession(session, why.to_string()))?;
        let window = given(args.window_id.as_deref()).map(RexWindowId::new);
        let block = given(args.block_id.as_deref()).map(RexBlockId::new);
        let (pane, title) = pane_in(&found, window, block, cli.unwrap_or(RexCli::Claude))?;
        let block = pane.block_id.clone();
        let import = RexSession {
            pane,
            title: given(args.title.as_deref()).unwrap_or(&title).to_owned(),
            repo_path: None,
            board: Some(board.id),
            options: SessionOptions {
                column,
                create_ticket: args.create_linear_issue,
            },
        };
        let import = SessionCommand::ImportRex(Box::new(import));
        let id = ask.engine.apply(import)?.made.card();
        let id = id.ok_or(CommandError::CardGone)?;
        let said = format!(
            "Imported Rex pane {block} to \"{}\" · {}. {}",
            board.name,
            ask.column_of(id),
            DeepLink::Card(id).markdown()
        );
        Ok(Answer::Fenced(said, ask.imported(id)?))
    }
}
