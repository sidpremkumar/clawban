//! Starting the session: its card, and then its agent.

use std::path::Path;

use clawban_domain::agent_runtime::RuntimeKind;
use clawban_domain::board::workspace::{ByRole, RexCliChoice};
use clawban_engine::command::{
    BoardCommand, BoardField, CardCommand, CardField, Made, QuickTask, SessionCommand,
    SessionOptions, WorksIn,
};
use clawban_engine::services::Desk;
use rune::Tx;

use super::files::message_text;
use super::state::NewSession;
use crate::screens::bridge::act::Sent;
use crate::shell::command::Command;
use crate::shell::state::AppState;

impl NewSession {
    fn works_in(&self) -> Option<WorksIn> {
        match self.runtime {
            RuntimeKind::T3 => self.t3.clone().map(WorksIn::T3),
            RuntimeKind::Rex => {
                let mut rex = self.rex.clone()?;
                let model = self.rex_model.text.trim();
                let choice = RexCliChoice {
                    cli: self.cli,
                    model: (!model.is_empty()).then(|| model.to_owned()),
                };
                rex.models = Some(ByRole {
                    agent: Some(choice),
                    ..rex.models.unwrap_or_default()
                });
                Some(WorksIn::Rex(rex))
            }
        }
    }

    /// What the agent is told.
    pub(super) fn prompt(&self) -> String {
        let files = self.files.iter().map(|file| file.path.as_path());
        message_text(&self.draft.markdown(), files.map(Path::new))
    }
}

impl AppState {
    /// Goes to the session a pasted pull request has, else makes the card and starts its agent.
    pub(super) fn start_session(&mut self, tx: &mut Tx) {
        if let Some(card) = self.session_of_pasted_pr() {
            self.sheet = None;
            self.run(Command::OpenAgent(card), tx);
            return;
        }
        let Some(new) = self.new_session().filter(|new| new.can_start()) else {
            return;
        };
        let Some((board, works_in)) = new.board.zip(new.works_in()) else {
            return;
        };
        // Linking to a ticket takes the place of making one, and leaves the board's own choice alone.
        let link = self.ticket_to_link();
        let ticket = new.ticket.filter(|_| link.is_none());
        let labels = new.labels.clone();
        let app_name = match new.runtime {
            RuntimeKind::T3 => "T3 Code",
            RuntimeKind::Rex => "Rex",
        };
        let options = new.start_options();
        let task = QuickTask {
            board,
            prompt: new.prompt(),
            works_in,
            options: SessionOptions {
                column: self.session_column(board),
                create_ticket: if link.is_some() { Some(false) } else { ticket },
            },
            hands_off: new.hands_off,
        };
        let made = self.apply(SessionCommand::QuickTask(Box::new(task)), tx);
        let Some(Made::Card(card)) = made.map(|outcome| outcome.made) else {
            return;
        };
        self.new_session_mut().started = true;
        if let Some(on) = ticket {
            let field = BoardField::CreateTicketForSessions(on);
            self.apply(BoardCommand::Edit(board, field), tx);
        }
        if labels.is_some() {
            self.apply(
                CardCommand::Edit(card, vec![CardField::PrLabels(labels)]),
                tx,
            );
        }
        self.sheet = None;
        let start = move |desk: &Desk| {
            let started = desk.monitor.start_agent(card, &options);
            started.map(|(answer, _)| answer)
        };
        let would_have = format!("start an agent in {app_name}");
        let started = move |app: &mut Self, _: Sent<()>, tx: &mut Tx| {
            // Also when the agent didn't start: the card is there.
            if let Some(ticket) = link {
                app.link_session(card, ticket, tx);
            }
        };
        self.act_outside(would_have, start, started, tx);
    }
}
