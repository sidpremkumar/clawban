//! How often each pull request is read again, and when all reading waits for the rate limit.

use clawban_domain::pr::{PrChecks, PrDetails, PrState};
use clawban_domain::time::{Span, Timestamp};

use super::wire::RateLimit;

/// Something is moving: it is queued, its checks run, it just changed, or its agent is at work.
pub const HOT: Span = Span::seconds(60);
pub const OPEN: Span = Span::minutes(3);
pub const DRAFT: Span = Span::minutes(5);
pub const CLOSED: Span = Span::minutes(30);
/// How long one stays hot after it changed.
pub const RECENT_CHANGE: Span = Span::minutes(10);
/// How long to wait after a pull request couldn't be read.
pub const AFTER_FAILURE: Span = Span::minutes(5);
/// A forced refresh still skips what was read this recently.
pub const FORCED_MIN_AGE: Span = Span::seconds(5);
/// Reading waits when fewer GraphQL points than this are left.
pub const LOW_BUDGET: u32 = 200;
/// How long to wait after GitHub said the limit is used up; it doesn't say until when.
pub const AFTER_RATE_LIMIT: Span = Span::minutes(10);

/// How long until a pull request is read again. `None` means never: it is merged and its agent is done.
pub fn interval(
    details: Option<&PrDetails>,
    is_agent_working: bool,
    changed_at: Option<Timestamp>,
    now: Timestamp,
) -> Option<Span> {
    let Some(d) = details else {
        return Some(HOT);
    };
    let just_changed = changed_at.is_some_and(|at| now.since(at) < RECENT_CHANGE);
    match d.state {
        PrState::Merged => is_agent_working.then_some(CLOSED),
        PrState::Closed => Some(CLOSED),
        PrState::Open if is_agent_working => Some(HOT),
        PrState::Open if d.is_draft => Some(DRAFT),
        PrState::Open if d.in_merge_queue || d.checks == PrChecks::Pending || just_changed => {
            Some(HOT)
        }
        PrState::Open => Some(OPEN),
    }
}

/// One pull request's place in the schedule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub url: String,
    pub fetched_at: Option<Timestamp>,
    pub failed_at: Option<Timestamp>,
    pub interval: Option<Span>,
}

/// The links to read now. Once anything is due, those past half their interval ride along: a batch costs the same for
/// one as for twenty, and it keeps their schedules together.
pub fn select(entries: &[Entry], force: bool, now: Timestamp) -> Vec<String> {
    let (mut due, mut early) = (Vec::new(), Vec::new());
    for entry in entries {
        let failed_lately = entry
            .failed_at
            .is_some_and(|at| now.since(at) < AFTER_FAILURE);
        if failed_lately && !force {
            continue;
        }
        let Some(fetched_at) = entry.fetched_at else {
            due.push(entry.url.clone());
            continue;
        };
        let Some(interval) = entry.interval else {
            continue;
        };
        let age = now.since(fetched_at);
        let is_due = if force {
            age > FORCED_MIN_AGE
        } else {
            age >= interval
        };
        if is_due {
            due.push(entry.url.clone());
        } else if now + age >= fetched_at + interval {
            // As old again, and it would be due.
            early.push(entry.url.clone());
        }
    }
    if !due.is_empty() {
        due.append(&mut early);
    }
    due
}

/// Until when to stop reading, when a response says the budget is low.
pub fn pause_after(limit: Option<RateLimit>, now: Timestamp) -> Option<Timestamp> {
    let limit = limit.filter(|l| l.remaining < LOW_BUDGET)?;
    Some(limit.reset_at.max(now + Span::minutes(1)))
}
