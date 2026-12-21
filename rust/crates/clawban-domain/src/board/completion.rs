//! Completing a board: which threads it settles, and what the confirmation says.

use super::{BoardContext, BoardIcon};
use crate::agent_runtime::RuntimeKind;
use crate::card::Card;
use crate::card::agent::{AgentStatus, CardAgent};
use crate::ids::{CardId, ThreadId};
use crate::pr::PrState;

/// What completing a board settles.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CompletionPlan {
    /// The captain's and minion's T3 threads, whatever they're doing.
    pub coordinator_threads: Vec<ThreadId>,
    /// The T3 threads of the open missions' mates. Reopening the board unsettles them.
    pub mission_mate_threads: Vec<ThreadId>,
    /// Cards whose agent is finished.
    pub cards: Vec<CardId>,
    /// Agents left alone: running, waiting on the user, failed, or with an open pull request.
    pub skipped: usize,
}

/// The agent is done: nothing running or waiting, and every pull request merged or closed.
pub fn is_finished(agent: &CardAgent) -> bool {
    matches!(agent.status, AgentStatus::Completed | AgentStatus::Idle)
        && !agent.is_working()
        && !agent.needs_input()
        && agent
            .pull_requests
            .iter()
            .all(|pr| matches!(pr.state, Some(PrState::Merged | PrState::Closed)))
}

/// The T3 threads of the open missions' mates that aren't settled.
pub fn mission_mate_threads(on: BoardContext<'_>) -> Vec<ThreadId> {
    let mates = on
        .missions
        .iter()
        .filter(|m| m.is_open())
        .filter_map(|m| m.live_mate());
    mates
        .filter(|m| m.thread.effective_runtime() == RuntimeKind::T3)
        .map(|m| m.thread.thread_id.clone())
        .collect()
}

impl CompletionPlan {
    /// What completing the board settles. Threads already settled or gone aren't counted.
    pub fn new(on: BoardContext<'_>, cards: &[Card]) -> Self {
        let captain = on.board.captain.as_ref().map(|c| &c.thread);
        let minion = on.board.minion.as_ref().map(|m| &m.thread);
        let coordinators = captain
            .into_iter()
            .chain(minion)
            .filter(|t| t.effective_runtime() == RuntimeKind::T3);
        let mut plan = Self {
            coordinator_threads: coordinators.map(|t| t.thread_id.clone()).collect(),
            mission_mate_threads: mission_mate_threads(on),
            cards: Vec::new(),
            skipped: 0,
        };
        for card in cards.iter().filter(|c| c.board_id == on.board.id) {
            let Some(agent) = &card.agent else { continue };
            if agent.settled
                || agent.status == AgentStatus::Missing
                || on.is_coordinator(&agent.thread_id)
            {
                continue;
            }
            if is_finished(agent) {
                plan.cards.push(card.id);
            } else {
                plan.skipped += 1;
            }
        }
        plan
    }

    /// How many threads it settles.
    pub fn settle_count(&self) -> usize {
        self.coordinator_threads.len() + self.mission_mate_threads.len() + self.cards.len()
    }

    /// The confirmation's text.
    pub fn message(&self, runtime: RuntimeKind) -> String {
        let noun = if runtime == RuntimeKind::Rex {
            "Rex pane"
        } else {
            "T3 thread"
        };
        let plural = |n: usize| if n == 1 { "" } else { "s" };
        let mut what = Vec::new();
        match self.coordinator_threads.len() {
            0 => {}
            1 => what.push("the captain".to_owned()),
            _ => what.push("the captain and minion".to_owned()),
        }
        match self.mission_mate_threads.len() {
            0 => {}
            1 => what.push("1 mission's mate".to_owned()),
            n => what.push(format!("{n} missions' mates")),
        }
        if !self.cards.is_empty() {
            what.push(format!(
                "{} finished agent{}",
                self.cards.len(),
                plural(self.cards.len())
            ));
        }
        let mut parts = Vec::new();
        match self.settle_count() {
            0 => parts.push(format!("No {noun}s to settle.")),
            n => parts.push(format!(
                "Settles {n} {noun}{} ({}).",
                plural(n),
                what.join(" and ")
            )),
        }
        if self.skipped > 0 {
            let s = plural(self.skipped);
            parts.push(format!(
                "Skips {} agent{s} still running, waiting on you, failed, or with an open PR.",
                self.skipped
            ));
        }
        parts.push(
            "The board's captain and minion get no more updates until you reopen it. Cards stay editable.".to_owned(),
        );
        parts.join(" ")
    }
}

/// The icon the sidebar draws: a green check while the board is completed, else its own.
pub fn sidebar_icon(board: &super::Board) -> Option<BoardIcon> {
    if board.is_completed() {
        Some(BoardIcon::Emoji("✅".to_owned()))
    } else {
        board.icon.clone()
    }
}
