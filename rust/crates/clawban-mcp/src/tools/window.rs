//! Bringing Clawban's window to the front.

use clawban_domain::board::link::DeepLink;
use serde::Deserialize;

use super::{Answer, Ask, Tool, ToolError};
use crate::authz::Who;

pub(super) struct Open;

#[derive(Deserialize)]
pub(super) struct OpenArgs {
    board: Option<String>,
    card: Option<String>,
}

impl Tool for Open {
    type Args = OpenArgs;
    type Output = ();

    fn run(args: OpenArgs, ask: &Ask<'_>) -> Result<Answer<()>, ToolError> {
        let window = ask.wiring.window.as_ref();
        let who = ask.guard.caller.who;
        let link = if args.card.is_some() {
            let card = ask.card_in_scope(args.card.as_deref(), args.board.as_deref())?;
            DeepLink::Card(card.id)
        } else if args.board.is_some() {
            DeepLink::Board(ask.board_in_scope(args.board.as_deref())?.id)
        } else if let Who::Card {
            card: Some(own), ..
        } = who
        {
            DeepLink::Card(own)
        } else {
            let shown = || window.and_then(|w| w.board());
            let board = who.board().or_else(shown);
            DeepLink::Board(board.ok_or(ToolError::NothingToOpen)?)
        };
        let window = window.ok_or(ToolError::NotYet("clawban_open"))?;
        window.open(link);
        Ok(Answer::Said(format!("Opened Clawban. {}", link.markdown())))
    }
}
