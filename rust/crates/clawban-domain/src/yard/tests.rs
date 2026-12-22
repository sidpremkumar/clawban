use std::slice::from_ref;

use super::*;
use crate::agent_runtime::RuntimeKind;
use crate::board::Board;
use crate::board::column::ColumnRole;
use crate::board::fixtures::*;
use crate::board::mission_facts::MissionAsk;
use crate::card::agent::AgentStatus;
use crate::inbox::InboxKind;
use crate::pr::PrState;
use crate::time::Span;

fn mission(title: &str, standing: MissionStanding, questions: usize) -> MissionFacts {
    let mut mission = MissionFacts::new(mission_id(), title, title, standing);
    let ask = |i| MissionAsk {
        id: question_id(),
        question: format!("Q{i}"),
        asked_at: T0,
    };
    mission.questions = (0..questions).map(ask).collect();
    mission
}

// ShippingYardTests

#[test]
fn questions_then_approvals_then_cards() {
    use MissionStanding::{AwaitingApproval, Closed, Planning, Proposed, Underway};
    let board = project_board("Work");
    let missions = [
        mission("Search", Underway, 0),
        mission("Sharing", AwaitingApproval, 0),
        mission("Offline", Planning, 2),
        mission("Idea", Proposed, 1),
        mission("Shipped", Closed, 0),
    ];
    let card = finished(&board, "Fix the mini", -60);
    let steps = next_steps(board.with(&missions), &[card], T0);
    let actions: Vec<_> = steps.iter().map(Step::action).collect();
    assert_eq!(
        actions,
        [
            "Answer 2 questions",
            "Approve the plan",
            "Agent finished, your turn"
        ]
    );
    let subjects: Vec<_> = steps.iter().map(Step::subject).collect();
    assert_eq!(
        subjects,
        ["Offline", "Sharing", "Fix the mini"],
        "proposed and done missions aren't in the yard"
    );
}

#[test]
fn nothing_waiting_is_empty() {
    let underway = MissionStanding::Underway;
    let missions = [
        mission("Search", underway, 0),
        mission("Checks", underway, 0),
    ];
    assert!(next_steps(project_board("Work").with(&missions), &[], T0).is_empty());
}

#[test]
fn inbox_decisions_wait_on_you_but_fyis_do_not() {
    let mut board = project_board("Work");
    board.inbox = vec![
        item(InboxKind::Decision, "Which table?", T0),
        item(InboxKind::Action, "Rotate keys", T0),
        item(InboxKind::Fyi, "Merged", T0),
    ];
    let steps = next_steps(board.with(&[]), &[], T0);
    assert_eq!(steps[0].action(), "Decide 2 inbox items");
    let count = board.with(&[]).inbox_needs_user_count();
    assert_eq!(
        steps,
        [Step::Inbox { count }],
        "the yard and the inbox badge agree"
    );
}

#[test]
fn missions_waiting_on_you_come_first_in_board_order() {
    use MissionStanding::{AwaitingApproval, Proposed, Underway};
    let missions = [
        mission("A build", Underway, 0),
        mission("B approve", AwaitingApproval, 0),
        mission("C checks", Underway, 0),
        mission("D replan", Underway, 1),
        mission("E proposed", Proposed, 0),
    ];
    let board = project_board("Work");
    let titles: Vec<_> = ordered_missions(board.with(&missions), &[], T0)
        .iter()
        .map(|m| m.title.as_str())
        .collect();
    assert_eq!(titles, ["B approve", "D replan", "A build", "C checks"]);
}

#[test]
fn one_question_reads_singular() {
    let step = Step::Answer {
        mission_id: mission_id(),
        title: "X".into(),
        count: 1,
    };
    assert_eq!(step.action(), "Answer 1 question");
}

#[test]
fn only_in_motion_and_finished_sections_start_folded() {
    use AgentGroup::{Background, RecentlyFinished, Running, WithCaptain};
    for group in AgentGroup::ALL {
        let folded = [WithCaptain, Running, Background, RecentlyFinished].contains(&group);
        assert_eq!(Section::Agents(group).starts_folded(), folded, "{group:?}");
    }
    assert!(Section::RecentlyDone.starts_folded());
}

#[test]
fn section_openness() {
    let (running, your_turn) = (
        Section::Agents(AgentGroup::Running),
        Section::Agents(AgentGroup::YourTurn),
    );
    assert!(!running.is_open(false, false));
    assert!(running.is_open(true, false));
    assert!(your_turn.is_open(false, false));
    assert!(!your_turn.is_open(true, false));
    assert!(
        running.is_open(false, true),
        "the chat on show is never hidden"
    );
    assert!(your_turn.is_open(true, true));
}

// RecentlyFinishedTests

fn settled(board: &Board, finished_at: Option<Timestamp>) -> Card {
    let mut card = card_in(board, ColumnRole::Done, "Done thing");
    let mut agent = agent("t-9", AgentStatus::Completed);
    agent.settled = true;
    agent.turn_dismissed = true;
    agent.last_finished_at = finished_at;
    card.agent = Some(agent);
    card
}

fn group(board: &Board, card: &Card) -> Option<AgentGroup> {
    AgentGroup::of(card, board.with(&[]), T0)
}

#[test]
fn unread_finished_card_is_grouped_until_read() {
    let board = project_board("Work");
    assert_eq!(group(&board, &settled(&board, None)), None);
    let mut card = settled(&board, Some(after(-300)));
    assert_eq!(group(&board, &card), Some(AgentGroup::RecentlyFinished));
    edit(&mut card, |a| a.finish_acked_at = Some(T0));
    assert_eq!(group(&board, &card), None);
}

#[test]
fn a_visit_in_the_runtime_clears_it() {
    let board = project_board("Work");
    let mut card = settled(&board, Some(after(-300)));
    edit(&mut card, |a| a.last_visited_at = Some(T0));
    assert_eq!(group(&board, &card), None);
}

#[test]
fn other_groups_win() {
    let board = project_board("Work");
    let mut card = card_with(&board, "Asking", AgentStatus::Waiting);
    edit(&mut card, |a| {
        a.pending_request_count = 1;
        a.last_finished_at = Some(after(-60));
    });
    assert_eq!(group(&board, &card), Some(AgentGroup::NeedsInput));
}

#[test]
fn an_agent_watching_its_pr_works_in_the_background() {
    let board = project_board("Work");
    let mut card = card_with(&board, "Watching", AgentStatus::Waiting);
    edit(&mut card, |a| {
        a.pull_requests = vec![pr(1, Some(PrState::Open))]
    });
    assert_eq!(group(&board, &card), Some(AgentGroup::Background));
    assert!(next_steps(board.with(&[]), from_ref(&card), T0).is_empty());
    edit(&mut card, |a| a.waiting_request = Some("Which?".into()));
    assert_eq!(group(&board, &card), Some(AgentGroup::NeedsInput));
    edit(&mut card, |a| {
        a.waiting_request = None;
        a.runtime = Some(RuntimeKind::Rex);
    });
    assert_eq!(group(&board, &card), Some(AgentGroup::NeedsInput));
}

#[test]
fn every_group_has_its_cards() {
    let mut board = project_board("Work");
    let of = |board: &Board, change: fn(&mut CardAgent)| {
        let mut card = finished(board, "t", -60);
        edit(&mut card, change);
        group(board, &card)
    };
    assert_eq!(
        of(&board, |a| a.status = AgentStatus::Failed),
        Some(AgentGroup::Failed)
    );
    assert_eq!(of(&board, |_| {}), Some(AgentGroup::YourTurn));
    assert_eq!(
        of(&board, |a| a.pull_requests =
            vec![pr(1, Some(PrState::Open))]),
        Some(AgentGroup::ToReview)
    );
    assert_eq!(
        of(&board, |a| a.status = AgentStatus::Running),
        Some(AgentGroup::Running)
    );
    assert_eq!(
        of(&board, |a| a.background_work = Some("CI".into())),
        Some(AgentGroup::Background)
    );
    board.captain = captain("m");
    assert_eq!(of(&board, |_| {}), Some(AgentGroup::WithCaptain));
    let late = T0 + Span::days(4);
    assert_eq!(
        AgentGroup::of(&finished(&board, "t", 0), board.with(&[]), late),
        Some(AgentGroup::YourTurn)
    );
}
