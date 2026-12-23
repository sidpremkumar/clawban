//! What a board's coordinators are still owed, worked out from live state each time it's asked.
//!
//! Decisions that wait on the user aren't here: the sidebar badge counts those.

use crate::board::BoardContext;
use crate::chat::text::clip;
use crate::ids::{BatchId, InboxItemId, ThreadId};
use crate::inbox::review::LatestRun;
use crate::time::{Span, Timestamp};

/// How long an inbox item may wait for the captain's triage before it counts as stalled.
pub const TRIAGE_STALL: Span = Span::minutes(10);

/// Events for one thread that failed every send.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeadLetter {
    pub id: BatchId,
    pub thread_id: ThreadId,
    /// How many events are in it.
    pub events: usize,
    pub attempts: u32,
    pub last_error: Option<String>,
    pub first_failed_at: Option<Timestamp>,
}

/// What is owed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ObligationKind {
    /// Events that never reached their coordinator. Sending them again clears it.
    DeadLetter {
        batch: BatchId,
        thread_id: ThreadId,
        role: String,
        events: usize,
        attempts: u32,
    },
    /// An inbox item the captain hasn't triaged. Sending the digest again clears it.
    UntriagedInbox {
        item: InboxItemId,
        /// The captain's run after it got the item ended badly.
        run_failed: bool,
    },
}

/// One thing a coordinator is owed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Obligation {
    pub kind: ObligationKind,
    /// One line: what is owed.
    pub title: String,
    /// One line: why it is stuck.
    pub detail: String,
    pub since: Timestamp,
}

/// The board's obligations: dead letters, then stalled inbox items, oldest first. `dead_letters` may hold other boards'.
/// `captain_run` is the captain's latest run, when known.
pub fn open(
    on: BoardContext<'_>,
    dead_letters: &[DeadLetter],
    captain_run: Option<LatestRun>,
    now: Timestamp,
) -> Vec<Obligation> {
    if on.board.is_completed() {
        return Vec::new();
    }
    let roles = on.coordinator_roles();
    let dead = dead_letters.iter().filter_map(|letter| {
        let role = roles.get(&letter.thread_id)?;
        let n = letter.events;
        let why = letter
            .last_error
            .as_ref()
            .map_or_else(String::new, |e| format!(": {}", clip(e, 120)));
        Some(Obligation {
            kind: ObligationKind::DeadLetter {
                batch: letter.id,
                thread_id: letter.thread_id.clone(),
                role: role.clone(),
                events: n,
                attempts: letter.attempts,
            },
            title: format!(
                "{n} event{} never reached the {role}",
                if n == 1 { "" } else { "s" }
            ),
            detail: format!("Failed {} sends{why}", letter.attempts),
            since: letter.first_failed_at.unwrap_or(now),
        })
    });
    let mut items: Vec<_> = on
        .board
        .inbox
        .iter()
        .filter(|i| on.board.is_pending_captain_review(i))
        .collect();
    items.sort_by_key(|i| i.created_at);
    let stalled = items.into_iter().filter_map(|item| {
        let since = item.digested_at.unwrap_or(item.created_at);
        let run_failed = item.did_captain_run_fail(captain_run);
        if !run_failed && now.since(since) < TRIAGE_STALL {
            return None;
        }
        let ago = now.since(since).ago();
        let detail = if run_failed {
            "The captain's run failed after it got this".to_owned()
        } else if item.digested_at.is_none() {
            format!("Not sent to the captain yet, filed {ago}")
        } else {
            format!("Sent to the captain {ago}, not triaged")
        };
        Some(Obligation {
            kind: ObligationKind::UntriagedInbox {
                item: item.id.clone(),
                run_failed,
            },
            title: format!(
                "{} awaits captain triage: {}",
                item.kind.label(),
                clip(item.display_summary(), 70)
            ),
            detail,
            since,
        })
    });
    dead.chain(stalled).collect()
}

/// "2 undelivered · 1 untriaged"; empty when nothing is owed.
pub fn summary(obligations: &[Obligation]) -> String {
    let dead = obligations
        .iter()
        .filter(|o| matches!(o.kind, ObligationKind::DeadLetter { .. }))
        .count();
    let untriaged = obligations.len() - dead;
    let parts = [(dead, "undelivered"), (untriaged, "untriaged")];
    parts
        .iter()
        .filter(|(n, _)| *n > 0)
        .map(|(n, what)| format!("{n} {what}"))
        .collect::<Vec<_>>()
        .join(" · ")
}
