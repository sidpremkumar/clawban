//! Starting an agent with the card's Linear ticket, as it stands there now, for its prompt.

use clawban_domain::agent_runtime::RuntimeKind;
use clawban_domain::card::session::Workspace;
use clawban_domain::chat::fence::Fence;
use clawban_domain::ids::CardId;
use clawban_engine::monitor::start::StartOptions;
use clawban_engine::monitor::start::prompt;
use clawban_integrations::linear::LinearError;
use clawban_integrations::linear::model::IssueDetail;
use clawban_store::seed::Seed;
use rune::Tx;

use crate::shell::state::AppState;

pub const NOT_CONNECTED: &str = "Connect Linear in Settings to fetch the ticket.";

/// Why there is no answer from Linear.
#[derive(Debug, thiserror::Error)]
pub enum Unread {
    #[error("Connect Linear in Settings to link tickets.")]
    NotConnected,
    #[error(transparent)]
    Linear(LinearError),
}

impl AppState {
    /// Fetches the ticket with its comments and starts the agent with it. One that can't be fetched starts nothing.
    pub fn start_from_ticket(&mut self, id: CardId, options: StartOptions, tx: &mut Tx) {
        let view = self.view();
        let issue = view.as_ref().and_then(|view| view.card(id)?.linear_issue());
        let lookups = self.engine().map(|engine| engine.ports().lookups.clone());
        let (Some(issue), Some(lookups)) = (issue, lookups) else {
            return;
        };
        let (name, asked) = (issue.identifier.clone(), issue.issue_id.clone());
        let start = &mut self.card_panel_mut(id).start;
        (start.is_fetching, start.ticket_error) = (true, None);
        let read = move || {
            let linear = lookups.linear().ok_or(Unread::NotConnected)?;
            linear.issue(asked.as_str(), true).map_err(Unread::Linear)
        };
        let done = move |app: &mut Self, issue: Result<IssueDetail, Unread>, tx: &mut Tx| {
            // The user may have gone to another card. The agent they asked for starts all the same.
            let is_open = app.card_panel(id).is_some();
            if is_open {
                app.card_panel_mut(id).start.is_fetching = false;
            }
            let why = match issue {
                Ok(issue) => return app.start_with(id, &issue, options, tx),
                Err(Unread::NotConnected) => NOT_CONNECTED.to_owned(),
                Err(Unread::Linear(why)) => format!("Couldn't fetch {name}: {why}"),
            };
            if is_open {
                app.card_panel_mut(id).start.ticket_error = Some(why);
            } else {
                app.warn(why, tx);
            }
        };
        self.in_background(read, done, tx);
    }

    fn start_with(&mut self, id: CardId, issue: &IssueDetail, options: StartOptions, tx: &mut Tx) {
        let view = self.view();
        let card = view.as_ref().and_then(|view| view.card(id));
        let board = card.and_then(|card| view.as_ref()?.board(card.board_id));
        let Some((card, board)) = card.zip(board) else {
            return;
        };
        // The board's runtime decides whether what others wrote is marked, and a card may have a repo of its own.
        let mut board = board.clone();
        let workspace = Workspace::of(card, Some(&board));
        if workspace.runtime == RuntimeKind::Rex {
            board.rex = workspace.rex.cloned();
        }
        let nonce = match Seed::random() {
            Ok(mut seed) => seed.bytes(),
            Err(why) => return self.warn(why.to_string(), tx),
        };
        let [a, b, c, d, e, f, g, h, ..] = nonce;
        let fence = Fence::random_from([a, b, c, d, e, f, g, h]);
        let prompt = prompt::for_issue(issue, &board, &options.extra, &fence);
        let options = StartOptions {
            prompt: Some(prompt),
            ..options
        };
        self.start_agent(id, options, tx);
    }
}
