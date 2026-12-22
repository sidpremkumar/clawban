//! The board of the tickets due today.

use clawban_domain::board::link::DeepLink;
use clawban_engine::for_mcp::Workspace;
use clawban_engine::sync::due_today;
use serde::Deserialize;

use super::config::RexArgs;
use super::refusal::Refusal;
use super::show::BoardInfo;
use super::{Answer, Ask, Tool, ToolError};

pub(super) struct CreateDueToday;

#[derive(Deserialize)]
pub(super) struct DueArgs {
    include_overdue: Option<bool>,
    instructions: Option<String>,
    start_mate: Option<bool>,
    #[serde(flatten)]
    rex: RexArgs,
}

impl Tool for CreateDueToday {
    type Args = DueArgs;
    type Output = BoardInfo;

    fn run(args: DueArgs, ask: &Ask<'_>) -> Result<Answer<BoardInfo>, ToolError> {
        let workspace = args.rex.repo(ask, None)?.map(Workspace::Rex);
        let desk = ask.engine.services().ok_or(Refusal::NoServices)?;
        let made = desk.due_today.run(due_today::Ask {
            include_overdue: args.include_overdue,
            instructions: args.instructions,
            workspace,
            without_captain: args.start_mate == Some(false),
            ..due_today::Ask::default()
        });
        let made = made.map_err(Refusal::from)?;
        let link = DeepLink::Board(made.board).markdown();
        let mut said = format!("{} {link}", made.summary);
        if let Some(why) = desk.due_today.report().error {
            said += &format!(" Note: {}", ask.quote(&why));
        }
        ask.board_now(made.board, said)
    }
}
