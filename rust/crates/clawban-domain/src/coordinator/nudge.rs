//! Keeps work that waits on the user from getting lost.
//!
//! When a card's agent hands the work back or fails, the board's minion (or captain) hears about it once, and one
//! message is easy to misread or drop. So a card still waiting after [`FIRST_AFTER`], with nothing in the Inbox about
//! it since, is raised again, then every [`REPEAT_EVERY`], at most [`MAX_NUDGES`] times per wait.

use serde::{Deserialize, Serialize};

use super::report;
use crate::board::{Board, BoardContext};
use crate::card::Card;
use crate::card::automation::AutomationAction;
use crate::time::{Span, Timestamp};

/// How often to look.
pub const CHECK_INTERVAL: Span = Span::seconds(60);
pub const FIRST_AFTER: Span = Span::minutes(10);
pub const REPEAT_EVERY: Span = Span::hours(2);
pub const MAX_NUDGES: u32 = 3;
/// Older waits are left alone.
pub const MAX_AGE: Span = Span::days(3);

/// What was sent about a card's current wait.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReminderState {
    /// When the wait began. A new wait starts the count over.
    pub since: Timestamp,
    pub count: u32,
    pub last_at: Timestamp,
}

impl ReminderState {
    /// The state after one more reminder now, or `None` when it's too soon or `max` were sent for this wait.
    pub fn next(
        previous: Option<Self>,
        since: Timestamp,
        now: Timestamp,
        every: Span,
        max: u32,
    ) -> Option<Self> {
        let sent = previous.filter(|p| p.since == since);
        let is_due = sent.is_none_or(|p| p.count < max && now.since(p.last_at) >= every);
        is_due.then(|| Self {
            since,
            count: sent.map_or(0, |p| p.count) + 1,
            last_at: now,
        })
    }
}

/// Why a card waits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    YourTurn,
    Failed,
}

/// Why and since when a card waits on the user. An agent that needs input isn't here: its question goes to the captain.
pub fn waiting(card: &Card, on: &Board) -> Option<(Reason, Timestamp)> {
    let agent = card.agent.as_ref()?;
    let handed_back = agent
        .last_finished_at
        .or(agent.updated_at)
        .filter(|_| on.agent_handed_back(card));
    let failed = agent
        .failed_at
        .or(agent.updated_at)
        .filter(|_| on.has_failed_agent(card));
    handed_back
        .map(|at| (Reason::YourTurn, at))
        .or(failed.map(|at| (Reason::Failed, at)))
}

/// A coordinator has the card, and the user isn't to act on it yet: its agent handed the work back, the coordinator
/// hears about the card, and it hasn't raised it with the user. Ends when it does, when its nudges are spent, or when
/// the wait is older than [`MAX_AGE`].
pub fn coordinator_has_it(card: &Card, on: BoardContext<'_>, now: Timestamp) -> bool {
    let Some(agent) = card.agent.as_ref().filter(|a| !a.is_loop_paused()) else {
        return false;
    };
    if !on.board.agent_handed_back(card) || report::events_thread(card, on).is_none() {
        return false;
    }
    if on
        .board
        .open_asks_about(card.id)
        .any(|i| on.board.inbox_item_needs_user(i))
    {
        return false;
    }
    let Some(since) = agent.last_finished_at.or(agent.updated_at) else {
        return false;
    };
    let is_spent = agent
        .nudge
        .is_some_and(|n| n.since == since && n.count >= MAX_NUDGES);
    now.since(since) <= MAX_AGE && !is_spent
}

/// The Inbox already has it: an open item about the card, or one raised since the wait began (the user has decided).
fn is_covered(card: &Card, on: &Board, since: Timestamp) -> bool {
    on.inbox
        .iter()
        .any(|i| (i.is_open() || i.created_at >= since) && i.linked_card_id() == Some(card.id))
}

/// The state to record if the card is due a nudge now.
pub fn due(card: &Card, on: &Board, now: Timestamp) -> Option<(Reason, ReminderState)> {
    let agent = card.agent.as_ref()?;
    if on.is_completed()
        || !AutomationAction::Nudge.is_allowed_on(Some(card))
        || agent.is_loop_paused()
    {
        return None;
    }
    let (reason, since) = waiting(card, on)?;
    if !(FIRST_AFTER..=MAX_AGE).contains(&now.since(since)) || is_covered(card, on, since) {
        return None;
    }
    ReminderState::next(agent.nudge, since, now, REPEAT_EVERY, MAX_NUDGES)
        .map(|state| (reason, state))
}

/// The line for the minion or, on a board without one, the captain.
pub fn line(
    card: &Card,
    reason: Reason,
    state: ReminderState,
    has_minion: bool,
    now: Timestamp,
) -> String {
    let waited = now.since(state.since).compact();
    let bring_it = if has_minion {
        "put it in the user's Inbox (`clawban_tell_mate`), with its questions as options and your pick"
    } else {
        "tell the user (`clawban_notify_user`) and ask them with options"
    };
    let again = if state.count > 1 {
        format!(" (reminder {} of {MAX_NUDGES})", state.count)
    } else {
        String::new()
    };
    let what = match reason {
        Reason::YourTurn => format!(
            "still waiting on the user{again}: its agent finished {waited} ago and is idle until someone messages it, and \
             nothing in the Inbox is about it. Read the agent (`clawban_read_agent`). If it ends with a plan, a proposal \
             or questions for the user, {bring_it}. If it stopped partway, saying what it would do next, send it on \
             (`clawban_send_to_agent`). If its work is done, move the card to Done or settle its thread \
             (`clawban_settle_thread`) so it stops waiting"
        ),
        Reason::Failed => format!(
            "still waiting on the user{again}: its agent failed {waited} ago and nothing in the Inbox is about it. Read \
             the agent (`clawban_read_agent`). If the failure is one you can fix (retry, a fresh agent, a clearer brief), \
             fix it; if it's the user's to sort out, {bring_it}"
        ),
    };
    report::line(card, &what)
}
