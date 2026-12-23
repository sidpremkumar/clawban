//! When an agent is looked at again.

use clawban_domain::agent_runtime::RuntimeKind;
use clawban_domain::card::agent::CardAgent;
use clawban_domain::time::{Span, Timestamp};

use super::agent::AgentState;

/// Between two looks at an agent that is at work, while the app is in front.
pub const LIVE: Span = Span::seconds(5);
/// The same while it isn't.
pub const IN_BACKGROUND: Span = Span::seconds(20);
/// Between two looks at a thread that finished: it may open a pull request, or go on.
pub const FINISHED: Span = Span::seconds(60);
/// Between two looks at a thread whose work merged, when T3 didn't say that it ran again.
pub const MERGED: Span = Span::minutes(10);

/// How long what T3 said about an agent at work holds while T3 writes nothing. Some of it hangs on the clock, and T3's
/// CLI is asked now and then whether it says the same as its database.
pub const RECHECK_LIVE: Span = Span::seconds(60);
/// How long nothing T3 has is read again while it writes nothing.
pub const RECHECK_ALL: Span = Span::minutes(10);

/// Whether a look can find something new: there was none since T3 last wrote.
pub fn can_differ(
    agent: &CardAgent,
    last_look: Option<Timestamp>,
    quiet_since: Timestamp,
    now: Timestamp,
) -> bool {
    last_look.is_none_or(|last| {
        let is_live = AgentState::of(agent).is_live();
        last < quiet_since || (is_live && now.since(last) >= RECHECK_LIVE)
    })
}

/// Whether a thread whose work merged is looked at again: once after a launch, when it finished a run since, and now
/// and then.
pub fn rechecks_merged(
    last_look: Option<Timestamp>,
    finished_at: Option<Timestamp>,
    now: Timestamp,
) -> bool {
    last_look.is_none_or(|last| {
        finished_at.is_some_and(|finished| finished > last) || now.since(last) >= MERGED
    })
}

/// Whether an agent is worth a look at all. How often is [`LIVE`]'s to say. `is_unsettled`: T3 shows its settled thread
/// as taken back out.
pub fn wants_look(
    agent: &CardAgent,
    last_look: Option<Timestamp>,
    is_unsettled: bool,
    now: Timestamp,
) -> bool {
    match AgentState::of(agent) {
        state if state.is_live() => true,
        AgentState::Missing => false,
        AgentState::Settled if agent.effective_runtime() == RuntimeKind::Rex => false,
        AgentState::Settled if agent.all_prs_done() => is_unsettled,
        _ if agent.all_prs_done() => rechecks_merged(last_look, agent.last_finished_at, now),
        _ => last_look.is_none_or(|last| now.since(last) > FINISHED),
    }
}
