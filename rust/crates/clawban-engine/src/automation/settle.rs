//! Settling the thread of a card that is in Done, once for each stay there.

use clawban_domain::agent_runtime::RuntimeKind;
use clawban_domain::board::Board;
use clawban_domain::board::column::ColumnRole;
use clawban_domain::card::Card;
use clawban_domain::card::agent::AgentStatus;
use clawban_domain::card::automation::AutomationAction;
use clawban_domain::time::{Span, Timestamp};

pub const RETRY: Span = Span::seconds(180);
pub const MAX_ATTEMPTS: u32 = 3;

/// How far Clawban got with settling one thread.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Attempts {
    #[default]
    None,
    Failed {
        count: u32,
        last: Timestamp,
    },
    /// Not tried again until the card comes back to Done, or the next launch.
    GaveUp,
}

impl Attempts {
    pub fn may_try(self, now: Timestamp) -> bool {
        match self {
            Self::None => true,
            Self::Failed { last, .. } => now.since(last) >= RETRY,
            Self::GaveUp => false,
        }
    }

    pub const fn failed(self, now: Timestamp) -> Self {
        let count = match self {
            Self::None => 1,
            Self::Failed { count, .. } => count + 1,
            Self::GaveUp => MAX_ATTEMPTS,
        };
        if count >= MAX_ATTEMPTS {
            Self::GaveUp
        } else {
            Self::Failed { count, last: now }
        }
    }
}

/// What to do about a card's thread.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// The card isn't in Done. The next time it is counts anew.
    NotInDone,
    /// Nothing, for now or for good.
    Leave,
    /// It would be settled, but the user looks after this card.
    HandsOff,
    /// It is settled already.
    IsSettled,
    Settle,
}

/// `is_coordinator`: the thread is a captain's or a minion's, which outlives any card.
pub fn verdict(card: &Card, board: &Board, is_coordinator: bool) -> Verdict {
    let Some(agent) = &card.agent else {
        return Verdict::Leave;
    };
    let mut columns = board.columns.iter();
    let column = columns.find(|c| c.id == card.column_id);
    if column.is_none_or(|c| c.role != ColumnRole::Done) {
        return Verdict::NotInDone;
    }
    if agent.done_settle_handled || is_coordinator || !board.auto_settle_on_done {
        return Verdict::Leave;
    }
    if !AutomationAction::AutoSettle.is_allowed_on(Some(card)) {
        return Verdict::HandsOff;
    }
    if agent.settled {
        return Verdict::IsSettled;
    }
    let panes = agent.rex.as_ref().and_then(|rex| rex.pane_count);
    let shares_its_window =
        agent.effective_runtime() == RuntimeKind::Rex && panes.is_some_and(|count| count > 1);
    let is_busy = agent.is_working() || agent.needs_input();
    if is_busy || agent.status == AgentStatus::Missing || shares_its_window {
        return Verdict::Leave;
    }
    Verdict::Settle
}
