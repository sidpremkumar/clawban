//! The new card's Linear ticket: one the prompt names, or a new one.

use clawban_domain::ids::CardId;
use clawban_domain::search::sessions::unattached_linear_reference;
use clawban_engine::command::{CardCommand, CommandError};
use clawban_integrations::linear::model::IssueDetail;
use clawban_kit::theme::Theme;
use rune::{El, Tx};

use super::controls::toggle;
use super::state::NewSession;
use crate::screens::settings::outside::{Outside, Refused};
use crate::shell::state::AppState;

impl AppState {
    /// Finds out whether the user connected Linear. A ticket is only offered then.
    pub(super) fn look_for_linear(&mut self, tx: &mut Tx) {
        let outside = Outside::of(self);
        let done = |app: &mut Self, found: Result<bool, Refused>, _: &mut Tx| {
            // Keys that can't be read link nothing either; Settings says what is wrong with them.
            app.new_session_mut().has_linear = found.unwrap_or(false);
        };
        self.in_background(move || outside.has_linear(), done, tx);
    }

    /// The first ticket the prompt names that no card has yet.
    fn named_ticket(&self) -> Option<String> {
        let new = self.new_session().filter(|new| new.has_linear)?;
        let view = self.view()?;
        unattached_linear_reference(&new.draft.markdown(), view.all_cards())
    }

    /// The ticket the new card is linked to.
    pub(super) fn ticket_to_link(&self) -> Option<String> {
        let links = self.new_session().is_some_and(|new| new.links_ticket);
        links.then(|| self.named_ticket()).flatten()
    }

    /// Links the card of a session that has started to `ticket`. What goes wrong is told, and the session goes on.
    pub(super) fn link_session(&mut self, card: CardId, ticket: String, tx: &mut Tx) {
        let outside = Outside::of(self);
        let name = ticket.clone();
        let done = move |app: &mut Self, issue: Result<IssueDetail, Refused>, tx: &mut Tx| {
            let linked = issue
                .map_err(|why| why.words().to_owned())
                .and_then(|issue| app.link(card, issue).map_err(|why| why.to_string()));
            app.settle(tx);
            if let Err(why) = linked {
                app.warn(format!("Couldn't link {name}: {why}"), tx);
            }
        };
        self.in_background(move || outside.issue(&ticket), done, tx);
    }

    fn link(&self, card: CardId, issue: IssueDetail) -> Result<(), CommandError> {
        let (Some(engine), Some(view)) = (self.engine(), self.view()) else {
            return Ok(());
        };
        let Some(found) = view.card(card) else {
            // Deleted since.
            return Ok(());
        };
        let syncs = view
            .board(found.board_id)
            .is_some_and(|b| b.linear.is_some());
        let command = CardCommand::LinkIssue {
            card,
            issue: Box::new(issue),
            // The agent's own title would rename the ticket.
            use_ticket_title: syncs,
            board: None,
        };
        engine.apply(command).map(|_| ())
    }
}

/// Link to the ticket the prompt names, and else, on a board that syncs, whether a ticket is made.
pub fn switches(app: &AppState, theme: &Theme, new: &NewSession) -> Vec<El> {
    let view = app.view();
    let board = new.board.and_then(|id| view.as_ref()?.board(id));
    let syncs = board.is_some_and(|board| board.linear.is_some());
    let mut switches = Vec::new();
    let named = app.named_ticket();
    if let Some(ticket) = &named {
        let link = toggle(
            theme,
            "session-link",
            format!("Link this card to {ticket}"),
            new.links_ticket,
            |app: &mut AppState, _| {
                let new = app.new_session_mut();
                new.links_ticket = !new.links_ticket;
            },
        );
        switches.push(link.help(if syncs {
            format!("The card syncs with {ticket} instead of creating a new ticket")
        } else {
            format!("Attach {ticket} to the card for reference")
        }));
    }
    let is_linked = named.is_some() && new.links_ticket;
    if let Some(board) = board.filter(|_| syncs && !is_linked) {
        let is_on = new.ticket.unwrap_or(board.create_ticket_for_sessions);
        let make = toggle(
            theme,
            "session-ticket",
            "Create Linear ticket".to_owned(),
            is_on,
            move |app: &mut AppState, _| app.new_session_mut().ticket = Some(!is_on),
        );
        switches.push(make.help(if is_on {
            "The card becomes a Linear issue on the next sync"
        } else {
            "The card stays on this board and never syncs to Linear (you can create the ticket later)"
        }));
    }
    switches
}
