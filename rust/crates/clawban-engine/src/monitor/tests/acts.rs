//! Settling, unsettling and writing to threads.

use clawban_domain::agent_runtime::{RuntimeError, RuntimeKind};
use clawban_domain::board::BoardContext;
use clawban_domain::board::column::ColumnRole;
use clawban_domain::board::completion::CompletionPlan;
use clawban_domain::card::agent::{AgentStatus, CardAgent};
use clawban_domain::ids::{BoardId, CardId};
use clawban_domain::pr::PrState;
use std::collections::HashMap;
use std::sync::Arc;

use super::{merged_pr, open_pr};
use crate::automation::settle::{MAX_ATTEMPTS, RETRY};
use crate::command::{BoardCommand, BoardField, By, CardCommand, MoveTo};
use crate::events::Errand;
use crate::monitor::Monitor;
use crate::monitor::acts::{Asker, Worktree};
use crate::monitor::fakes::{PANE, Watch, completed, with_pulls};
use crate::monitor::start::StartOptions;
use crate::notify::Tools;
use crate::outbound::{Answer, Outbound};
use crate::outbox::Mail;
use crate::testing::{T0, agent, errands, pane, pr};
use clawban_domain::time::Span;

const NOTHING: [&str; 0] = [];

fn refused() -> RuntimeError {
    RuntimeError::Failed("T3 refused".to_owned())
}

// AutoSettleTests

#[test]
fn a_thread_is_settled_once_for_each_stay_in_done() {
    let watch = Watch::new();
    let card = watch.with_card(ColumnRole::Review, completed("t-1"));
    let settle = || {
        watch.monitor.settle_done();
        watch.hands.take()
    };
    assert_eq!(settle(), NOTHING, "not in Done yet");
    watch.go(card, MoveTo::Role(ColumnRole::Done), By::Clawban);
    assert_eq!(settle(), ["settle t-1"]);
    assert_eq!(settle(), NOTHING);
    assert!(watch.agent(card).settled);

    // The user takes it back out of settled while the card stays in Done.
    let mut unsettled = watch.agent(card);
    unsettled.settled = false;
    watch.set_agent(card, unsettled);
    assert_eq!(settle(), NOTHING);

    watch.go(card, MoveTo::Role(ColumnRole::Review), By::Clawban);
    assert_eq!(settle(), NOTHING, "leaving Done unsettles nothing");
    assert!(!watch.agent(card).done_settle_handled);
    watch.go(card, MoveTo::Role(ColumnRole::Done), By::Clawban);
    assert_eq!(settle(), ["settle t-1"]);
}

#[test]
fn a_card_that_moved_to_done_by_itself_is_settled() {
    let watch = Watch::new();
    let open = with_pulls("t-1", AgentStatus::Completed, &[open_pr()]);
    let card = watch.with_card(ColumnRole::Review, open);
    watch.eyes.pulls("t-1", &[merged_pr()]);
    watch.monitor.refresh(card);
    assert_eq!(watch.role(card), ColumnRole::Done);
    watch.monitor.settle_done();
    assert_eq!(watch.hands.take(), ["settle t-1"]);
    assert!(watch.agent(card).settled);
}

#[test]
fn cards_that_were_in_done_all_along_are_settled_once_even_after_a_launch() {
    let watch = Watch::new();
    let board = watch.t3_board();
    let done = |thread| with_pulls(thread, AgentStatus::Completed, &[merged_pr()]);
    watch.add_agent(board, ColumnRole::Done, done("t-1"));
    let hands_off = watch.add_agent(board, ColumnRole::Done, done("t-ho"));
    watch.run(CardCommand::SetHandsOff(hands_off, true));
    let old = CardAgent {
        settled: true,
        ..agent("t-2", AgentStatus::Idle)
    };
    let old = watch.add_agent(board, ColumnRole::Done, old);
    watch.monitor.settle_done();
    watch.monitor.settle_done();
    assert_eq!(watch.hands.take(), ["settle t-1"]);
    assert!(watch.agent(old).done_settle_handled);
    assert!(!watch.agent(hands_off).settled);

    let watch = watch.reopened();
    watch.monitor.settle_done();
    assert_eq!(watch.hands.take(), NOTHING);
}

#[test]
fn a_captains_thread_is_never_settled_for_a_card() {
    let watch = Watch::new();
    let card = watch.with_card(ColumnRole::Done, completed("captain-1"));
    watch.set_captain(watch.card(card).board_id, "captain-1");
    watch.monitor.settle_done();
    assert_eq!(watch.hands.take(), NOTHING);
}

#[test]
fn an_agent_at_work_is_settled_once_it_is_done() {
    let watch = Watch::new();
    let card = watch.with_card(ColumnRole::Done, agent("t-1", AgentStatus::Running));
    let mut watching = completed("t-1");
    watching.background_work = Some("Watching PR #7".to_owned());
    let mut asking = completed("t-1");
    asking.pending_request_count = 1;
    for busy in [agent("t-1", AgentStatus::Running), watching, asking] {
        watch.set_agent(card, busy);
        watch.monitor.settle_done();
        assert_eq!(watch.hands.take(), NOTHING);
    }
    watch.monitor.refresh(card);
    watch.monitor.settle_done();
    assert_eq!(watch.hands.take(), ["settle t-1"]);
}

#[test]
fn settling_waits_for_a_connection_to_t3() {
    let watch = Watch::new();
    let card = watch.with_card(ColumnRole::Done, completed("t-1"));
    watch.eyes.connected(false);
    watch.monitor.settle_done();
    assert_eq!(watch.hands.take(), NOTHING);
    assert!(!watch.agent(card).done_settle_handled);
    watch.eyes.connected(true);
    watch.monitor.settle_done();
    assert_eq!(watch.hands.take(), ["settle t-1"]);
}

#[test]
fn a_board_can_keep_its_threads() {
    let watch = Watch::new();
    let card = watch.with_card(ColumnRole::Done, completed("t-1"));
    let board = watch.card(card).board_id;
    assert!(watch.board(board).auto_settle_on_done);
    let keep = BoardField::AutoSettleOnDone(false);
    watch.run(BoardCommand::Edit(board, keep));
    watch.monitor.settle_done();
    assert_eq!(watch.hands.take(), NOTHING);
}

#[test]
fn a_failed_settling_waits_and_is_given_up_after_three() {
    let watch = Watch::new();
    let card = watch.with_card(ColumnRole::Done, completed("t-1"));
    let settle = || {
        watch.monitor.settle_done();
        watch.hands.take().len()
    };
    for _ in 0..MAX_ATTEMPTS {
        watch.hands.fail(refused());
        assert_eq!((settle(), settle()), (1, 0));
        assert!(!watch.agent(card).settled);
        watch.wait(RETRY);
    }
    watch.wait(Span::minutes(60));
    assert_eq!(settle(), 0, "given up until the next launch");
}

#[test]
fn a_second_try_can_work() {
    let watch = Watch::new();
    let card = watch.with_card(ColumnRole::Done, completed("t-1"));
    watch.hands.fail(refused());
    watch.monitor.settle_done();
    watch.wait(RETRY);
    watch.monitor.settle_done();
    assert_eq!(watch.hands.take(), ["settle t-1", "settle t-1"]);
    assert!(watch.agent(card).settled);
}

// HandsOffLockTests

#[test]
fn a_hands_off_card_in_done_is_left_alone_in_t3_and_in_rex() {
    let watch = Watch::new();
    let merged = |thread| with_pulls(thread, AgentStatus::Completed, &[merged_pr()]);
    let in_t3 = watch.with_card(ColumnRole::Done, merged("t-1"));
    let in_rex = watch.with_pane(|agent| agent.status = AgentStatus::Completed);
    watch.go(in_rex, MoveTo::Role(ColumnRole::Done), By::Clawban);
    for card in [in_t3, in_rex] {
        watch.run(CardCommand::SetHandsOff(card, true));
    }
    watch.heard();
    watch.monitor.settle_done();
    watch.monitor.settle_done();
    assert_eq!(watch.hands.take(), NOTHING);
    let logged = errands(&watch.heard());
    assert_eq!(logged.len(), 2, "once for each: {logged:?}");
    let is_settle = |errand: &Errand| matches!(errand, Errand::LogMove(line) if line.contains("suppressed auto-settle"));
    assert!(logged.iter().all(is_settle));

    let board = watch.card(in_t3).board_id;
    watch.add_agent(board, ColumnRole::Done, merged("t-2"));
    watch.monitor.settle_done();
    assert_eq!(watch.hands.take(), ["settle t-2"]);
}

// CompleteBoardTests

/// A board with a captain and a minion, and a card for each kind of agent, by thread.
fn board_of_agents(watch: &Watch) -> (BoardId, HashMap<String, CardId>) {
    let board = watch.project("Eng");
    watch.set_captain(board, "m-1");
    watch.set_minion(board, "n-1");
    let closed = pr(2, PrState::Closed);
    let merged = [pr(1, PrState::Merged), closed];
    let half = [pr(3, PrState::Merged), pr(4, PrState::Open)];
    let agents = [
        completed("t-done"),
        agent("t-idle", AgentStatus::Idle),
        with_pulls("t-merged", AgentStatus::Completed, &merged),
        agent("t-run", AgentStatus::Running),
        with_pulls("t-open", AgentStatus::Completed, &half),
        agent("t-wait", AgentStatus::Waiting),
        CardAgent {
            background_work: Some("Watching PR #5".to_owned()),
            ..completed("t-watch")
        },
        CardAgent {
            settled: true,
            ..completed("t-settled")
        },
    ];
    let cards = agents.map(|agent| {
        let thread = agent.thread_id.to_string();
        (thread, watch.add_agent(board, ColumnRole::Review, agent))
    });
    (board, HashMap::from(cards))
}

fn sorted(mut calls: Vec<String>) -> Vec<String> {
    calls.sort();
    calls
}

#[test]
fn completing_a_board_settles_what_is_finished() {
    let watch = Watch::new();
    let (board, cards) = board_of_agents(&watch);
    watch.monitor.complete_board(board).unwrap();
    let calls = watch.hands.take();
    assert_eq!(calls[..2], ["settle m-1", "settle n-1"]);
    let agents = ["settle t-done", "settle t-idle", "settle t-merged"];
    assert_eq!(sorted(calls[2..].to_vec()), agents);
    for (thread, card) in &cards {
        let is_live = ["t-run", "t-open", "t-wait", "t-watch"].contains(&thread.as_str());
        assert_eq!(watch.agent(*card).settled, !is_live, "{thread}");
    }
    assert!(watch.reopened().board(board).is_completed());
}

#[test]
fn a_board_is_completed_although_a_thread_could_not_be_settled() {
    let watch = Watch::new();
    let (board, _) = board_of_agents(&watch);
    watch.hands.fail(refused());
    let error = watch.monitor.complete_board(board).unwrap_err();
    assert_eq!(error.to_string(), "Couldn't settle 1 thread(s): T3 refused");
    assert_eq!(watch.hands.take().len(), 5, "the others were settled");
    assert!(watch.board(board).is_completed());
}

#[test]
fn completing_a_board_connects_to_t3_first() {
    let watch = Watch::new();
    let (board, _) = board_of_agents(&watch);
    watch.eyes.connected(false);
    watch.monitor.complete_board(board).unwrap();
    let calls = watch.hands.take();
    assert_eq!((calls[0].as_str(), calls.len()), ("connect", 6));
}

#[test]
fn completing_a_board_says_once_that_there_is_no_connection() {
    let watch = Watch::new();
    let (board, _) = board_of_agents(&watch);
    watch.eyes.connected(false);
    watch.hands.fail(RuntimeError::Failed("no CLI".to_owned()));
    let error = watch.monitor.complete_board(board).unwrap_err();
    assert_eq!(error.to_string(), "Couldn't settle 5 thread(s): no CLI");
    assert_eq!(watch.hands.take(), ["connect"]);
}

/// Only something the user did may give Clawban a session in T3.
#[test]
fn settling_by_itself_never_connects_to_t3() {
    let watch = Watch::new();
    let card = watch.with_card(ColumnRole::Done, completed("t-1"));
    watch.eyes.connected(false);
    watch.monitor.poll(true);
    assert_eq!(watch.hands.take(), NOTHING);
    let settled = watch
        .monitor
        .set_settled(card, true, Worktree::Keep, Asker::User);
    settled.unwrap();
    assert_eq!(watch.hands.take(), ["connect", "settle t-1"]);
}

#[test]
fn reopening_a_board_takes_back_only_its_coordinators() {
    let watch = Watch::new();
    let (board, cards) = board_of_agents(&watch);
    watch.monitor.complete_board(board).unwrap();
    watch.hands.take();
    watch.monitor.reopen_board(board).unwrap();
    assert_eq!(watch.hands.take(), ["unsettle m-1", "unsettle n-1"]);
    assert!(!watch.board(board).is_completed());
    assert!(watch.agent(cards["t-done"]).settled);
}

// RexBugSweepRegressionTests

#[test]
fn a_message_puts_a_finished_pane_to_work_whatever_its_old_hook_says() {
    let watch = Watch::new();
    let card = watch.with_pane(|agent| {
        agent.status = AgentStatus::Completed;
        agent.pull_requests = vec![open_pr()];
        agent.updated_at = Some(T0 - Span::minutes(2));
    });
    watch.eyes.show(PANE, |seen| {
        seen.updated_at = Some(T0 - Span::minutes(2));
    });
    let (answer, _) = watch.monitor.send(card, "Keep going").unwrap();
    assert_eq!(answer, Answer::Done(()));
    let sent = watch.hands.take_sent();
    assert_eq!(sent, [(PANE.to_owned(), "Keep going".to_owned())]);
    assert_eq!(watch.agent(card).status, AgentStatus::Running);
    watch.wait(Span::seconds(10));
    watch.monitor.poll(true);
    assert!(watch.eyes.looks() > 0);
    let now = watch.agent(card);
    assert_eq!(now.status, AgentStatus::Running);
    assert_eq!(now.pull_requests, [open_pr()]);
    assert_eq!(now.branch.as_deref(), Some("clawban/rex-card"));
}

#[test]
fn a_pane_at_work_refuses_a_second_agent_and_names_rex() {
    let watch = Watch::new();
    let card = watch.with_pane(|_| {});
    let refused = watch.monitor.start_agent(card, &StartOptions::default());
    let words = "This card's agent is already running; open it in Rex.";
    assert_eq!(refused.unwrap_err().to_string(), words);
}

#[test]
fn settling_a_pane_passes_on_whether_the_board_approves_cloves_steps() {
    for approves in [true, false] {
        let watch = Watch::new();
        let card = watch.with_pane(|agent| agent.status = AgentStatus::Completed);
        let board = watch.card(card).board_id;
        let mut rex = watch.board(board).rex.unwrap();
        rex.approve_clove_steps = approves;
        watch.run(BoardCommand::Edit(board, BoardField::Rex(Some(rex))));
        let remove = Worktree::Remove { keep_forks: false };
        watch
            .monitor
            .set_settled(card, true, remove, Asker::User)
            .unwrap();
        assert_eq!(*watch.hands.approvals.lock().unwrap(), [approves]);
    }
}

#[test]
fn completing_a_board_in_rex_counts_no_coordinator_and_speaks_of_panes() {
    let watch = Watch::new();
    let board = watch.project("Rex");
    watch.use_rex(board);
    watch.set_captain(board, "rex:captain");
    watch.put(|work| {
        let board = work.boards.get_mut(board).unwrap();
        board.captain.as_mut().unwrap().thread.runtime = Some(RuntimeKind::Rex);
    });
    let view = watch.view();
    let on = BoardContext {
        board: view.board(board).unwrap(),
        missions: &[],
    };
    let plan = CompletionPlan::new(on, &[]);
    assert_eq!(plan.settle_count(), 0);
    let message = plan.message(RuntimeKind::Rex);
    assert!(message.starts_with("No Rex panes to settle."), "{message}");
}

// Other acts.

#[test]
fn a_failed_message_changes_nothing() {
    let watch = Watch::new();
    let card = watch.with_pane(|agent| agent.status = AgentStatus::Completed);
    watch.hands.fail(refused());
    let failed = watch.monitor.send(card, "Go on").unwrap_err();
    assert_eq!(failed.to_string(), "T3 refused");
    assert_eq!(watch.agent(card).status, AgentStatus::Completed);
}

#[test]
fn detaching_lets_go_of_a_pane_and_leaves_a_thread_be() {
    let watch = Watch::new();
    let pane = watch.with_pane(|_| {});
    assert_eq!(watch.monitor.detach(pane).unwrap(), Answer::Done(()));
    assert_eq!(watch.hands.take(), ["let go rex:block:1"]);
    let thread = watch.with_card(ColumnRole::Todo, completed("t-1"));
    assert_eq!(watch.monitor.detach(thread).unwrap(), Answer::Done(()));
    assert_eq!(watch.hands.take(), NOTHING);
    assert!(watch.card(pane).agent.is_none() && watch.card(thread).agent.is_none());
    let none = watch.monitor.detach(thread).unwrap_err();
    assert_eq!(none.to_string(), "This card has no agent thread.");
}

/// The first of the safety rules, for everything the monitor does.
#[test]
fn a_dry_run_keeps_the_boards_current_and_reaches_no_agent() {
    let watch = Watch::new();
    let out = Outbound::dry_run(watch.engine.ports().clock.clone());
    let (engine, mail) = (watch.engine.clone(), Arc::new(Mail::new(T0)));
    let dry = Monitor::new(Tools::new(engine, out.clone(), mail, watch.eyes.clone()));
    let running = with_pulls("t-1", AgentStatus::Running, &[open_pr()]);
    let card = watch.with_card(ColumnRole::InProgress, running);
    let pane_card = watch.with_pane(|agent| {
        agent.runtime = Some(RuntimeKind::Rex);
        agent.rex = Some(pane("block:1"));
        agent.status = AgentStatus::Completed;
    });
    watch.eyes.connected(false);
    watch.eyes.pulls("t-1", &[merged_pr()]);
    dry.poll(true);
    assert_eq!(watch.role(card), ColumnRole::Done, "its own boards change");
    dry.poll(true);
    let (answer, progress) = dry.send(pane_card, "Go on").unwrap();
    assert_eq!((answer, progress.len()), (Answer::DryRun, 0));
    dry.set_settled(card, true, Worktree::Keep, Asker::User)
        .unwrap();
    dry.complete_board(watch.card(card).board_id).unwrap();
    assert_eq!(dry.detach(pane_card).unwrap(), Answer::DryRun);
    assert!(watch.card(pane_card).agent.is_none(), "the card is its own");
    assert!(
        !watch.agent(card).settled,
        "nothing was, so nothing says so"
    );
    let acts: Vec<_> = out.entries().iter().map(|e| e.act.to_string()).collect();
    let would_settle = acts.iter().filter(|act| *act == "settle t-1").count();
    assert_eq!(
        would_settle, 3,
        "by itself once, by hand, with the board: {acts:?}"
    );
    assert_eq!(out.summary(), "dry-run, 0 sent");
    assert_eq!(watch.hands.take(), NOTHING);
}

#[test]
fn an_agent_that_settles_a_thread_doesnt_connect_clawban_to_t3() {
    let watch = Watch::new();
    let card = watch.with_card(ColumnRole::Review, completed("t-1"));
    watch.eyes.connected(false);
    let settled = watch
        .monitor
        .set_settled(card, true, Worktree::Keep, Asker::Tool);
    settled.unwrap();
    assert_eq!(watch.hands.take(), ["settle t-1"]);
    assert!(watch.agent(card).settled);
}
