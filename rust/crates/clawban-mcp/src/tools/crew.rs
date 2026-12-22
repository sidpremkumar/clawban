//! A board's captain and minion.

use clawban_domain::board::link::DeepLink;
use clawban_domain::ids::BoardId;
use clawban_engine::crew::start_captain_with_minion;
use clawban_engine::outbound;
use serde::Deserialize;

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
                "This is a dry run: a captain and a minion would have been started, and nothing was."
                    .to_owned()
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
