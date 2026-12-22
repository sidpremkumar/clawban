//! The eight invariants of an agent's life that were proved for the Swift app with a model checker
//! (`RexLifecycleR3.tla`). The Swift tests name seven of them, which are named here where they're tested. The model isn't in
//! the repository, so the eighth goes by what its test says.

use std::thread;
use std::time::Duration;

use clawban_domain::board::column::ColumnRole;
use clawban_domain::card::agent::AgentStatus;
use clawban_domain::card::refresh;
use clawban_domain::ids::RexBlockId;
use clawban_domain::time::Span;
use clawban_integrations::rex::telemetry::RexEvent;

use super::{open_pr, until};
use crate::command::{By, MoveTo};
use crate::monitor::acts::Worktree;
use crate::monitor::agent::{Event, Step, step};
use crate::monitor::fakes::{PANE, Watch};
use crate::outbound::Asker;
use crate::testing::{T0, agent, pr};
use clawban_domain::pr::PrState;

fn exited(block: &str, code: i32) -> RexEvent {
    RexEvent::ChildExited {
        session: None,
        block: block.to_owned(),
        code,
    }
}

fn closed(block: &str) -> RexEvent {
    RexEvent::BlockClosed {
        session: None,
        block: block.to_owned(),
    }
}

// TLCVerifiedLifecycleTests

/// `NoWipeOnManualClose`.
#[test]
fn closing_a_pane_by_hand_keeps_the_agent_and_a_deleted_thread_takes_it_away() {
    let watch = Watch::new();
    let card = watch.with_pane(|agent| {
        agent.pull_requests = vec![open_pr()];
        agent.worktree_path = Some("/nowhere/repo.clove/rex-card".to_owned());
    });
    watch.eyes.status(PANE, AgentStatus::Missing);
    watch.monitor.refresh(card);
    let left = watch.agent(card);
    assert_eq!(left.status, AgentStatus::Missing);
    assert_eq!(left.branch.as_deref(), Some("clawban/rex-card"));
    assert!(left.worktree_path.is_some() && left.rex.is_some());
    assert_eq!(left.pull_requests, [open_pr()]);
    assert_eq!(left.display_state(false), "PR open");
    let mut without = left;
    without.pull_requests.clear();
    assert_eq!(without.display_state(false), "Pane missing");

    let card = watch.with_card(ColumnRole::InProgress, agent("t-1", AgentStatus::Running));
    watch.eyes.status("t-1", AgentStatus::Missing);
    let progress = watch.monitor.refresh(card);
    assert_eq!(watch.card(card).agent, None);
    assert!(progress[0].new.is_none());
}

/// `NoCleanExitClobberedToMissing` and `NoFailedExitClobberedToMissing`.
#[test]
fn how_a_pane_ended_outlives_its_closing_and_what_an_old_hook_says() {
    let watch = Watch::new();
    let card = watch.with_pane(|agent| agent.pull_requests = vec![open_pr()]);
    let status = || watch.agent(card).status;
    watch.monitor.rex_event(&exited("block:1", 0));
    assert_eq!(status(), AgentStatus::Completed);
    assert_eq!(watch.agent(card).last_finished_at, Some(T0));
    watch.monitor.rex_event(&closed("block:1"));
    assert_eq!(status(), AgentStatus::Completed, "the pane closed after it");
    for old in [AgentStatus::Missing, AgentStatus::Running] {
        watch.eyes.status(PANE, old);
        watch.monitor.refresh(card);
        assert_eq!(status(), AgentStatus::Completed, "{old:?}");
    }
    assert_eq!(watch.agent(card).pull_requests, [open_pr()]);

    let mut again = watch.agent(card);
    again.status = AgentStatus::Running;
    watch.set_agent(card, again);
    watch.monitor.rex_event(&exited("block:1", 137));
    let failure = Some("Rex agent exited with status 137.".to_owned());
    watch.monitor.rex_event(&closed("block:1"));
    for old in [
        AgentStatus::Missing,
        AgentStatus::Running,
        AgentStatus::Completed,
    ] {
        watch.eyes.status(PANE, old);
        watch.monitor.refresh(card);
        assert_eq!(status(), AgentStatus::Failed, "{old:?}");
        assert_eq!(watch.agent(card).failure, failure);
    }
}

/// `NoRegressSettled`.
#[test]
fn a_settled_pane_is_never_looked_at_again() {
    let watch = Watch::new();
    let card = watch.with_pane(|agent| {
        agent.status = AgentStatus::Completed;
        agent.settled = true;
    });
    watch.eyes.status(PANE, AgentStatus::Missing);
    let board = watch.card(card).board_id;
    let view = watch.view();
    assert!(refresh::agent_targets(view.all_cards().on(board)).is_empty());
    watch.monitor.refresh(card);
    watch.monitor.refresh_board(board);
    watch.monitor.poll(true);
    watch.monitor.rex_event(&closed("block:1"));
    assert_eq!(watch.eyes.looks(), 0);
    let agent = watch.agent(card);
    assert_eq!(
        (agent.status, agent.settled),
        (AgentStatus::Completed, true)
    );
}

/// `SingleFlightMutex`, `NoStaleConcurrentRefreshRollback` and `NoStaleWaitingAfterSend`.
#[test]
fn looks_go_one_at_a_time_and_one_from_before_a_message_is_thrown_away() {
    let watch = Watch::new();
    let card = watch.with_pane(|_| {});
    watch.eyes.status(PANE, AgentStatus::Waiting);
    watch.eyes.gate.shut();
    thread::scope(|scope| {
        scope.spawn(|| watch.monitor.refresh(card));
        until("looked", || watch.eyes.looks() == 1);
        scope.spawn(|| watch.monitor.refresh(card));
        thread::sleep(Duration::from_millis(20));
        assert_eq!(watch.eyes.looks(), 1, "the second waits for the first");

        // The first saw it waiting, and hasn't come back when the user answers.
        watch.monitor.send(card, "Proceed").unwrap();
        watch.eyes.status(PANE, AgentStatus::Running);
        watch.eyes.gate.open();
    });
    assert_eq!((watch.eyes.looks(), watch.eyes.most_at_once()), (2, 1));
    let agent = watch.agent(card);
    assert_eq!(agent.status, AgentStatus::Running);
    assert!(!agent.needs_input());
    assert_eq!(watch.hands.take_sent().len(), 1);
}

#[test]
fn a_look_that_comes_home_after_a_message_changes_nothing() {
    let watch = Watch::new();
    let card = watch.with_pane(|_| {});
    watch.eyes.status(PANE, AgentStatus::Waiting);
    watch.eyes.gate.shut();
    thread::scope(|scope| {
        let look = scope.spawn(|| watch.monitor.refresh(card));
        until("looked", || watch.eyes.looks() == 1);
        watch.monitor.send(card, "Proceed").unwrap();
        watch.eyes.gate.open();
        assert_eq!(look.join().unwrap(), []);
    });
    assert_eq!(watch.agent(card).status, AgentStatus::Running);
}

/// The one the Swift tests don't name.
#[test]
fn a_pane_stays_settled_and_one_in_a_shared_window_is_not_settled_by_itself() {
    let watch = Watch::new();
    let card = watch.with_pane(|agent| {
        agent.status = AgentStatus::Completed;
        agent.rex.as_mut().unwrap().pane_count = Some(2);
    });
    let refused = watch
        .monitor
        .set_settled(card, false, Worktree::Keep, Asker::User);
    let refused = refused.unwrap_err().to_string();
    assert!(refused.contains("cannot be unsettled"), "{refused}");

    watch.go(card, MoveTo::Role(ColumnRole::Done), By::Clawban);
    watch.monitor.settle_done();
    assert_eq!(watch.hands.take(), [""; 0]);
}

/// `SingleFlightMutex` again, between a round and a refresh.
#[test]
fn a_round_and_a_refresh_take_turns_and_an_old_panes_event_disturbs_neither() {
    let watch = Watch::new();
    let card = watch.with_pane(|_| {});
    watch.eyes.status(PANE, AgentStatus::Waiting);
    watch.eyes.gate.shut();
    thread::scope(|scope| {
        scope.spawn(|| watch.monitor.poll(true));
        until("looked", || watch.eyes.looks() == 1);
        assert_eq!(watch.monitor.rex_event(&closed("block:0")), []);
        scope.spawn(|| watch.monitor.refresh(card));
        thread::sleep(Duration::from_millis(20));
        assert_eq!(watch.eyes.looks(), 1);
        watch.eyes.gate.open();
    });
    assert_eq!((watch.eyes.looks(), watch.eyes.most_at_once()), (2, 1));
    assert_eq!(watch.agent(card).status, AgentStatus::Waiting);
}

#[test]
fn what_a_round_saw_counts_although_an_old_pane_closed_meanwhile() {
    let watch = Watch::new();
    let card = watch.with_pane(|_| {});
    watch.eyes.status(PANE, AgentStatus::Waiting);
    watch.eyes.gate.shut();
    thread::scope(|scope| {
        scope.spawn(|| watch.monitor.poll(true));
        until("looked", || watch.eyes.looks() == 1);
        watch.monitor.rex_event(&closed("block:0"));
        watch.eyes.gate.open();
    });
    assert_eq!(watch.agent(card).status, AgentStatus::Waiting);
}

#[test]
fn a_new_turn_begins_only_in_a_pane_whose_program_still_runs() {
    let ends = |has_exited: bool| {
        let watch = Watch::new();
        let card = watch.with_pane(|agent| {
            agent.status = AgentStatus::Completed;
            agent.last_finished_at = Some(T0);
        });
        watch.eyes.show(PANE, |seen| {
            seen.status = AgentStatus::Running;
            seen.updated_at = Some(T0 + Span::seconds(5));
        });
        if has_exited {
            watch.eyes.exited(PANE);
        }
        watch.monitor.refresh(card);
        watch.agent(card).status
    };
    assert_eq!(ends(false), AgentStatus::Running);
    assert_eq!(ends(true), AgentStatus::Completed);
}

// What a step leaves behind.

/// Every event on every status: a waiting reason without anything waiting, a failure that isn't one, or a run that is
/// under way and held for background work would contradict each other.
#[test]
fn no_step_leaves_fields_that_contradict_each_other() {
    use crate::monitor::agent::Sighting;
    use clawban_domain::agent_runtime::AgentSnapshot;

    let statuses = [
        AgentStatus::Running,
        AgentStatus::Waiting,
        AgentStatus::Completed,
        AgentStatus::Failed,
        AgentStatus::Missing,
        AgentStatus::Idle,
        AgentStatus::Unknown,
    ];
    let block = || RexBlockId::from("block:1");
    let code = |code| Event::Exited {
        block: block(),
        code,
    };
    let mut steps = 0;
    for pane in [true, false] {
        let watch = Watch::new();
        let mut start = watch.agent(watch.with_pane(|_| {}));
        if !pane {
            start.runtime = None;
            start.rex = None;
        }
        let seen = statuses.map(|status| {
            let thread = start.thread_id.clone();
            let mut snapshot = AgentSnapshot::new(thread, start.effective_runtime(), status);
            snapshot.updated_at = Some(T0 + Span::minutes(5));
            snapshot.background_work = Some("Watching PR #7".to_owned());
            Event::Seen(Box::new(Sighting {
                snapshot,
                failure: None,
                has_exited: false,
            }))
        });
        let others = [
            code(0),
            code(1),
            Event::PaneClosed(block()),
            Event::UserWrote,
            Event::Settled(true),
            Event::Settled(false),
            Event::SettledForDone,
            Event::LeftDone,
            Event::PullsFound(vec![pr(9, PrState::Open)]),
        ];
        let events: Vec<_> = seen.into_iter().chain(others).collect();
        // Everything that can be reached in three steps.
        let mut agents = vec![start];
        for _ in 0..3 {
            let mut next = Vec::new();
            for agent in &agents {
                for event in &events {
                    let Step::Changed(new) = step(agent, event, T0 + Span::minutes(6)) else {
                        continue;
                    };
                    steps += 1;
                    let has_failed = new.status == AgentStatus::Failed;
                    assert_eq!(new.failure.is_some(), has_failed, "{agent:?} {event:?}");
                    assert_eq!(new.failed_at.is_some(), has_failed, "{agent:?} {event:?}");
                    assert!(
                        new.waiting_kind.is_none() || new.waiting_request.is_some(),
                        "{agent:?} {event:?}"
                    );
                    let is_held = new.background_work.is_some();
                    assert!(!(is_held && new.status.is_active()), "{agent:?} {event:?}");
                    if !next.contains(&*new) {
                        next.push(*new);
                    }
                }
            }
            agents = next;
        }
    }
    assert!(steps > 500, "{steps}");
}
