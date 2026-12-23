//! What a round looks at, and what is known about the runtimes.

use clawban_domain::agent_runtime::RuntimeError;
use clawban_domain::board::column::ColumnRole;
use clawban_domain::card::agent::AgentStatus;
use clawban_domain::card::refresh;
use clawban_domain::time::Span;

use super::{merged_pr, open_pr};
use crate::monitor::Reach;
use crate::monitor::agent::{AgentState, Event, Sighting, Step, step};
use crate::monitor::fakes::{PANE, Watch, completed, with_pulls};
use crate::testing::{T0, agent, on_a_pool};
use clawban_domain::agent_runtime::{AgentSnapshot, RuntimeKind};

// RexBugSweepRegressionTests

#[test]
fn an_error_goes_away_once_the_runtime_answers_again() {
    let watch = Watch::new();
    watch.with_pane(|_| {});
    watch.eyes.status(PANE, AgentStatus::Running);
    assert_eq!(watch.monitor.health().rex, Reach::NotAsked);
    let down = "connection refused: rex daemon not running";
    let down = RuntimeError::Failed(down.to_owned());
    watch.eyes.break_down(Some(down.clone()));
    watch.monitor.poll(true);
    let health = watch.monitor.health();
    assert_eq!(health.rex, Reach::Silent(down.to_string()));
    assert_eq!(health.t3, Reach::NotAsked);
    watch.eyes.break_down(None);
    watch.wait(Span::seconds(10));
    watch.monitor.poll(true);
    assert_eq!(watch.monitor.health().rex, Reach::Answers);
}

// AgentDriftTests

fn seen_again(moved: Span, status: AgentStatus) -> Step {
    let mut old = agent("t", AgentStatus::Running);
    old.updated_at = Some(T0);
    let mut snapshot = AgentSnapshot::new("t".into(), RuntimeKind::T3, status);
    snapshot.updated_at = Some(T0 + moved);
    let sighting = Sighting {
        snapshot,
        failure: None,
        has_exited: false,
    };
    step(&old, &Event::Seen(Box::new(sighting)), T0 + moved)
}

#[test]
fn an_update_time_that_moved_a_little_is_not_stored() {
    let same = seen_again(Span::seconds(5), AgentStatus::Running);
    assert_eq!(same, Step::Same);
}

#[test]
fn anything_else_and_a_large_move_are_stored() {
    let changed = seen_again(Span::seconds(5), AgentStatus::Completed);
    assert!(matches!(changed, Step::Changed(_)));
    let late = seen_again(Span::seconds(120), AgentStatus::Running);
    assert!(matches!(late, Step::Changed(_)));
    let mut old = agent("t", AgentStatus::Running);
    old.updated_at = None;
    let mut snapshot = AgentSnapshot::new("t".into(), RuntimeKind::T3, AgentStatus::Running);
    snapshot.updated_at = Some(T0);
    let sighting = Box::new(Sighting {
        snapshot,
        failure: None,
        has_exited: false,
    });
    let first = step(&old, &Event::Seen(sighting), T0);
    assert!(matches!(first, Step::Changed(_)));
}

// Rounds.

#[test]
fn a_running_agent_is_looked_at_every_five_seconds_and_less_often_in_the_background() {
    let watch = Watch::new();
    watch.with_card(ColumnRole::InProgress, agent("t-1", AgentStatus::Running));
    watch.eyes.status("t-1", AgentStatus::Running);
    let looks = |is_in_front, after| {
        watch.wait(after);
        let before = watch.eyes.looks();
        watch.monitor.poll(is_in_front);
        watch.eyes.looks() - before
    };
    let second = Span::seconds(1);
    assert_eq!(looks(true, second), 1);
    assert_eq!(looks(true, Span::seconds(4)), 0);
    assert_eq!(looks(true, second), 1);
    assert_eq!(looks(false, Span::seconds(19)), 0);
    assert_eq!(looks(false, second), 1);
}

#[test]
fn a_new_run_is_looked_at_at_once() {
    let watch = Watch::new();
    watch.with_card(ColumnRole::InProgress, agent("t-1", AgentStatus::Running));
    watch.eyes.status("t-1", AgentStatus::Running);
    watch.eyes.run("t-1", 1);
    watch.monitor.poll(false);
    watch.wait(Span::seconds(6));
    watch.monitor.poll(false);
    assert_eq!(watch.eyes.looks(), 1);
    watch.eyes.run("t-1", 2);
    watch.monitor.poll(false);
    assert_eq!(watch.eyes.looks(), 2);
}

#[test]
fn a_board_that_comes_to_the_front_is_read_again_but_not_twice_in_a_row() {
    let watch = Watch::new();
    let done = with_pulls("t-1", AgentStatus::Completed, &[open_pr()]);
    let card = watch.with_card(ColumnRole::Review, done);
    let board = watch.card(card).board_id;
    watch.eyes.pulls("t-1", &[open_pr()]);
    watch.monitor.refresh_board(board);
    watch.monitor.refresh_board(board);
    assert_eq!(watch.eyes.looks(), 1);
    assert_eq!(watch.eyes.asked_pulls(), [open_pr().url]);
    watch.wait(refresh::MIN_INTERVAL);
    watch.monitor.refresh_board(board);
    assert_eq!(watch.eyes.looks(), 2);
}

#[test]
fn a_board_whose_reading_panics_is_read_again_later() {
    let watch = Watch::new();
    let done = with_pulls("t-1", AgentStatus::Completed, &[open_pr()]);
    let card = watch.with_card(ColumnRole::Review, done);
    let board = watch.card(card).board_id;
    watch.eyes.pulls("t-1", &[open_pr()]);
    watch.eyes.bug.plant("pulls");
    let refresh = || on_a_pool(|| drop(watch.monitor.refresh_board(board)));
    refresh();
    refresh();
    assert_eq!(watch.eyes.looks(), 1, "not at once");
    watch.wait(refresh::MIN_INTERVAL);
    refresh();
    assert_eq!(watch.eyes.looks(), 2);
    assert_eq!(watch.eyes.asked_pulls(), [open_pr().url]);
}

#[test]
fn a_round_with_nothing_new_changes_nothing() {
    let watch = Watch::new();
    let done = with_pulls("t-1", AgentStatus::Completed, &[merged_pr()]);
    watch.with_card(ColumnRole::Review, done);
    watch.eyes.pulls("t-1", &[merged_pr()]);
    watch.monitor.poll(true);
    watch.heard();
    for _ in 0..5 {
        watch.wait(Span::minutes(15));
        assert_eq!(watch.monitor.poll(true), []);
    }
    assert!(watch.eyes.looks() > 1);
    assert_eq!(watch.heard(), []);
}

// The state its fields stand for.

#[test]
fn an_agents_fields_stand_for_one_state() {
    let of = |status, change: fn(&mut clawban_domain::card::agent::CardAgent)| {
        let mut agent = agent("t", status);
        change(&mut agent);
        AgentState::of(&agent)
    };
    let done = AgentStatus::Completed;
    assert_eq!(of(AgentStatus::Running, |_| {}), AgentState::Running);
    let asked = of(done, |a| a.pending_request_count = 1);
    assert_eq!(asked, AgentState::WaitingOnUser);
    let held = of(done, |a| a.background_work = Some("CI".to_owned()));
    assert_eq!(held, AgentState::Background);
    let failed = of(AgentStatus::Failed, |a| a.failure = Some("x".to_owned()));
    assert_eq!(failed, AgentState::Failed);
    assert_eq!(of(AgentStatus::Missing, |_| {}), AgentState::Missing);
    assert_eq!(of(done, |a| a.settled = true), AgentState::Settled);
    assert_eq!(AgentState::of(&completed("t")), AgentState::YourTurn);
    let dismissed = of(done, |a| a.turn_dismissed = true);
    assert_eq!(dismissed, AgentState::Idle);
    let opened = of(done, |a| a.pull_requests = vec![open_pr()]);
    assert_eq!(opened, AgentState::Idle);
}

// Rounds while T3 writes nothing.

/// A board with this many finished agents, all looked at.
fn quiet_board(count: usize) -> Watch {
    let watch = Watch::new();
    let board = watch.t3_board();
    for n in 0..count {
        watch.add_agent(board, ColumnRole::Review, completed(&format!("t-{n}")));
    }
    watch.monitor.poll(true);
    watch.eyes.t3_is_quiet(true);
    watch.eyes.queries();
    watch
}

#[test]
fn two_hundred_unchanged_threads_cost_one_question_a_round() {
    let watch = quiet_board(200);
    assert_eq!(watch.eyes.looks(), 200);
    for _ in 0..24 {
        watch.wait(Span::seconds(5));
        watch.monitor.poll(true);
        assert_eq!(watch.eyes.queries(), ["news"]);
    }
    assert_eq!(watch.eyes.looks(), 200);
}

#[test]
fn news_from_t3_a_new_card_and_a_long_time_are_each_a_reason_to_look() {
    let watch = quiet_board(3);
    let looks = |after| {
        let before = watch.eyes.looks();
        watch.wait(after);
        watch.monitor.poll(true);
        watch.eyes.looks() - before
    };
    assert_eq!(looks(Span::seconds(61)), 0);
    watch.eyes.t3_is_quiet(false);
    assert_eq!(looks(Span::seconds(1)), 3);
    watch.eyes.t3_is_quiet(true);
    let board = watch.view().workspace().boards.iter().next().unwrap().id;
    watch.add_agent(board, ColumnRole::Review, completed("t-new"));
    assert_eq!(looks(Span::seconds(5)), 1);
    assert_eq!(looks(Span::minutes(10)), 4);
}

#[test]
fn an_agent_at_work_is_looked_at_once_a_minute_while_t3_is_quiet() {
    let watch = Watch::new();
    watch.with_card(ColumnRole::InProgress, agent("t-1", AgentStatus::Running));
    watch.eyes.status("t-1", AgentStatus::Running);
    watch.monitor.poll(true);
    watch.eyes.t3_is_quiet(true);
    let before = watch.eyes.looks();
    for _ in 0..24 {
        watch.wait(Span::seconds(5));
        watch.monitor.poll(true);
    }
    assert_eq!(watch.eyes.looks() - before, 2);
}

#[test]
fn a_look_that_failed_is_made_again_although_t3_is_quiet() {
    let watch = Watch::new();
    let card = watch.with_card(ColumnRole::InProgress, agent("t-1", AgentStatus::Running));
    let locked = RuntimeError::Failed("database is locked".to_owned());
    watch.eyes.break_down(Some(locked));
    watch.monitor.poll(true);
    watch.eyes.t3_is_quiet(true);
    watch.eyes.break_down(None);
    watch.wait(Span::seconds(5));
    watch.monitor.poll(true);
    assert_eq!(watch.agent(card).status, AgentStatus::Completed);
}
