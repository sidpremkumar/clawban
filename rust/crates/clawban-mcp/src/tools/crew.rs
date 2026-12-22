//! A board's captain and minion.

use clawban_domain::agent_runtime::RuntimeKind;
use clawban_domain::board::Board;
use clawban_domain::board::link::DeepLink;
use clawban_domain::coordinator::Captain;
use clawban_domain::ids::BoardId;
use clawban_engine::command::CoordinatorCommand;
use clawban_engine::crew::{start_captain, start_captain_with_minion};
use clawban_engine::outbound;
use serde::Deserialize;

use super::config::rex_choice;
use super::lookup::given;
use super::refusal::Refusal;
use super::show::BoardInfo;
use super::{Answer, Ask, Tool, ToolError};

impl Ask<'_> {
    /// Starts the board's captain, and a minion if it has none. Says what came of it.
    pub(super) fn start_crew(&self, board: BoardId) -> Result<String, Refusal> {
        let desk = self.engine.services().ok_or(Refusal::NoServices)?;
        let (captain, minion) = start_captain_with_minion(self.engine, &desk.tools.out, board);
        let mut said = match captain? {
            outbound::Answer::Done(thread) => format!("Started captain ({}).", thread.thread_id),
            outbound::Answer::DryRun => {
                super::dry_run("a captain and a minion would have been started")
            }
        };
        if let Some(why) = minion {
            said += &format!(" Minion didn't start: {why}");
        }
        Ok(said)
    }
}

pub(super) struct StartMate;

#[derive(Deserialize)]
pub(super) struct StartArgs {
    board: Option<String>,
}

impl Tool for StartMate {
    type Args = StartArgs;
    type Output = BoardInfo;

    fn run(args: StartArgs, ask: &Ask<'_>) -> Result<Answer<BoardInfo>, ToolError> {
        let board = ask.board_in_scope(args.board.as_deref())?;
        let link = DeepLink::Captain(board.id).markdown();
        if let (Some(captain), Some(minion)) = (&board.captain, &board.minion) {
            let said = format!(
                "Board \"{}\" already has a captain ({}) and minion ({}). {link}",
                board.name, captain.thread.thread_id, minion.thread.thread_id
            );
            return ask.board_now(board.id, said);
        }
        if board.t3.is_none() && board.rex.is_none() {
            return Err(Refusal::NowhereToWork(board.name.clone()).into());
        }
        let mut said = ask.start_crew(board.id)?;
        let view = ask.engine.view();
        let minion = view.board(board.id).and_then(|b| b.minion.as_ref());
        if let Some(minion) = minion {
            said += &format!(" Minion: {}.", minion.thread.thread_id);
        }
        ask.board_now(board.id, format!("\"{}\": {said} {link}", board.name))
    }
}

pub(super) struct SetMate;

#[derive(Deserialize)]
pub(super) struct SetArgs {
    board: Option<String>,
    thread_id: Option<String>,
    clear: Option<bool>,
    cli: Option<String>,
    model: Option<String>,
}

/// Takes the board's captain away.
fn clear(board: &Board, ask: &Ask<'_>) -> Result<Answer<BoardInfo>, ToolError> {
    ask.engine
        .apply(CoordinatorCommand::SetCaptain(board.id, None))?;
    let mut said = format!("Removed the captain from \"{}\".", board.name);
    let captain = board.captain.as_ref().map(|captain| &captain.thread);
    if let Some(captain) = captain.filter(|c| c.effective_runtime() == RuntimeKind::Rex) {
        let retired = ask.desk().map(|desk| desk.tools.out.retire(captain));
        // It is off the board whatever became of its pane.
        if let Ok(Err(why)) = retired {
            said += &format!(" Its pane couldn't be let go of: {why}.");
        }
    }
    let link = DeepLink::Board(board.id).markdown();
    ask.board_now(board.id, format!("{said} {link}"))
}

impl Tool for SetMate {
    type Args = SetArgs;
    type Output = BoardInfo;

    fn run(args: SetArgs, ask: &Ask<'_>) -> Result<Answer<BoardInfo>, ToolError> {
        let board = ask.board_in_scope(args.board.as_deref())?;
        let name = &board.name;
        if args.clear == Some(true) {
            return clear(board, ask);
        }
        let link = DeepLink::Captain(board.id).markdown();
        if let Some(rex) = board
            .rex
            .as_ref()
            .filter(|_| board.effective_runtime() == RuntimeKind::Rex)
        {
            let settings = ask.engine.settings();
            if !settings.rex.enabled {
                return Err(Refusal::RexIsOff.into());
            }
            let usual = rex.models.as_ref().and_then(|by| by.captain.as_ref());
            let (cli, model) = (args.cli.as_deref(), args.model.as_deref());
            let choice = rex_choice(cli, model, usual, settings.rex.default_cli.captain)?;
            let desk = ask.desk()?;
            let started = start_captain(ask.engine, &desk.tools.out, board.id, Some(choice));
            let said = match started.map_err(Refusal::from)? {
                outbound::Answer::Done(thread) => {
                    format!("Started Rex captain ({}) for \"{name}\".", thread.thread_id)
                }
                outbound::Answer::DryRun => {
                    let would = format!("a Rex captain would have been started for \"{name}\"");
                    super::dry_run(&would)
                }
            };
            return ask.board_now(board.id, format!("{said} {link}"));
        }
        let own = ask.thread.map(|thread| thread.as_str());
        let id = given(args.thread_id.as_deref()).or(own);
        let id = id.ok_or(Refusal::WhichThread)?;
        let mut captain = Captain::new(id, ask.engine.now());
        let old = board.captain.as_ref().map(|captain| &captain.thread);
        if let Some(old) = old.filter(|old| old.thread_id == captain.thread.thread_id) {
            captain.thread.link.clone_from(&old.link);
        }
        let seat = CoordinatorCommand::SetCaptain(board.id, Some(Box::new(captain)));
        ask.engine.apply(seat)?;
        let said = format!("Thread {id} is now the captain of \"{name}\". {link}");
        ask.board_now(board.id, said)
    }
}
