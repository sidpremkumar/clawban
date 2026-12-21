//! What "Your Turn" means to the user: which waiting card comes first, what the captain says they are to do there, and
//! a reminder when one sits too long.

use crate::board::mission_facts::{MissionFacts, stage_tag};
use crate::board::{Board, BoardContext};
use crate::card::Card;
use crate::chat::text::one_line;
use crate::coordinator::nudge::{self, ReminderState};
use crate::inbox::InboxItem;
use crate::time::{Span, Timestamp};

/// How many hours a card waits before the first reminder, unless the user chose otherwise.
pub const DEFAULT_REMIND_HOURS: i64 = 4;
pub const REMIND_EVERY: Span = Span::hours(24);
pub const MAX_REMINDERS: u32 = 3;
/// Older waits get no reminder.
pub const MAX_AGE: Span = Span::days(7);

/// The newest open decision or action about the card.
pub fn ask<'b>(card: &Card, on: &'b Board) -> Option<&'b InboxItem> {
    on.open_asks_about(card.id).last()
}

/// When the card began waiting on the user: the captain's ask, else the agent's finish.
pub fn waiting_since(card: &Card, on: &Board) -> Option<Timestamp> {
    let finished = || {
        card.agent
            .as_ref()
            .and_then(|a| a.last_finished_at.or(a.updated_at))
    };
    ask(card, on).map(|i| i.created_at).or_else(finished)
}

fn card_stage_tag(card: &Card, on: BoardContext<'_>) -> Option<String> {
    let mission = on.mission(card.mission_id?)?;
    mission
        .stage_cards
        .iter()
        .position(|c| *c == Some(card.id))
        .map(stage_tag)
}

/// The second line of a "Your Turn" row: the stage, what the captain asks, how long it has waited.
pub fn detail(card: &Card, on: BoardContext<'_>, now: Timestamp) -> String {
    let what = match ask(card, on.board) {
        Some(ask) => Some(one_line(&ask.summary, 70)),
        None if on.board.captain.is_some() => Some("waiting for the captain's summary".to_owned()),
        None => card.linear_issue().map(|l| l.identifier.clone()),
    };
    let waited = waiting_since(card, on.board).map(|since| now.since(since).compact());
    card_stage_tag(card, on)
        .into_iter()
        .chain(what)
        .chain(waited)
        .collect::<Vec<_>>()
        .join("  ·  ")
}

/// Mission cards first, in the order of their missions, then the rest; within each, the longest wait first.
pub fn order<'c>(cards: impl IntoIterator<Item = &'c Card>, on: BoardContext<'_>) -> Vec<&'c Card> {
    let mut out: Vec<_> = cards.into_iter().collect();
    out.sort_by_cached_key(|c| {
        let mission = c
            .mission_id
            .and_then(|id| on.missions.iter().position(|m| m.id == id));
        let since = waiting_since(c, on.board);
        (mission.unwrap_or(usize::MAX), since.is_none(), since)
    });
    out
}

/// How many of a mission's cards wait on the user.
pub fn waiting_count(
    mission: &MissionFacts,
    cards: &[Card],
    on: BoardContext<'_>,
    now: Timestamp,
) -> usize {
    cards
        .iter()
        .filter(|c| c.mission_id == Some(mission.id) && on.awaits_user(c, now))
        .count()
}

/// The state to record if the user is due a reminder about the card now: `after` into the wait, then daily, at most
/// [`MAX_REMINDERS`] times. Not while a coordinator has the card, the user is talking it through or has answered
/// elsewhere, or it is hands-off.
pub fn reminder_due(
    card: &Card,
    on: BoardContext<'_>,
    now: Timestamp,
    after: Span,
) -> Option<ReminderState> {
    let board = on.board;
    if board.is_completed() || card.hands_off || !board.agent_handed_back(card) {
        return None;
    }
    let since = waiting_since(card, board)?;
    let age = now.since(since);
    if age < after || age > MAX_AGE || nudge::coordinator_has_it(card, on, now) {
        return None;
    }
    if board
        .open_asks_about(card.id)
        .any(|i| i.discussed_at.is_some() || i.user_spoke_at.is_some())
    {
        return None;
    }
    let sent = card.agent.as_ref().and_then(|a| a.reminder);
    ReminderState::next(sent, since, now, REMIND_EVERY, MAX_REMINDERS)
}

/// A notification.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    pub title: String,
    pub body: String,
}

/// The reminder's words.
pub fn reminder_text(card: &Card, on: &Board, state: ReminderState, now: Timestamp) -> Notice {
    let waited = now.since(state.since).compact();
    let name = one_line(&card.title, 60);
    Notice {
        title: if state.count > 1 {
            format!("Still waiting on you ({waited})")
        } else {
            format!("Waiting on you for {waited}")
        },
        body: match ask(card, on) {
            Some(ask) => format!("{name} — {}", one_line(&ask.summary, 90)),
            None => name,
        },
    }
}
