//! Starting a board's captain and minion, starting any chat's agent again when its thread is lost, and sending its
//! captain what it is owed.

use std::collections::HashSet;

use clawban_domain::coordinator::CoordinatorThread;
use clawban_domain::ids::{BoardId, CardId};
use clawban_engine::automation::guard;
use clawban_engine::command::{CommandError, Seat};
use clawban_engine::crew;
use clawban_engine::monitor::start::StartOptions;
use clawban_engine::outbound::{Acted, Answer};
use clawban_engine::recycle::swap::{self, Recycled};
use clawban_engine::services::Desk;
use clawban_kit::board::ObligationsPress;
use clawban_kit::ui::{Toast, ToastTone};
use rune::Tx;

use super::chat::body;
use super::subject::{Subject, Who};
use crate::screens::bridge::act::Sent;
use crate::shell::state::AppState;

type Emptied = Result<Option<Acted<()>>, CommandError>;

/// Starts a session, off the UI thread. The board has the new thread when this is done.
pub type Opening = Box<dyn FnOnce(&Desk) -> Result<Answer<()>, String> + Send>;

/// What starts a review board's chat again, for its screen knows what the new thread must hear first. A pull request's
/// chat gets the message that couldn't be sent, or nothing; a buddy's is sent by itself once the buddy is there.
pub type Reopen = fn(&AppState, &Subject, String) -> Result<Opening, String>;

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
    pub fn is_starting(&self, board: BoardId, who: &Who) -> bool {
        self.under_way.contains(&(board, who.clone()))
    }

    pub fn error(&self, on: BoardId) -> Option<&str> {
        let (board, why) = self.error.as_ref()?;
        (*board == on).then_some(why)
    }
}

/// "Started new captain & sent your message".
fn started(who: &Who, sent: bool) -> &'static str {
    match (who, sent) {
        (Who::Captain, true) => "Started new captain & sent your message",
        (Who::Captain, false) => "Started new captain session",
        (Who::Minion, true) => "Started new minion & sent your message",
        (Who::Minion, false) => "Started new minion session",
        (Who::MissionMate(_), true) => "Started new mission mate & sent your message",
        (Who::MissionMate(_), false) => "Started new mission mate",
        (Who::Agent(_), true) => "Started new agent with your message",
        (Who::Agent(_), false) => "Started new agent session",
        (Who::PrChat(_), true) => "Started new PR chat & sent your message",
        (Who::PrChat(_), false) => "Started new PR chat",
        (Who::ReviewBuddy(_), true) => "Started new buddy session & sent your message",
        (Who::ReviewBuddy(_), false) => "Started new buddy session",
    }
}

fn would_start(who: &Who) -> String {
    format!("Start a new {} session", who.role().name())
}

/// Puts a new session in the seat of one that is lost, with its watches and its mail.
fn replace(board: BoardId, seat: Seat) -> Opening {
    Box::new(move |desk| {
        let tools = &desk.tools;
        let replaced = swap::recover(&tools.engine, &tools.out, &tools.mail, (board, seat));
        // Whoever took the seat meanwhile is just as new to the user.
        replaced
            .map(|what| match what {
                Recycled::DryRun => Answer::DryRun,
                _ => Answer::Done(()),
            })
            .map_err(|why| why.to_string())
    })
}

/// Starts a card's agent again. It gets `message` with its card's brief.
fn restart(card: CardId, message: String) -> Opening {
    Box::new(move |desk| {
        let options = StartOptions {
            extra: message,
            replaces_running: true,
            ..StartOptions::default()
        };
        let started = desk.monitor.start_agent(card, &options);
        started
            .map(|(did, _)| match did {
                Answer::Done(_) => Answer::Done(()),
                Answer::DryRun => Answer::DryRun,
            })
            .map_err(|why| why.to_string())
    })
}

impl AppState {
    /// Marks a start as under way. `false` when it is already.
    fn begin(&mut self, board: BoardId, who: Who) -> bool {
        self.chats_mut().starts.under_way.insert((board, who))
    }

    fn end(&mut self, board: BoardId, who: Who) {
        self.chats_mut().starts.under_way.remove(&(board, who));
    }

    /// Starts the board's captain, and its minion unless it has one.
    pub fn start_crew(&mut self, board: BoardId, tx: &mut Tx) {
        if !self.begin(board, Who::Captain) {
            return;
        }
        self.chats_mut().starts.error = None;
        let start = move |desk: &Desk| {
            let tools = &desk.tools;
            let (captain, minion) =
                crew::start_captain_with_minion(&tools.engine, &tools.out, board);
            captain.map(|did| match did {
                Answer::Done(_) => Answer::Done(minion),
                Answer::DryRun => Answer::DryRun,
            })
        };
        let done = move |app: &mut Self, captain, tx: &mut Tx| {
            app.end(board, Who::Captain);
            match captain {
                Sent::Done(None) => {}
                Sent::Done(Some(minion)) => {
                    let what = "Started the captain without a minion. Couldn't start the minion: ";
                    app.warn(format!("{what}{minion}"), tx);
                }
                Sent::DryRun => app.say_withheld(would_start(&Who::Captain), tx),
                Sent::Failed(why) => app.chats_mut().starts.error = Some((board, why)),
            }
        };
        self.reach_outside(start, done, tx);
    }

    /// Takes the captain or the minion off the board, and lets go of its pane when it is in Rex.
    pub fn empty_seat(&mut self, board: BoardId, seat: Seat, tx: &mut Tx) {
        let Some(engine) = self.engine().cloned() else {
            return;
        };
        let work = move || {
            let desk = engine.services();
            let out = desk.as_ref().map(|desk| &desk.tools.out);
            crew::empty_seat(&engine, out, board, seat)
        };
        let done = move |app: &mut Self, pane: Emptied, tx: &mut Tx| match pane {
            Ok(None | Some(Ok(Answer::Done(())))) => {}
            Ok(Some(Ok(Answer::DryRun))) => {
                let whose = crew::name_of(seat);
                app.say_withheld(format!("Let go of the {whose}'s Rex pane"), tx);
            }
            Ok(Some(Err(why))) => {
                app.warn(format!("Couldn't let go of its Rex pane: {why}"), tx);
            }
            Err(why) => app.warn(why.to_string(), tx),
        };
        self.in_background(work, done, tx);
    }

    pub fn start_minion(&mut self, board: BoardId, tx: &mut Tx) {
        if !self.begin(board, Who::Minion) {
            return;
        }
        let start = move |desk: &Desk| {
            let tools = &desk.tools;
            crew::start_minion(&tools.engine, &tools.out, board)
        };
        let done = move |app: &mut Self, minion: Sent<CoordinatorThread>, tx: &mut Tx| {
            app.end(board, Who::Minion);
            match minion {
                Sent::Done(_) => {}
                Sent::DryRun => app.say_withheld(would_start(&Who::Minion), tx),
                Sent::Failed(why) => app.warn(format!("Couldn't start the minion: {why}"), tx),
            }
        };
        self.reach_outside(start, done, tx);
    }

    /// Starts afresh for a chat whose thread is lost, and sends the new one what couldn't be sent.
    pub fn recover(&mut self, lost: &Subject, tx: &mut Tx) {
        let (board, who) = (lost.board, lost.who.clone());
        let chat = self.chats_mut().chat(lost.thread());
        let has_message = chat.can_send();
        let message = if has_message && who.hears_with_opening() {
            body(chat.draft.markdown().trim(), &chat.files)
        } else {
            String::new()
        };
        let opening = match &who {
            Who::Captain => Ok(replace(board, Seat::Captain)),
            Who::Minion => Ok(replace(board, Seat::Minion)),
            Who::MissionMate(mission) => Ok(replace(board, Seat::MissionMate(*mission))),
            Who::Agent(card) => Ok(restart(*card, message)),
            Who::PrChat(_) | Who::ReviewBuddy(_) => {
                let Some(reopen) = self.chats_mut().reopen else {
                    return;
                };
                reopen(self, lost, message)
            }
        };
        let start = match opening {
            Ok(start) => start,
            Err(why) => {
                self.recovered(lost, Sent::Failed(why), has_message, tx);
                return;
            }
        };
        if !self.begin(board, who.clone()) {
            return;
        }
        let lost = lost.clone();
        let done = move |app: &mut Self, outcome, tx: &mut Tx| {
            app.end(board, who);
            app.recovered(&lost, outcome, has_message, tx);
        };
        self.reach_outside(start, done, tx);
    }

    pub(super) fn recovered(
        &mut self,
        lost: &Subject,
        outcome: Sent<()>,
        has_message: bool,
        tx: &mut Tx,
    ) {
        let who = &lost.who;
        match outcome {
            Sent::DryRun => {
                self.say_withheld(would_start(who), tx);
                return;
            }
            Sent::Failed(why) => {
                let title = format!("Couldn't start new {}", who.role().name());
                let toast = Toast::new(ToastTone::Error, title)
                    .detail(why)
                    .dedup(format!("chat-recovery-failed:{}", lost.thread()));
                self.show_toast(toast, tx);
                return;
            }
            Sent::Done(()) => {}
        }
        let view = self.view();
        let new = view.as_ref().and_then(|view| {
            let board = view.board(lost.board)?;
            Subject::of(view, board, who.clone())
        });
        let chats = self.chats_mut();
        if who.hears_with_opening() {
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
        let send = move |desk: &Desk| {
            if is_digest {
                return desk.triage.resend(board);
            }
            desk.dispatcher.retry_dead(board);
            // What it sends meets the gate later, so this says what will come of it.
            Ok(if desk.tools.out.is_live() {
                Answer::Done(())
            } else {
                Answer::DryRun
            })
        };
        let sent = move |app: &mut Self, outcome, tx: &mut Tx| {
            app.chats_mut().starts.resending = false;
            match outcome {
                Sent::Done(()) => {}
                Sent::DryRun => {
                    let would = if is_digest {
                        "Send the captain its inbox again"
                    } else {
                        "Send the undelivered events again"
                    };
                    app.say_withheld(would, tx);
                }
                Sent::Failed(why) => app.chats_mut().starts.owed_error = Some(why),
            }
        };
        self.reach_outside(send, sent, tx);
    }

    /// The user looked at an agent that went round in circles, and lets it go on. Nothing leaves the app for this.
    pub fn reset_loop(&mut self, card: CardId, tx: &mut Tx) {
        if let Some(engine) = self.engine() {
            guard::reset_card(engine, card, "Reset from Agent Chat");
        }
        self.settle(tx);
    }
}
