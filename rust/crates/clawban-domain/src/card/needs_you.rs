//! What a card that waits on the user wants, in one sentence.

use super::Card;
use super::agent::RequestKind;
use crate::board::BoardContext;
use crate::chat::text::one_line;
use crate::time::Timestamp;

/// Why a card waits on the user. The card and the bar over the board both say it with these words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NeedsYou {
    /// "Needs a secret from you", "Agent finished, your turn".
    pub headline: String,
    /// What exactly, when the agent said.
    pub detail: Option<String>,
    pub failed: bool,
}

impl NeedsYou {
    /// What `card` wants, or `None` when it doesn't wait on the user.
    pub fn of(card: &Card, on: BoardContext<'_>, now: Timestamp) -> Option<Self> {
        let agent = card.agent.as_ref()?;
        if let Some(state) = agent
            .loop_state
            .as_ref()
            .filter(|_| on.board.has_loop_paused_agent(card))
        {
            return Some(Self {
                headline: state.badge_label(),
                detail: state.summary.clone(),
                failed: true,
            });
        }
        if on.board.has_failed_agent(card) {
            let why = failure_summary(agent.failure.as_deref());
            return Some(Self {
                headline: AGENT_FAILED.to_owned(),
                detail: why,
                failed: true,
            });
        }
        if agent.needs_input() {
            let headline = agent
                .waiting_kind
                .map_or("Waiting for you", RequestKind::headline)
                .to_owned();
            return Some(Self {
                headline,
                detail: agent.waiting_request.clone(),
                failed: false,
            });
        }
        on.awaits_user(card, now).then(|| Self {
            headline: "Agent finished, your turn".to_owned(),
            detail: None,
            failed: false,
        })
    }
}

const AGENT_FAILED: &str = "Agent failed";
/// What the T3 integration records when a run failed without saying why.
pub const GENERIC_FAILURE: &str = "The agent's run failed in T3 (no error details).";

fn is_layout_unapproved(lower: &str) -> bool {
    lower.contains("worktreelayout in t3.json") && lower.contains("approved")
}

/// A failure in a few words, or `None` when the runtime said nothing useful.
pub fn failure_summary(failure: Option<&str>) -> Option<String> {
    let failure = failure.filter(|f| *f != GENERIC_FAILURE)?;
    let lower = failure.to_lowercase();
    let known = [
        (
            lower.contains("branch_already_exists"),
            "Workspace setup failed: branch already exists",
        ),
        (
            is_layout_unapproved(&lower),
            "Workspace setup failed: worktree command not approved",
        ),
        (
            lower.contains("worktree layout command"),
            "Workspace setup failed: worktree command failed",
        ),
        (
            lower.starts_with("workspace preparation failed"),
            "Workspace setup failed",
        ),
        (
            lower.contains("provider could not start"),
            "Provider couldn't start the turn",
        ),
    ];
    let summary = match known.into_iter().find(|(is, _)| *is) {
        Some((_, words)) => words.to_owned(),
        // The runtime's own title: the text before the first colon.
        None => one_line(
            failure
                .trim_start_matches(':')
                .split(':')
                .next()
                .unwrap_or(failure),
            60,
        ),
    };
    (summary != AGENT_FAILED).then_some(summary)
}
