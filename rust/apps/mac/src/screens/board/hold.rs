//! Why a card stays where it is although its agent may have opened a pull request: the run is still going, or T3 still
//! holds the thread for background work, which T3 shows as "Waiting · …".

use clawban_domain::agent_runtime::RuntimeKind;
use clawban_domain::board::Board;
use clawban_domain::board::column::ColumnRole;
use clawban_domain::card::agent::{CardAgent, UNNAMED_WORK};
use clawban_domain::pr::PrState;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hold {
    /// "Watching PR #12", "Agent working".
    pub text: String,
    /// What it waits on and where the card goes next.
    pub help: String,
    /// A run is going, rather than background work after it.
    pub running: bool,
}

/// `None` when the agent isn't working, or wants the user first. `next` is where the card goes once the agent is done.
pub fn reason(agent: &CardAgent, column: Option<&str>, next: Option<&str>) -> Option<Hold> {
    if agent.awaits_user() || !agent.is_working() {
        return None;
    }
    let column = column.unwrap_or("this column");
    let stays = format!("Stays in {column} until the agent is done");
    let next = next.map_or_else(
        || "Ready for you when it finishes.".to_owned(),
        |next| format!("Moves to {next} when it finishes."),
    );
    if !agent.status.is_active() {
        let work = agent.background_work.as_deref();
        let text = work.unwrap_or(UNNAMED_WORK).to_owned();
        let shown = t3_wording(&text);
        return Some(Hold {
            help: format!("{stays}: T3 shows the thread as Waiting · {shown}. {next}"),
            text,
            running: false,
        });
    }
    let app = match agent.effective_runtime() {
        RuntimeKind::Rex => "Rex",
        RuntimeKind::T3 => "T3",
    };
    let open = agent.pull_requests.iter();
    let open: Vec<_> = open
        .filter(|pr| pr.state == Some(PrState::Open))
        .map(|pr| format!("#{}", pr.number))
        .collect();
    let because = match &open[..] {
        [] => format!("the agent is running in {app}."),
        [one] => format!("the agent is still running in {app}, though PR {one} is open."),
        more => format!(
            "the agent is still running in {app}, though PRs {} are open.",
            more.join(", ")
        ),
    };
    Some(Hold {
        text: "Agent working".to_owned(),
        help: format!("{stays}: {because} {next}"),
        running: true,
    })
}

/// "Watching PR #1" as T3's own sidebar words it.
pub fn t3_wording(label: &str) -> String {
    label
        .replace("Watching PRs ", "Watching pull requests ")
        .replace("Watching PR ", "Watching pull request ")
}

/// The column the card goes to once the agent is done; `None` when it doesn't move on its own.
pub fn next_column<'b>(agent: &CardAgent, board: &'b Board, auto_move: bool) -> Option<&'b str> {
    let role = match agent {
        _ if !auto_move => return None,
        agent if agent.all_prs_done() => ColumnRole::Done,
        agent if agent.open_pr_count() > 0 => ColumnRole::Review,
        _ => return None,
    };
    Some(&board.column_for(role)?.name)
}

#[cfg(test)]
mod tests {
    use clawban_domain::board::PROJECT_COLUMNS;
    use clawban_domain::board::column::Column;
    use clawban_domain::card::agent::AgentStatus;
    use clawban_domain::ids::{BoardId, ColumnId};
    use clawban_domain::pr::PullRequestRef;
    use clawban_domain::time::Timestamp;

    use super::*;

    fn board() -> Board {
        let columns = (1..).zip(PROJECT_COLUMNS);
        let columns = columns
            .map(|(n, (name, role))| Column::new(ColumnId::from_bytes([n; 16]), name, role))
            .collect();
        let at = Timestamp::from_unix(0);
        Board::new(BoardId::from_bytes([1; 16]), "Work", columns, at)
    }

    fn agent(status: AgentStatus, background: Option<&str>, prs: &[(u64, PrState)]) -> CardAgent {
        let mut agent = CardAgent::new("t-1", status, Timestamp::from_unix(0));
        agent.background_work = background.map(str::to_owned);
        let prs = prs.iter().map(|(number, state)| PullRequestRef {
            number: *number,
            url: format!("https://github.com/o/r/pull/{number}"),
            state: Some(*state),
            repository: None,
        });
        agent.pull_requests = prs.collect();
        agent
    }

    #[test]
    fn watching_a_pull_request_explains_the_hold() {
        let prs = [(25296, PrState::Open)];
        let agent = agent(AgentStatus::Completed, Some("Watching PR #25296"), &prs);
        let board = board();
        let next = next_column(&agent, &board, true);
        assert_eq!(next, Some("In Review"));
        let hold = reason(&agent, Some("Doing"), next).unwrap();
        assert_eq!(hold.text, "Watching PR #25296");
        assert!(!hold.running);
        assert_eq!(
            hold.help,
            "Stays in Doing until the agent is done: T3 shows the thread as Waiting · Watching pull request #25296. \
             Moves to In Review when it finishes."
        );
    }

    #[test]
    fn a_running_agent_with_an_open_pull_request_is_held_too() {
        let open = agent(AgentStatus::Running, None, &[(7, PrState::Open)]);
        let hold = reason(&open, Some("Doing"), Some("In Review")).unwrap();
        assert_eq!(hold.text, "Agent working");
        assert!(hold.running);
        assert_eq!(
            hold.help,
            "Stays in Doing until the agent is done: the agent is still running in T3, though PR #7 is open. Moves to \
             In Review when it finishes."
        );
        let stale = agent(AgentStatus::Running, Some("Watching PR #7"), &[]);
        let hold = reason(&stale, None, None).unwrap();
        assert_eq!(hold.text, "Agent working");
        assert_eq!(
            hold.help,
            "Stays in this column until the agent is done: the agent is running in T3. Ready for you when it finishes."
        );
    }

    #[test]
    fn a_waiting_run_without_a_question_is_held() {
        let agent = agent(AgentStatus::Waiting, None, &[(1, PrState::Open)]);
        assert!(!agent.awaits_user());
        let hold = reason(&agent, Some("Doing"), None).unwrap();
        assert_eq!(hold.text, "Background task running");
        assert!(!hold.running, "its turn ended");
    }

    #[test]
    fn nothing_holds_a_card_that_is_done_or_wants_the_user() {
        let open = [(1, PrState::Open)];
        let done = agent(AgentStatus::Completed, None, &open);
        assert_eq!(reason(&done, Some("Doing"), None), None);
        let mut asks = agent(AgentStatus::Waiting, None, &open);
        asks.pending_request_count = 1;
        assert_eq!(reason(&asks, Some("Doing"), None), None);
        let mut asks = agent(AgentStatus::Completed, Some("Watching PR #1"), &[]);
        asks.pending_request_count = 1;
        assert_eq!(reason(&asks, Some("Doing"), None), None);
    }

    #[test]
    fn the_next_column_follows_the_pull_requests_and_auto_move() {
        let board = board();
        let done = AgentStatus::Completed;
        let open = agent(done, Some("Watching PR #1"), &[(1, PrState::Open)]);
        assert_eq!(next_column(&open, &board, false), None);
        let merged = agent(done, Some("Subagent running"), &[(1, PrState::Merged)]);
        assert_eq!(next_column(&merged, &board, true), Some("Done"));
        let none = agent(done, Some("Subagent running"), &[]);
        assert_eq!(next_column(&none, &board, true), None);
    }

    #[test]
    fn t3s_own_wording() {
        assert_eq!(
            t3_wording("Watching PRs #1, #2"),
            "Watching pull requests #1, #2"
        );
        assert_eq!(t3_wording("Subagent running"), "Subagent running");
    }
}
