//! What the user sent that is still on its way. Until it is known what came of it the same thing isn't sent again: its
//! buttons are off, and the keys that do the same send nothing.

use std::fmt::Display;

use clawban_domain::ids::{BoardId, CardId, InboxItemId, MissionId};
use clawban_domain::pr::ids::PrId;
use clawban_engine::outbound::Answer;
use clawban_engine::services::Desk;
use rune::Tx;

use super::state::AppState;
use crate::screens::bridge::act::Sent;

/// What can be on its way once at a time.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Sending {
    /// An inbox item's answer or dismissal, or the captain hearing of it.
    Inbox(BoardId, InboxItemId),
    /// The captain being asked for the board's canvas.
    BoardCanvas(BoardId),
    /// A mission's coordinator being asked for its plan's canvas.
    PlanCanvas(MissionId),
    /// A card's agent being settled, taken back out or let go of.
    LetGo(CardId),
    /// The chat about a pull request being started on a review board.
    ReviewChat(BoardId, PrId),
    /// A new buddy being started on a review board.
    ReviewBuddy(BoardId),
}

impl AppState {
    pub fn is_sending(&self, what: &Sending) -> bool {
        self.sending.contains(what)
    }

    /// [`Self::act_outside`], unless `what` is on its way already. It can be sent again once `done` hears.
    pub fn act_once<T: Send + 'static, E: Display>(
        &mut self,
        what: Sending,
        would_have: impl Into<String>,
        act: impl FnOnce(&Desk) -> Result<Answer<T>, E> + Send + 'static,
        done: impl FnOnce(&mut Self, Sent<T>, &mut Tx) + Send + 'static,
        tx: &mut Tx,
    ) {
        if !self.sending.insert(what.clone()) {
            return;
        }
        let sent = what.clone();
        let heard = move |app: &mut Self, outcome: Sent<T>, tx: &mut Tx| {
            app.sending.remove(&sent);
            done(app, outcome, tx);
        };
        if !self.act_outside(would_have, act, heard, tx) {
            self.sending.remove(&what);
        }
    }
}
