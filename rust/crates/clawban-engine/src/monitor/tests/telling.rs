//! The screens hear of what the monitor knows and the workspace doesn't hold.

use clawban_domain::agent_runtime::RuntimeError;
use clawban_domain::board::column::ColumnRole;
use clawban_domain::card::agent::AgentStatus;
use clawban_domain::pr::PrDetails;
use clawban_integrations::github::GhError;

use super::open_pr;
use crate::events::{Change, Event};
use crate::monitor::Reach;
use crate::monitor::fakes::{Watch, completed, with_pulls};
use crate::monitor::start::StartOptions;

fn times(watch: &Watch, change: Change) -> usize {
    let heard = watch.heard().into_iter();
    heard.filter(|e| *e == Event::Change(change)).count()
}

#[test]
fn new_details_of_a_pull_request_are_told_to_the_boards_that_have_it() {
    let watch = Watch::new();
    let agent = with_pulls("t-1", AgentStatus::Completed, &[open_pr()]);
    let card = watch.with_card(ColumnRole::InProgress, agent);
    let changed = Change::PullsChanged(watch.card(card).board_id);
    let pull = PrDetails::open(7, open_pr().url, "Fix the loop");
    watch.eyes.news(pull);
    watch.heard();
    watch.monitor.poll_pulls();
    assert_eq!(times(&watch, changed), 1);
    watch.monitor.poll_pulls();
    assert_eq!(times(&watch, changed), 0, "nothing is new");
}

#[test]
fn a_missing_and_a_signed_out_gh_are_told_apart_and_each_once() {
    let watch = Watch::new();
    let agent = with_pulls("t-1", AgentStatus::Completed, &[open_pr()]);
    watch.with_card(ColumnRole::InProgress, agent);
    let github = || watch.monitor.health().github;
    assert_eq!(github(), Reach::NotAsked);
    for why in [GhError::NotInstalled, GhError::NotLoggedIn] {
        watch.eyes.github_pauses(Some(why.clone()));
        watch.heard();
        watch.monitor.poll_pulls();
        watch.monitor.poll_pulls();
        assert_eq!(times(&watch, Change::HealthChanged), 1);
        assert_eq!(github(), Reach::Silent(why));
    }
    watch.eyes.github_pauses(None);
    watch.monitor.poll_pulls();
    assert_eq!(times(&watch, Change::HealthChanged), 1);
    assert_eq!(github(), Reach::Answers);
}

#[test]
fn a_runtime_that_stops_answering_is_told_once() {
    let watch = Watch::new();
    watch.with_card(ColumnRole::InProgress, completed("t-1"));
    let down = RuntimeError::Failed("no database".to_owned());
    watch.eyes.break_down(Some(down));
    watch.heard();
    watch.monitor.poll(true);
    assert_eq!(times(&watch, Change::HealthChanged), 1);
    watch.monitor.poll(true);
    assert_eq!(times(&watch, Change::HealthChanged), 0);
}

#[test]
fn a_start_is_told_when_it_begins_and_when_it_ends_however_it_does() {
    let watch = Watch::new();
    let board = watch.t3_board();
    let card = watch.add(board, ColumnRole::Todo, "Cache");
    let changed = Change::StartingChanged(board);
    let no = RuntimeError::Failed("T3 said no".to_owned());
    watch.hands.fail(no);
    watch.eyes.status("new-1", AgentStatus::Running);
    for _ in 0..2 {
        watch.heard();
        let _ = watch.monitor.start_agent(card, &StartOptions::default());
        assert_eq!(times(&watch, changed), 2);
        assert!(watch.monitor.starting().is_empty());
    }
    let refused = watch.monitor.start_agent(card, &StartOptions::default());
    assert!(refused.is_err());
    assert_eq!(times(&watch, changed), 0, "it never began");
}
