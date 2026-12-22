//! Starting a board's captain and minion, starting any chat's agent again when its thread is lost, and sending its
//! captain what it is owed.

use std::collections::HashSet;

use clawban_domain::ids::{BoardId, CardId};
use clawban_engine::automation::guard;
use clawban_kit::board::ObligationsPress;
use clawban_kit::ui::{DryRunNotice, Toast, ToastTone};
use rune::Tx;

use super::chat::body;
use super::gate::{Gate, Outcome};
use super::subject::{Subject, Who};
use crate::shell::state::AppState;

/// What is being started, and what was wrong the last time.
#[derive(Default)]
pub struct Starts {
    under_way: HashSet<(BoardId, Who)>,
    /// Why a board's captain couldn't be started. It stands where the button is.
    error: Option<(BoardId, String)>,
    /// Whether what the captain is owed is unfolded, on its way, or couldn't be sent.
    pub owed_open: bool,
    pub resending: bool,
    pub owed_error: Option<String>,
}

impl Starts {
    pub fn is_starting(&self, board: BoardId, who: Who) -> bool {
        self.under_way.contains(&(board, who))
    }

    pub fn error(&self, on: BoardId) -> Option<&str> {
        let (board, why) = self.error.as_ref()?;
        (*board == on).then_some(why)
    }
}

/// "Started new captain & sent your message".
fn started(who: Who, sent: bool) -> &'static str {
    match (who, sent) {
        (Who::Captain, true) => "Started new captain & sent your message",
        (Who::Captain, false) => "Started new captain session",
        (Who::Minion, true) => "Started new minion & sent your message",
        (Who::Minion, false) => "Started new minion session",
        (Who::MissionMate(_), true) => "Started new mission mate & sent your message",
        (Who::MissionMate(_), false) => "Started new mission mate",
        (Who::Agent(_), true) => "Started new agent with your message",
        (Who::Agent(_), false) => "Started new agent session",
    }
}

fn would_start(who: Who) -> DryRunNotice {
    DryRunNotice::new(format!("Start a new {} session", who.name()))
}

impl AppState {
    /// Marks a start as under way. `None` when it is already.
    fn begin(&mut self, board: BoardId, who: Who) -> Option<Gate> {
        let gate = self.gate()?;
        let is_new = self.chats_mut().starts.under_way.insert((board, who));
        is_new.then_some(gate)
    }

    fn end(&mut self, board: BoardId, who: Who) {
        self.chats_mut().starts.under_way.remove(&(board, who));
    }

    /// Starts the board's captain, and its minion unless it has one.
    pub fn start_crew(&mut self, board: BoardId, tx: &mut Tx) {
        let Some(gate) = self.begin(board, Who::Captain) else {
            return;
        };
        self.chats_mut().starts.error = None;
        let start = move || gate.start_crew(board);
        let done = move |app: &mut Self, (captain, minion), tx: &mut Tx| {
            app.end(board, Who::Captain);
            match captain {
                Outcome::Sent => {}
                Outcome::NotSent => app.show_toast(would_start(Who::Captain).toast(), tx),
                Outcome::Failed(why) => {
                    app.chats_mut().starts.error = Some((board, why));
                    return;
                }
            }
            if let Some(why) = minion {
                let what = "Started the captain without a minion. Couldn't start the minion: ";
                app.warn(format!("{what}{why}"), tx);
            }
        };
        self.in_background(start, done, tx);
    }

    pub fn start_minion(&mut self, board: BoardId, tx: &mut Tx) {
        let Some(gate) = self.begin(board, Who::Minion) else {
            return;
        };
        let start = move || gate.start_again(board, Who::Minion, String::new());
        let done = move |app: &mut Self, minion, tx: &mut Tx| {
            app.end(board, Who::Minion);
            match minion {
                Outcome::Sent => {}
                Outcome::NotSent => app.show_toast(would_start(Who::Minion).toast(), tx),
                Outcome::Failed(why) => app.warn(format!("Couldn't start the minion: {why}"), tx),
            }
        };
        self.in_background(start, done, tx);
    }

    /// Starts afresh for a chat whose thread is lost, and sends the new one what couldn't be sent.
    pub fn recover(&mut self, lost: &Subject, tx: &mut Tx) {
        let (board, who) = (lost.board, lost.who);
        let Some(gate) = self.begin(board, who) else {
            return;
        };
        let chat = self.chats_mut().chat(lost.thread());
        let has_message = chat.can_send();
        // An agent gets the message with its card's brief.
        let message = match who {
            Who::Agent(_) if has_message => body(chat.draft.markdown().trim(), &chat.files),
            _ => String::new(),
        };
        let start = move || gate.start_again(board, who, message);
        let lost = lost.clone();
        let done = move |app: &mut Self, outcome, tx: &mut Tx| {
            app.end(board, who);
            app.recovered(&lost, outcome, has_message, tx);
        };
        self.in_background(start, done, tx);
    }

    pub(super) fn recovered(
        &mut self,
        lost: &Subject,
        outcome: Outcome,
        has_message: bool,
        tx: &mut Tx,
    ) {
        let who = lost.who;
        match outcome {
            Outcome::NotSent => {
                self.show_toast(would_start(who).toast(), tx);
                return;
            }
            Outcome::Failed(why) => {
                let title = format!("Couldn't start new {}", who.name());
                let toast = Toast::new(ToastTone::Error, title)
                    .detail(why)
                    .dedup(format!("chat-recovery-failed:{}", lost.thread()));
                self.show_toast(toast, tx);
                return;
            }
            Outcome::Sent => {}
        }
        let view = self.view();
        let new = view.as_ref().and_then(|view| {
            let board = view.board(lost.board)?;
            Subject::of(view, board, who)
        });
        let chats = self.chats_mut();
        if matches!(who, Who::Agent(_)) {
            let old = chats.chat(lost.thread());
            old.notice = None;
            old.drop_draft();
        } else if let Some(new) = &new {
            chats.hand_over(lost.thread(), new.thread());
            if has_message {
                self.send_draft(new, false, tx);
            }
        }
        let toast = Toast::new(ToastTone::Success, started(who, has_message))
            .dedup(format!("chat-recovered:{}", lost.board));
        self.show_toast(toast, tx);
    }

    /// A press on what the captain is owed.
    pub fn owed_pressed(&mut self, board: BoardId, press: ObligationsPress, tx: &mut Tx) {
        let starts = &mut self.chats_mut().starts;
        let is_digest = match press {
            ObligationsPress::Toggle(open) => {
                starts.owed_open = open;
                return;
            }
            ObligationsPress::ResendDigest => true,
            ObligationsPress::RetryOutbox => false,
        };
        starts.owed_error = None;
        if std::mem::replace(&mut starts.resending, true) {
            return;
        }
        let Some(gate) = self.gate() else { return };
        let send = move || {
            if is_digest {
                gate.resend_inbox(board)
            } else {
                gate.retry_outbox(board)
            }
        };
        let sent = move |app: &mut Self, outcome, tx: &mut Tx| {
            app.chats_mut().starts.resending = false;
            match outcome {
                Outcome::Sent => {}
                Outcome::NotSent => {
                    let would = if is_digest {
                        "Send the captain its inbox again"
                    } else {
                        "Send the undelivered events again"
                    };
                    app.show_toast(DryRunNotice::new(would).toast(), tx);
                }
                Outcome::Failed(why) => app.chats_mut().starts.owed_error = Some(why),
            }
        };
        self.in_background(send, sent, tx);
    }

    /// The user looked at an agent that went round in circles, and lets it go on. Nothing leaves the app for this.
    pub fn reset_loop(&mut self, card: CardId, tx: &mut Tx) {
        if let Some(engine) = self.engine() {
            guard::reset_card(engine, card, "Reset from Agent Chat");
        }
        self.settle(tx);
    }
}
