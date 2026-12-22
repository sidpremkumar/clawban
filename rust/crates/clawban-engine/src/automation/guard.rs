//! Counting an agent's failures, and pausing what steers it when they go on.

use clawban_domain::board::Board;
use clawban_domain::card::Card;
use clawban_domain::card::agent::CardAgent;
use clawban_domain::card::automation::AutomationAction;
use clawban_domain::card::loop_guard::{Failure, LoopKind, LoopState};
use clawban_domain::card::needs_you::{GENERIC_FAILURE, failure_summary};
use clawban_domain::ids::{CardId, InboxItemId};
use clawban_domain::inbox::messages::Responder;
use clawban_domain::pr::status::is_failing;
use clawban_domain::pr::{PrChecks, PrDetails, PrState};
use clawban_domain::time::Timestamp;

use crate::command::{CardCommand, Command, InboxCommand};
use crate::engine::Engine;

/// Counts a failure on `agent`. The first one that pauses the card files an Inbox item, which comes back as a command.
/// Counting the same attempt twice changes nothing.
pub fn count(
    agent: &mut CardAgent,
    card: &Card,
    board: &Board,
    failure: Failure<'_>,
    id: InboxItemId,
    now: Timestamp,
) -> Option<Command> {
    // Nothing steers a hands-off card, so nothing has to stop.
    if !AutomationAction::Nudge.is_allowed_on(Some(card)) {
        return None;
    }
    let recorded = LoopState::after(agent.loop_state.as_ref(), failure, now);
    if !recorded.incremented {
        return None;
    }
    let mut state = recorded.state;
    let mut command = None;
    if state.is_paused() {
        if let Some(open) = state.open_inbox_item(card, &board.inbox) {
            state.inbox_item_id = Some(open.id.clone());
        } else {
            let item = Box::new(state.inbox_item(id, card, now));
            state.inbox_item_id = Some(item.id.clone());
            let board = board.id;
            command = Some(InboxCommand::Add { board, item }.into());
        }
    }
    agent.loop_state = Some(state);
    command
}

/// Counts the failed run of `agent`.
pub fn count_failed_run(
    agent: &mut CardAgent,
    card: &Card,
    board: &Board,
    id: InboxItemId,
    now: Timestamp,
) -> Option<Command> {
    if !agent.has_failed() {
        return None;
    }
    let at = agent.failed_at.or(agent.updated_at);
    let at = at.map_or("unknown".to_owned(), |at| {
        (at.unix_millis() / 1000).to_string()
    });
    let attempt = format!("agent:{}|{at}", agent.thread_id);
    let summary = failure_summary(agent.failure.as_deref());
    let text = agent.failure.clone();
    let failure = Failure {
        attempt: &attempt,
        text: Some(text.as_deref().unwrap_or(GENERIC_FAILURE)),
        fallback: LoopKind::SteerLoop,
        summary: summary.as_deref(),
    };
    count(agent, card, board, failure, id, now)
}

/// Forgets the failures of `agent`, and answers the open Inbox item about them with `why`.
pub fn reset(agent: &mut CardAgent, board: &Board, why: &str) -> Option<Command> {
    let id = agent.loop_state.take()?.inbox_item_id?;
    let mut inbox = board.inbox.iter();
    inbox.find(|item| item.is_open() && item.id == id)?;
    let answer = InboxCommand::Answer {
        board: board.id,
        item: id,
        answer: why.to_owned(),
        by: Responder::User,
    };
    Some(answer.into())
}

/// Clears a card's loop guard and stores that.
pub fn reset_card(engine: &Engine, card: CardId, why: &str) {
    let done = engine.decide(|work, _| {
        let commands = work.cards.get(card).and_then(|card| {
            let mut agent = card.agent.clone()?;
            agent.loop_state.as_ref()?;
            let board = work.boards.get(card.board_id)?;
            let answer = reset(&mut agent, board, why);
            let agent = CardCommand::SetAgent(card.id, Some(Box::new(agent)));
            Some(std::iter::once(agent.into()).chain(answer).collect())
        });
        (commands.unwrap_or_default(), ())
    });
    // Its card is there, or there is nothing to do.
    let _ = done;
}

/// What a pull request's checks mean for the agent that opened it. `known` is what GitHub said about the others.
pub fn after_checks(
    agent: &mut CardAgent,
    card: &Card,
    board: &Board,
    pull: &PrDetails,
    known: impl Fn(&str) -> Option<PrDetails>,
    id: InboxItemId,
    now: Timestamp,
) -> Option<Command> {
    let number = pull.number;
    let is_ci = agent
        .loop_state
        .as_ref()
        .is_some_and(|state| state.kind == LoopKind::CiLoop);
    match (pull.state, pull.checks) {
        (PrState::Merged, _) if is_ci => reset(agent, board, &format!("PR #{number} merged")),
        (PrState::Open, PrChecks::Passing) => {
            let mut others = agent.pull_requests.iter().filter(|pr| pr.url != pull.url);
            if others.any(|pr| is_failing((pr, known(&pr.url).as_ref()))) {
                return None;
            }
            reset(agent, board, &format!("PR #{number} checks passing"))
        }
        (PrState::Open, PrChecks::Failing) => {
            let filled = |text: &Option<String>| text.clone().filter(|text| !text.is_empty());
            let head = filled(&pull.head_sha).or_else(|| filled(&pull.head_ref_name));
            let head = head.unwrap_or_else(|| format!("pr-{number}"));
            let sha = pull.head_sha.as_ref().map(|sha| {
                let short: String = sha.chars().take(7).collect();
                format!(" ({short})")
            });
            let failure = Failure {
                attempt: &format!("pr:{}|{head}", pull.url),
                text: Some(&format!("PR #{number} CI checks failing: {}", pull.title)),
                fallback: LoopKind::CiLoop,
                summary: Some(&format!(
                    "PR #{number} checks failing{}",
                    sha.unwrap_or_default()
                )),
            };
            count(agent, card, board, failure, id, now)
        }
        _ => None,
    }
}
