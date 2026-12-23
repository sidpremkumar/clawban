use std::slice::from_ref;

use clawban_domain::board::Board;
use clawban_domain::board::column::ColumnRole;
use clawban_domain::card::agent::{AgentStatus, CardAgent};
use clawban_domain::ids::CardId;
use clawban_domain::pr::PrState;
use clawban_domain::time::Span;

use super::labels::{End, Job, Labelling, RETRY as LABEL_RETRY};
use super::moves::{after, reopened};
use super::settle::{Attempts, RETRY, Verdict, verdict};
use crate::testing::{Rig, T0, agent, pr};

/// The columns a card in `at` goes through when its agent goes from `old` to `new`.
fn way(at: ColumnRole, old: &CardAgent, new: &CardAgent) -> Vec<ColumnRole> {
    let rig = Rig::new();
    let board = rig.project("Work");
    rig.use_t3(board);
    let card = rig.card(rig.add_agent(board, at, old.clone()));
    after(&card, &rig.board(board), old, new, false).roles()
}

fn with(status: AgentStatus, states: &[PrState]) -> CardAgent {
    let pulls = (1..).zip(states).map(|(number, state)| pr(number, *state));
    CardAgent {
        pull_requests: pulls.collect(),
        ..agent("t", status)
    }
}

#[test]
fn cards_only_go_forward() {
    use AgentStatus::{Completed, Running};
    use ColumnRole::{Done, InProgress, Review, Todo};
    let idle = with(Completed, &[]);
    let runs = with(Running, &[]);
    assert_eq!(way(Todo, &idle, &runs), [InProgress]);
    assert_eq!(way(Review, &idle, &runs), []);
    assert_eq!(
        way(Todo, &runs, &with(Completed, &[PrState::Open])),
        [Review]
    );
    assert_eq!(way(Done, &runs, &with(Completed, &[PrState::Open])), []);
    let merged = with(Completed, &[PrState::Merged, PrState::Closed]);
    assert_eq!(way(Todo, &runs, &merged), [Done]);
    let half = with(Completed, &[PrState::Merged, PrState::Open]);
    assert_eq!(way(Todo, &runs, &half), [Review]);
    assert_eq!(way(Review, &half, &merged), [Done]);
    assert_eq!(way(Done, &merged, &half), [Review], "more work");
}

#[test]
fn a_board_without_a_column_for_it_leaves_the_card_where_it_is() {
    let rig = Rig::new();
    let board = rig.personal("Mine");
    rig.use_t3(board);
    let runs = with(AgentStatus::Running, &[]);
    let card = rig.card(rig.add_agent(board, ColumnRole::InProgress, runs.clone()));
    let on = rig.board(board);
    let opened = with(AgentStatus::Completed, &[PrState::Open]);
    let roles = after(&card, &on, &runs, &opened, false).roles();
    let has_review = on.column_for(ColumnRole::Review).is_some();
    assert_eq!(roles.is_empty(), !has_review);
    assert_eq!(reopened(&card, &on, "why").roles(), [], "it is at work");
}

// AutoSettleTests

#[test]
fn a_board_saved_before_the_setting_settles_threads() {
    let old = r#"{"id":"6F9619FF-8B86-D011-B42D-00C04FC964FF","name":"B","symbol":"x","columns":[],
        "createdAt":"2026-12-07T10:00:00Z","sortOrder":0}"#;
    let board: Board = serde_json::from_str(old).unwrap();
    assert!(board.auto_settle_on_done);
}

#[test]
fn three_failed_tries_are_enough() {
    let once = Attempts::None.failed(T0);
    assert!(Attempts::None.may_try(T0));
    assert!(!once.may_try(T0 + RETRY - Span::seconds(1)));
    assert!(once.may_try(T0 + RETRY));
    let thrice = once.failed(T0).failed(T0);
    assert_eq!(thrice, Attempts::GaveUp);
    assert!(!thrice.may_try(T0 + Span::minutes(600)));
    assert_eq!(thrice.failed(T0), Attempts::GaveUp);
}

#[test]
fn a_missing_pane_is_not_settled() {
    let rig = Rig::new();
    let board = rig.project("Work");
    let card = rig.add_agent(board, ColumnRole::Done, agent("t", AgentStatus::Missing));
    let found = verdict(&rig.card(card), &rig.board(board), false);
    assert_eq!(found, Verdict::Leave);
    let card = rig.add_agent(board, ColumnRole::Done, agent("u", AgentStatus::Completed));
    let found = verdict(&rig.card(card), &rig.board(board), false);
    assert_eq!(found, Verdict::Settle);
}

#[test]
fn a_waiting_thread_is_not_settled_until_it_ends() {
    let rig = Rig::new();
    let board = rig.project("Work");
    let is_left = |status, asks| {
        let mut agent = agent("t", status);
        agent.pending_request_count = asks;
        let card = rig.add_agent(board, ColumnRole::Done, agent);
        verdict(&rig.card(card), &rig.board(board), false) == Verdict::Leave
    };
    assert!(is_left(AgentStatus::Waiting, 0), "it still works");
    assert!(is_left(AgentStatus::Waiting, 1));
    assert!(!is_left(AgentStatus::Completed, 0));
}

#[test]
fn a_label_is_worked_on_once_at_a_time_and_goes_again_after_a_failure() {
    let mut labelling = Labelling::default();
    let job = Job {
        card: CardId::from_bytes([1; 16]),
        pull: "p".to_owned(),
    };
    assert_eq!(labelling.begin(vec![job.clone()]), from_ref(&job));
    assert_eq!(labelling.begin(vec![job.clone()]), []);
    labelling.end(&job, End::Failed(T0));
    assert_eq!(labelling.due(T0 + LABEL_RETRY - Span::seconds(1)), []);
    assert_eq!(labelling.due(T0 + LABEL_RETRY), from_ref(&job));
    assert_eq!(labelling.begin(vec![job.clone()]), from_ref(&job));
    assert_eq!(labelling.due(T0 + LABEL_RETRY), [], "somebody is at it");
    labelling.end(&job, End::Settled);
    assert_eq!(labelling.due(T0 + LABEL_RETRY), []);
}
