//! Which agents and pull requests to look at again when the app comes back to the front.

use std::collections::HashSet;

use super::Card;
use super::agent::AgentStatus;
use crate::agent_runtime::RuntimeKind;
use crate::ids::CardId;
use crate::pr::PrDetails;
use crate::pr::status::shown_state;
use crate::time::{Span, Timestamp};

/// The least time between two refreshes.
pub const MIN_INTERVAL: Span = Span::seconds(10);
/// The most lookups at once: the targets are split into chunks of this size.
pub const MAX_CONCURRENT: usize = 4;

/// Whether to refresh now.
pub fn should_run(now: Timestamp, last: Option<Timestamp>, in_flight: bool) -> bool {
    !in_flight && last.is_none_or(|last| now.since(last) >= MIN_INTERVAL)
}

/// Cards whose thread is worth asking about. Missing threads and settled Rex panes stay as they are.
pub fn agent_targets(cards: &[Card]) -> Vec<CardId> {
    let is_target = |card: &&Card| {
        let is_over = |settled, runtime| settled && runtime == RuntimeKind::Rex;
        let agent = card
            .agent
            .as_ref()
            .filter(|a| a.status != AgentStatus::Missing);
        agent.is_some_and(|a| !is_over(a.settled, a.effective_runtime()))
    };
    cards.iter().filter(is_target).map(|c| c.id).collect()
}

/// The links of pull requests whose state can still change, each once.
pub fn pr_targets<'c, 'd>(
    cards: &'c [Card],
    details: impl Fn(&str) -> Option<&'d PrDetails>,
) -> Vec<&'c str> {
    let mut seen = HashSet::new();
    let prs = cards
        .iter()
        .filter_map(|c| c.agent.as_ref())
        .flat_map(|a| &a.pull_requests);
    prs.filter(|pr| shown_state((pr, details(&pr.url))).is_live() && seen.insert(&pr.url))
        .map(|pr| pr.url.as_str())
        .collect()
}
