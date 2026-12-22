//! What the Bridge's buttons do.
//!
//! Nothing leaves Clawban from here. What would have to be sent (an answer to the minion, an item brought to the captain)
//! is shown as a dry run, and a live build says that it can't send yet: the app gets the engine's way out
//! (`clawban_engine::outbound`) when S15 wires it into the services.

use clawban_domain::board::link::DeepLink;
use clawban_domain::bridge::{Item, ItemKind};
use clawban_domain::ids::{BoardId, CardId, MissionId, QuestionId};
use clawban_domain::inbox::InboxItem;
use clawban_domain::inbox::messages::Responder;
use clawban_domain::mission::MissionEvent;
use clawban_engine::command::{CardCommand, InboxCommand, MissionCommand};
use clawban_kit::ui::DryRunNotice;
use rune::Tx;

use super::detail;
use super::forms;
use crate::shell::command::Command;
use crate::shell::state::{AppState, Phase};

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

    /// Asks before something is sent or started outside Clawban. When this copy doesn't act on the world, it tells the
    /// user what it would have done.
    pub fn may_act(&mut self, would_have: impl Into<String>, tx: &mut Tx) -> bool {
        if self.is_live() {
            return true;
        }
        self.show_toast(DryRunNotice::new(would_have).toast(), tx);
        false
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
            self.may_act(would_have, tx);
        }
    }

    /// Answers, dismisses or discusses an inbox item. The one who waits for it hears it first; only then it is settled.
    pub(super) fn reply_to(&mut self, board: BoardId, item: &InboxItem, reply: Reply, tx: &mut Tx) {
        let view = self.view();
        let Some(on) = view.as_ref().and_then(|view| view.board(board)) else {
            return;
        };
        let about = item.display_summary();
        let (hears, would_have) = match &reply {
            Reply::Answer(answer) => (
                on.minion.is_some(),
                format!("answer the minion about “{about}”: {answer}"),
            ),
            Reply::Dismiss => (
                item.kind.needs_user() && on.minion.is_some(),
                format!("tell the minion that “{about}” is dismissed"),
            ),
            Reply::Discuss if on.captain.is_none() => {
                self.warn("This board has no captain yet.", tx);
                return;
            }
            Reply::Discuss => (true, format!("bring “{about}” to the captain")),
        };
        if hears {
            if self.may_act(would_have, tx) {
                self.warn("This build can't send messages to agents yet.", tx);
            }
            return;
        }
        let (item, by) = (item.id.clone(), Responder::User);
        let command = match reply {
            Reply::Answer(answer) => InboxCommand::Answer {
                board,
                item,
                answer,
                by,
            },
            Reply::Dismiss | Reply::Discuss => InboxCommand::Dismiss { board, item, by },
        };
        if self.apply(command, tx).is_some() {
            self.settle_bridge();
            self.focus_queue(tx);
        }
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
