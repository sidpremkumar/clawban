//! What the Bridge's buttons do.
//!
//! What leaves Clawban goes through the engine's one gate, with [`AppState::act_outside`]. Without `--live` the gate does
//! nothing, and the user is told what would have been done.

use std::fmt::Display;

use clawban_domain::agent_runtime::SendRequest;
use clawban_domain::board::link::DeepLink;
use clawban_domain::bridge::{Item, ItemKind};
use clawban_domain::coordinator::CoordinatorThread;
use clawban_domain::ids::{BoardId, CardId, MissionId, QuestionId};
use clawban_domain::inbox::InboxItem;
use clawban_domain::inbox::messages::{self, Responder};
use clawban_domain::mission::MissionEvent;
use clawban_engine::command::{CardCommand, InboxCommand, MissionCommand};
use clawban_engine::engine::Engine;
use clawban_engine::outbound::Answer;
use clawban_engine::services::Desk;
use clawban_kit::ui::DryRunNotice;
use rune::Tx;

use super::detail;
use super::forms;
use crate::shell::command::Command;
use crate::shell::state::{AppState, Phase};

/// Between the services' stop and the app's end, or when they never started.
pub(super) const NOT_RUNNING: &str = "Clawban's services aren't running, so nothing was sent.";

/// What came of something outside Clawban.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sent<T> {
    Done(T),
    DryRun,
    Failed(String),
}

/// What the user does with an inbox item.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reply {
    Answer(String),
    Dismiss,
    /// Talk it through with the captain.
    Discuss,
}

impl AppState {
    /// Whether this copy may act on the world outside.
    pub fn is_live(&self) -> bool {
        match &self.phase {
            Phase::Ready(session) => session.services.as_ref().is_some_and(|s| s.is_live()),
            _ => false,
        }
    }

    /// Sends or starts something outside Clawban: `act` does it off the UI thread, past the engine's gate, and `done` hears
    /// what came of it. A dry run and a failure are told to the user, the first with `would_have` in their words.
    pub fn act_outside<T: Send + 'static, E: Display>(
        &mut self,
        would_have: impl Into<String>,
        act: impl FnOnce(&Desk) -> Result<Answer<T>, E> + Send + 'static,
        done: impl FnOnce(&mut Self, Sent<T>, &mut Tx) + Send + 'static,
        tx: &mut Tx,
    ) {
        let would_have = would_have.into();
        let done = move |app: &mut Self, outcome: Sent<T>, tx: &mut Tx| {
            match &outcome {
                Sent::Done(_) => {}
                Sent::DryRun => app.say_withheld(would_have, tx),
                Sent::Failed(why) => app.warn(why.clone(), tx),
            }
            done(app, outcome, tx);
        };
        self.reach_outside(act, done, tx);
    }

    /// [`Self::act_outside`] for a screen with its own place for a dry run and a failure: `done` tells the user.
    pub fn reach_outside<T: Send + 'static, E: Display>(
        &mut self,
        act: impl FnOnce(&Desk) -> Result<Answer<T>, E> + Send + 'static,
        done: impl FnOnce(&mut Self, Sent<T>, &mut Tx) + Send + 'static,
        tx: &mut Tx,
    ) {
        let Some(desk) = self.engine().and_then(Engine::services) else {
            // The demo has no outside to act on. Anywhere else the services were stopped.
            let outcome = if self.place.is_demo() {
                Sent::DryRun
            } else {
                Sent::Failed(NOT_RUNNING.to_owned())
            };
            done(self, outcome, tx);
            return;
        };
        let work = move || match act(&desk) {
            Ok(Answer::Done(made)) => Sent::Done(made),
            Ok(Answer::DryRun) => Sent::DryRun,
            Err(why) => Sent::Failed(why.to_string()),
        };
        self.in_background(work, done, tx);
    }

    pub fn say_withheld(&mut self, would_have: impl Into<String>, tx: &mut Tx) {
        self.show_toast(DryRunNotice::new(would_have).toast(), tx);
    }

    /// Sends a coordinator a message of the user's.
    pub fn tell_coordinator(
        &mut self,
        to: &CoordinatorThread,
        message: String,
        would_have: String,
        done: impl FnOnce(&mut Self, &mut Tx) + Send + 'static,
        tx: &mut Tx,
    ) {
        let to = to.clone();
        let send = move |desk: &Desk| {
            let request = SendRequest {
                message,
                automated: false,
            };
            desk.tools.out.send_to_coordinator(&to, &request)
        };
        let sent = move |app: &mut Self, outcome: Sent<()>, tx: &mut Tx| {
            if matches!(outcome, Sent::Done(())) {
                done(app, tx);
            }
        };
        self.act_outside(would_have, send, sent, tx);
    }

    /// Puts the keyboard on the first thing to fill in or press in the picked item.
    pub(super) fn focus_form(&mut self, tx: &mut Tx) {
        let items = self.bridge_items();
        let Some(item) = self.picked(&items) else {
            return;
        };
        let id = item.id();
        let key = match &item.kind {
            ItemKind::AgentRequest(_)
            | ItemKind::MissionContinue { .. }
            | ItemKind::Card { .. } => forms::main_key(&id),
            ItemKind::MissionQuestion { .. } | ItemKind::Inbox(_) => forms::field_key(&id),
        };
        tx.focus_when_shown(key, true);
    }

    /// ⌘⏎: sends what is typed, else does the one thing the item is for.
    pub(super) fn submit_picked(&mut self, tx: &mut Tx) {
        let items = self.bridge_items();
        let Some(item) = self.picked(&items).cloned() else {
            return;
        };
        let is_typed = self
            .answer_to(&item.id())
            .is_some_and(|answer| !answer.typed.text.trim().is_empty());
        match &item.kind {
            ItemKind::Card { card_id, .. } => self.run(Command::OpenAgent(*card_id), tx),
            ItemKind::MissionContinue { mission_id, .. } => {
                self.go_on(item.board_id, *mission_id, tx);
            }
            ItemKind::MissionQuestion { .. } | ItemKind::Inbox(_) if is_typed => {
                self.send_typed(&item, tx);
            }
            _ => self.focus_form(tx),
        }
    }

    /// Sends what is typed into an item's field.
    pub(super) fn send_typed(&mut self, item: &Item, tx: &mut Tx) {
        let id = item.id();
        let Some(typed) = self.answer_to(&id).map(|a| a.typed.text.trim().to_owned()) else {
            return;
        };
        if typed.is_empty() {
            return;
        }
        match &item.kind {
            ItemKind::MissionQuestion {
                mission_id, ask, ..
            } => self.answer_question((item.board_id, *mission_id, ask.id), typed, tx),
            ItemKind::Inbox(inbox) => {
                self.reply_to(item.board_id, inbox, Reply::Answer(typed), tx);
            }
            _ => {}
        }
    }

    /// Records the user's decision. The mission tells its mate, which is an errand of the engine's.
    pub(super) fn answer_question(
        &mut self,
        (board, mission, question): (BoardId, MissionId, QuestionId),
        answer: String,
        tx: &mut Tx,
    ) {
        let event = MissionEvent::DecisionAnswered { question, answer };
        self.step_mission(
            board,
            mission,
            event,
            "tell the mission's captain what you decided",
            tx,
        );
    }

    /// "Continue to Wave 2".
    pub(super) fn go_on(&mut self, board: BoardId, mission: MissionId, tx: &mut Tx) {
        let event = MissionEvent::ContinuePressed { target: None };
        self.step_mission(
            board,
            mission,
            event,
            "tell the mission's captain to go on",
            tx,
        );
    }

    fn step_mission(
        &mut self,
        board: BoardId,
        mission: MissionId,
        event: MissionEvent,
        would_have: &str,
        tx: &mut Tx,
    ) {
        let command = MissionCommand::Step {
            board,
            mission,
            event: Box::new(event),
            seen: Box::default(),
        };
        if self.apply(command, tx).is_some() {
            self.settle_bridge();
            self.focus_queue(tx);
            // A live engine runs the errand that tells the mission's captain by itself.
            if !self.is_live() {
                self.say_withheld(would_have, tx);
            }
        }
    }

    /// Answers, dismisses or discusses an inbox item. The one who waits for it hears it first; only then it is settled.
    pub(super) fn reply_to(&mut self, board: BoardId, item: &InboxItem, reply: Reply, tx: &mut Tx) {
        let view = self.view();
        let Some(on) = view.as_ref().and_then(|view| view.board(board)) else {
            return;
        };
        let about = item.display_summary();
        let minion = on.minion.as_ref().map(|minion| &minion.thread);
        let (hears, says, would_have) = match &reply {
            Reply::Answer(answer) => (
                minion,
                answer.split_whitespace().collect::<Vec<_>>().join(" "),
                format!("answer the minion about “{about}”: {answer}"),
            ),
            Reply::Dismiss => (
                minion.filter(|_| item.kind.needs_user()),
                "dismissed".to_owned(),
                format!("tell the minion that “{about}” is dismissed"),
            ),
            Reply::Discuss => {
                let captain = on.captain.as_ref().map(|captain| &captain.thread);
                self.discuss(board, item, captain, tx);
                return;
            }
        };
        let (id, by) = (item.id.clone(), Responder::User);
        let command = match reply {
            Reply::Answer(answer) => InboxCommand::Answer {
                board,
                item: id,
                answer,
                by,
            },
            Reply::Dismiss | Reply::Discuss => InboxCommand::Dismiss {
                board,
                item: id,
                by,
            },
        };
        let settle = |app: &mut Self, tx: &mut Tx| {
            if app.apply(command, tx).is_some() {
                app.settle_bridge();
                app.focus_queue(tx);
            }
        };
        match hears {
            Some(minion) => {
                let message = messages::answer(item, &says, by);
                self.tell_coordinator(minion, message, would_have, settle, tx);
            }
            None => settle(self, tx),
        }
    }

    /// Brings an item to the captain, who then holds it. What the minion wrote stands between marks that nobody may
    /// guess, which the engine makes as it is sent.
    fn discuss(
        &mut self,
        board: BoardId,
        item: &InboxItem,
        captain: Option<&CoordinatorThread>,
        tx: &mut Tx,
    ) {
        let Some(captain) = captain.cloned() else {
            self.warn("This board has no captain yet.", tx);
            return;
        };
        let would_have = format!("bring “{}” to the captain", item.display_summary());
        let id = item.linked_card_id();
        let card = id.and_then(|id| self.view()?.card(id).cloned());
        let about = item.clone();
        let send = move |desk: &Desk| {
            let message = messages::discuss(&about, card.as_ref(), &desk.tools.fence());
            let request = SendRequest {
                message,
                automated: false,
            };
            desk.tools.out.send_to_coordinator(&captain, &request)
        };
        let hold = InboxCommand::Hold {
            board,
            item: item.id.clone(),
            held: true,
        };
        let sent = move |app: &mut Self, outcome: Sent<()>, tx: &mut Tx| {
            if matches!(outcome, Sent::Done(())) && app.apply(hold, tx).is_some() {
                app.settle_bridge();
                app.focus_queue(tx);
            }
        };
        self.act_outside(would_have, send, sent, tx);
    }

    /// Hides "Your Turn" for a card until its agent runs again.
    pub(super) fn dismiss_turn(&mut self, card: CardId, tx: &mut Tx) {
        if self
            .apply(CardCommand::DismissTurn(card, true), tx)
            .is_some()
        {
            self.settle_bridge();
            self.focus_queue(tx);
        }
    }

    /// Shows an item where it lives: the agent's chat, the mission's, or the board's inbox.
    pub(super) fn open_item(&mut self, item: &Item, tx: &mut Tx) {
        let command = match &item.kind {
            ItemKind::AgentRequest(waiting) => detail::open_card(self, waiting.card_id),
            ItemKind::Card { card_id, .. } => detail::open_card(self, *card_id),
            ItemKind::MissionQuestion { mission_id, .. }
            | ItemKind::MissionContinue { mission_id, .. } => {
                Command::OpenLink(DeepLink::Mission(*mission_id))
            }
            ItemKind::Inbox(_) => Command::OpenLink(DeepLink::Inbox(item.board_id)),
        };
        self.run(command, tx);
    }
}
