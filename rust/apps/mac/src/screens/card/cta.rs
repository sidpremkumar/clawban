//! Which one button of the panel is filled, so two never compete.

use clawban_domain::agent_runtime::RuntimeKind;
use clawban_domain::board::Board;
use clawban_domain::card::Card;
use clawban_domain::card::agent::{AgentStatus, CardAgent};
use clawban_domain::card::session::Workspace;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrimaryCta {
    ResetLoop,
    /// The form for the agent's request has the button.
    InlineRequest,
    AnswerInRex,
    RestartInRex,
    OpenChat,
    OpenExternal(RuntimeKind),
    Start(RuntimeKind),
    /// A pane that is gone: there is nothing to open.
    None,
}

/// `runtime` is where an agent would start.
pub fn primary(card: &Card, board: &Board, runtime: RuntimeKind) -> PrimaryCta {
    let Some(agent) = &card.agent else {
        return PrimaryCta::Start(runtime);
    };
    let runtime = agent.effective_runtime();
    let is_rex = runtime == RuntimeKind::Rex;
    let has_stopped = matches!(agent.status, AgentStatus::Failed | AgentStatus::Missing);
    let shows_loop = agent.loop_state.as_ref().is_some_and(|l| l.shows_badge());
    if shows_loop {
        PrimaryCta::ResetLoop
    } else if has_pending_request(agent) {
        PrimaryCta::InlineRequest
    } else if is_rex && agent.needs_input() {
        PrimaryCta::AnswerInRex
    } else if is_rex && has_stopped && Workspace::of(card, Some(board)).rex.is_some() {
        PrimaryCta::RestartInRex
    } else if agent.can_chat() {
        PrimaryCta::OpenChat
    } else if !is_pane_gone(agent) {
        PrimaryCta::OpenExternal(runtime)
    } else {
        PrimaryCta::None
    }
}

/// The agent's pane in Rex is closed.
pub fn is_pane_gone(agent: &CardAgent) -> bool {
    agent.effective_runtime() == RuntimeKind::Rex
        && (agent.status == AgentStatus::Missing || agent.settled)
}

/// The agent waits in T3 for an answer that can be given here.
pub fn has_pending_request(agent: &CardAgent) -> bool {
    agent.effective_runtime() == RuntimeKind::T3
        && agent.needs_input()
        && agent.waiting_request.is_some()
}

/// Under a loop that has to be reset first, the form waits until the user unfolds it.
pub fn shows_request(agent: &CardAgent, cta: PrimaryCta, unfolded: bool) -> bool {
    has_pending_request(agent) && (cta == PrimaryCta::InlineRequest || unfolded)
}

/// Clove didn't remove a worktree because others were made from it.
pub fn is_fork_refusal(why: &str) -> bool {
    why.to_lowercase().contains("fork")
}

#[cfg(test)]
mod tests {
    use clawban_domain::agent_runtime::{RexAgentRef, RexCli, WorktreeKind};
    use clawban_domain::card::agent::RequestKind;
    use clawban_domain::card::loop_guard::{LoopKind, LoopState};
    use clawban_domain::time::Timestamp;

    use super::*;
    use crate::testing::demo_engine;

    fn primary(card: &Card, board: &Board) -> PrimaryCta {
        super::primary(card, board, Workspace::of(card, Some(board)).runtime)
    }

    /// Two boards of the demo's shape, one for each runtime, and a card without an agent.
    fn boards() -> (Board, Board, Card) {
        let demo = demo_engine();
        let view = demo.engine.view();
        let t3 = view.board(demo.board("Trailhead")).unwrap().clone();
        let mut card = view.cards_on(t3.id).next().unwrap().clone();
        (card.agent, card.t3, card.rex) = (None, None, None);
        let rex = serde_json::from_value(serde_json::json!({
            "repoPath": "/nonexistent/repo", "repoTitle": "repo"
        }));
        let rex = Board {
            t3: None,
            rex: Some(rex.unwrap()),
            ..t3.clone()
        };
        (t3, rex, card)
    }

    fn with(card: &Card, change: impl FnOnce(&mut CardAgent)) -> Card {
        let mut agent = CardAgent::new("thread-1", AgentStatus::Running, Timestamp::from_unix(0));
        change(&mut agent);
        Card {
            agent: Some(agent),
            ..card.clone()
        }
    }

    fn waits(agent: &mut CardAgent) {
        agent.status = AgentStatus::Waiting;
        agent.pending_request_count = 1;
        agent.waiting_kind = Some(RequestKind::Approval);
        agent.waiting_request = Some("Run migration".to_owned());
    }

    fn in_rex(agent: &mut CardAgent) {
        agent.runtime = Some(RuntimeKind::Rex);
        agent.rex = Some(RexAgentRef {
            agent_id: "cb_00000000000000000000000000000001".into(),
            session_id: "session:1111".into(),
            window_id: "window:1111".into(),
            block_id: "block:1111".into(),
            cli: RexCli::Claude,
            model: None,
            worktree_kind: WorktreeKind::Clove,
            pane_count: None,
        });
    }

    #[test]
    fn one_button_is_the_main_one() {
        let (board, rex, idle) = boards();
        assert_eq!(primary(&idle, &board), PrimaryCta::Start(RuntimeKind::T3));
        assert_eq!(primary(&idle, &rex), PrimaryCta::Start(RuntimeKind::Rex));

        let running = with(&idle, |_| {});
        assert_eq!(primary(&running, &board), PrimaryCta::OpenChat);

        let waiting = with(&idle, waits);
        let cta = primary(&waiting, &board);
        assert_eq!(cta, PrimaryCta::InlineRequest);
        assert!(shows_request(waiting.agent.as_ref().unwrap(), cta, false));

        // The loop comes first, and the request stays folded until the user wants it.
        let stuck = with(&idle, |agent| {
            waits(agent);
            agent.loop_state = Some(LoopState {
                kind: LoopKind::CiLoop,
                bounce_count: 3,
                seen_attempt_keys: Vec::new(),
                last_failure_signature: None,
                paused_at: Some(Timestamp::from_unix(0)),
                inbox_item_id: None,
                summary: Some("CI failed 3 times".to_owned()),
            });
        });
        let cta = primary(&stuck, &board);
        assert_eq!(cta, PrimaryCta::ResetLoop);
        let agent = stuck.agent.as_ref().unwrap();
        assert!(has_pending_request(agent));
        assert!(!shows_request(agent, cta, false));
        assert!(shows_request(agent, cta, true));

        let asks = with(&idle, |agent| {
            waits(agent);
            in_rex(agent);
        });
        assert_eq!(primary(&asks, &rex), PrimaryCta::AnswerInRex);
        let failed = with(&idle, |agent| {
            in_rex(agent);
            agent.status = AgentStatus::Failed;
        });
        assert_eq!(primary(&failed, &rex), PrimaryCta::RestartInRex);
    }

    #[test]
    fn a_pane_that_is_gone_has_nothing_to_open() {
        let (board, _, idle) = boards();
        let gone = with(&idle, |agent| {
            in_rex(agent);
            agent.status = AgentStatus::Missing;
        });
        assert_eq!(primary(&gone, &board), PrimaryCta::None);
        let missing = with(&idle, |agent| agent.status = AgentStatus::Missing);
        let open = PrimaryCta::OpenExternal(RuntimeKind::T3);
        assert_eq!(primary(&missing, &board), open);
    }

    #[test]
    fn a_refusal_over_forks_is_told_from_others() {
        assert!(is_fork_refusal(
            "clove rm refused: clone has child forks; re-run with --keep-forks"
        ));
        assert!(!is_fork_refusal("permission denied"));
    }
}
