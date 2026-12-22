//! Cards move as their agents work.

use clawban_domain::board::column::ColumnRole;
use clawban_domain::card::agent::{AgentStatus, CardAgent};
use clawban_domain::ids::{BoardId, CardId};
use clawban_domain::pr::PrState;
use clawban_domain::pr::labels::prs_to_label;
use clawban_domain::time::Span;
use std::collections::HashSet;
use std::sync::Arc;

use super::{merged_pr, open_pr};
use crate::command::{By, CardCommand, CardField, MoveTo};
use crate::events::Errand;
use crate::monitor::acts::Worktree;
use crate::monitor::fakes::{Watch, completed, with_pulls};
use crate::monitor::schedule::{MERGED, rechecks_merged};
use crate::outbound::Asker;
use crate::testing::{T0, agent, errands, pr};
use clawban_domain::agent_runtime::RuntimeError;

const THREAD: &str = "t-1";

fn settled(pulls: &[clawban_domain::pr::PullRequestRef]) -> CardAgent {
    CardAgent {
        settled: true,
        ..with_pulls(THREAD, AgentStatus::Completed, pulls)
    }
}

fn moved_by(watch: &Watch, card: CardId) -> String {
    watch.card(card).last_move.expect("it moved").by
}

/// The board's cards stay where they are, whatever their agents do.
fn stop_auto_move(watch: &Watch, board: BoardId) {
    watch.put(|work| {
        let board = work.boards.get_mut(board).unwrap();
        board.t3.as_mut().unwrap().auto_move_cards = false;
    });
}

fn review_on_finish(watch: &Watch, board: BoardId) {
    watch.put(|work| {
        let board = work.boards.get_mut(board).unwrap();
        board.t3.as_mut().unwrap().move_to_review_on_finish = true;
    });
}

/// The user talks to the agent again: it runs, then stops with its pull requests as they were.
fn talk(watch: &Watch, card: CardId) {
    for status in [AgentStatus::Running, AgentStatus::Completed] {
        watch.eyes.status(THREAD, status);
        watch.monitor.refresh(card);
    }
}

// AutoMoveTests

#[test]
fn a_card_with_auto_move_off_stays_put() {
    let watch = Watch::new();
    let card = watch.with_card(
        ColumnRole::Review,
        with_pulls(THREAD, AgentStatus::Completed, &[open_pr()]),
    );
    watch.run(CardCommand::SetAutoMove(card, false));
    watch.eyes.pulls(THREAD, &[merged_pr()]);
    watch.monitor.refresh(card);
    assert_eq!(watch.role(card), ColumnRole::Review);
    assert!(!watch.card(card).auto_move_off_by_move);

    watch.go(card, MoveTo::Role(ColumnRole::Todo), By::User);
    watch.eyes.status(THREAD, AgentStatus::Running);
    watch.monitor.refresh(card);
    assert_eq!(watch.role(card), ColumnRole::Todo);
}

#[test]
fn a_merge_moves_a_card_to_done() {
    let watch = Watch::new();
    let card = watch.with_card(
        ColumnRole::Review,
        with_pulls(THREAD, AgentStatus::Completed, &[open_pr()]),
    );
    assert!(watch.card(card).moves_with_agent);
    watch.eyes.pulls(THREAD, &[merged_pr()]);
    watch.monitor.refresh(card);
    assert_eq!(watch.role(card), ColumnRole::Done);
    let by = moved_by(&watch, card);
    assert_eq!(by, "auto-move: all its PRs merged or closed");
}

#[test]
fn a_card_that_did_not_leave_done_by_hand_goes_back_there() {
    let watch = Watch::new();
    let card = watch.with_card(
        ColumnRole::Done,
        with_pulls(THREAD, AgentStatus::Completed, &[merged_pr()]),
    );
    watch.eyes.pulls(THREAD, &[merged_pr()]);
    watch.go(card, MoveTo::Role(ColumnRole::InProgress), By::Clawban);
    assert!(watch.card(card).moves_with_agent);
    talk(&watch, card);
    assert_eq!(watch.role(card), ColumnRole::Done);
}

#[test]
fn an_auto_move_goes_to_the_top() {
    let watch = Watch::new();
    let board = watch.t3_board();
    for title in ["Old 2", "Old 1"] {
        watch.add(board, ColumnRole::Done, title);
    }
    let before = watch.titles(board, ColumnRole::Done);
    let agent = with_pulls(THREAD, AgentStatus::Completed, &[open_pr()]);
    let card = watch.add_agent(board, ColumnRole::Review, agent);
    watch.eyes.pulls(THREAD, &[merged_pr()]);
    watch.monitor.refresh(card);
    let titles = watch.titles(board, ColumnRole::Done);
    assert_eq!(titles[0], THREAD);
    assert_eq!(titles[1..], before);
}

#[test]
fn finishing_without_a_pull_request_moves_to_review_only_where_wanted() {
    let watch = Watch::new();
    let finish = |board, status| {
        let card = watch.add_agent(
            board,
            ColumnRole::InProgress,
            agent(THREAD, AgentStatus::Running),
        );
        watch.eyes.status(THREAD, status);
        watch.monitor.refresh(card);
        let role = watch.role(card);
        watch.run(CardCommand::SetAgent(card, None));
        role
    };
    let board = watch.t3_board();
    let stays = finish(board, AgentStatus::Completed);
    assert_eq!(stays, ColumnRole::InProgress);
    review_on_finish(&watch, board);
    assert_eq!(finish(board, AgentStatus::Completed), ColumnRole::Review);
    let failed = finish(board, AgentStatus::Failed);
    assert_eq!(failed, ColumnRole::InProgress);
}

// HandsOffLockTests

#[test]
fn a_hands_off_card_stays_put_and_the_log_says_what_did_not_happen() {
    let watch = Watch::new();
    let card = watch.with_card(ColumnRole::Todo, agent(THREAD, AgentStatus::Idle));
    watch.run(CardCommand::SetHandsOff(card, true));
    watch.heard();
    watch.eyes.settled(THREAD, Some(false));
    watch.eyes.status(THREAD, AgentStatus::Running);
    watch.monitor.refresh(card);
    watch.eyes.status(THREAD, AgentStatus::Completed);
    for pull in [open_pr(), merged_pr()] {
        watch.eyes.pulls(THREAD, &[pull]);
        watch.monitor.refresh(card);
    }
    assert_eq!(watch.role(card), ColumnRole::Todo);
    let logged = |watch: &Watch| {
        let errands = errands(&watch.heard()).into_iter();
        let lines = errands.filter_map(|errand| match errand {
            Errand::LogMove(line) => Some(line),
            _ => None,
        });
        lines.collect::<Vec<_>>()
    };
    let lines = logged(&watch);
    assert_eq!(lines.len(), 3, "{lines:?}");
    assert!(
        lines
            .iter()
            .all(|line| line.contains("suppressed auto-move"))
    );

    watch.go(card, MoveTo::Role(ColumnRole::Done), By::Clawban);
    watch.set_agent(card, settled(&[merged_pr()]));
    watch
        .eyes
        .pulls(THREAD, &[merged_pr(), pr(8, PrState::Open)]);
    watch.eyes.settled(THREAD, Some(true));
    watch.monitor.refresh(card);
    watch.eyes.settled(THREAD, Some(false));
    watch.monitor.refresh(card);
    assert_eq!(watch.role(card), ColumnRole::Done);

    watch.run(CardCommand::SetHandsOff(card, false));
    watch.go(card, MoveTo::Role(ColumnRole::Review), By::Clawban);
    let open = with_pulls(THREAD, AgentStatus::Completed, &[open_pr()]);
    watch.set_agent(card, open);
    watch.eyes.pulls(THREAD, &[merged_pr()]);
    watch.monitor.refresh(card);
    assert_eq!(watch.role(card), ColumnRole::Done);
}

// UnsettleMoveTests

#[test]
fn a_thread_unsettled_in_t3_puts_its_card_back_to_work() {
    let watch = Watch::new();
    let board = watch.personal("Mine");
    watch.use_t3(board);
    let mut done = settled(&[]);
    done.done_settle_handled = true;
    let card = watch.add_agent(board, ColumnRole::Done, done);
    watch.eyes.settled(THREAD, Some(true));
    watch.monitor.refresh(card);
    assert_eq!(watch.role(card), ColumnRole::Done, "still settled");

    watch.eyes.settled(THREAD, Some(false));
    watch.monitor.refresh(card);
    let now = watch.card(card);
    let last = now.last_move.clone().unwrap();
    assert_eq!((last.from.as_str(), last.to.as_str()), ("Done", "Doing"));
    assert_eq!(last.by, "auto-move: its thread was unsettled in T3");
    assert!(!now.moves_with_agent && now.auto_move_off_by_move);
    assert!(!watch.agent(card).settled);
    // The next time it lands in Done it is settled again.
    watch.monitor.settle_done();
    assert!(!watch.agent(card).done_settle_handled);
}

#[test]
fn an_unsettled_thread_moves_its_card_back_from_review() {
    let watch = Watch::new();
    let card = watch.with_card(ColumnRole::Review, settled(&[]));
    watch.eyes.settled(THREAD, Some(false));
    watch.monitor.refresh(card);
    assert_eq!(watch.role(card), ColumnRole::InProgress);
    assert_eq!(watch.card(card).last_move.unwrap().to, "In Progress");
}

#[test]
fn a_card_in_progress_does_not_move_when_its_thread_is_unsettled() {
    let watch = Watch::new();
    let card = watch.with_card(ColumnRole::InProgress, settled(&[]));
    watch.eyes.settled(THREAD, Some(false));
    watch.monitor.refresh(card);
    assert_eq!(watch.role(card), ColumnRole::InProgress);
    assert_eq!(watch.card(card).last_move, None);
}

#[test]
fn unsettling_reopens_a_card_with_auto_move_off() {
    let watch = Watch::new();
    let card = watch.with_card(ColumnRole::Done, settled(&[]));
    watch.run(CardCommand::SetAutoMove(card, false));
    watch.eyes.settled(THREAD, Some(false));
    watch.monitor.refresh(card);
    assert_eq!(watch.role(card), ColumnRole::InProgress);
    assert!(!watch.agent(card).settled);
}

#[test]
fn a_board_with_auto_move_off_keeps_its_cards_where_they_are() {
    let watch = Watch::new();
    let card = watch.with_card(ColumnRole::Done, settled(&[]));
    stop_auto_move(&watch, watch.card(card).board_id);
    watch.eyes.settled(THREAD, Some(false));
    watch.monitor.refresh(card);
    assert_eq!(watch.role(card), ColumnRole::Done);
}

#[test]
fn a_thread_that_was_never_settled_was_not_unsettled() {
    let watch = Watch::new();
    let card = watch.with_card(ColumnRole::Done, completed(THREAD));
    for settled in [Some(false), None] {
        watch.eyes.settled(THREAD, settled);
        watch.monitor.refresh(card);
        assert_eq!(watch.role(card), ColumnRole::Done);
    }
}

#[test]
fn settling_does_not_move_a_card() {
    let watch = Watch::new();
    let card = watch.with_card(ColumnRole::InProgress, completed(THREAD));
    watch.eyes.settled(THREAD, Some(true));
    watch.monitor.refresh(card);
    assert_eq!(watch.role(card), ColumnRole::InProgress);
    assert!(watch.agent(card).settled);
}

#[test]
fn a_move_on_a_linear_board_is_pushed() {
    let watch = Watch::new();
    let board = watch.linear("Eng", "t", None);
    watch.use_t3(board);
    let card = watch.add_agent(board, ColumnRole::Done, settled(&[]));
    watch.put(|work| {
        work.cards.edit(card, |card| card.dirty = false);
    });
    watch.eyes.settled(THREAD, Some(false));
    watch.monitor.refresh(card);
    assert_eq!(watch.role(card), ColumnRole::InProgress);
    assert!(watch.card(card).dirty);
}

#[test]
fn unsettling_from_clawban_moves_once_and_later_looks_leave_the_card_alone() {
    let watch = Watch::new();
    let card = watch.with_card(ColumnRole::Done, settled(&[merged_pr()]));
    watch.eyes.pulls(THREAD, &[merged_pr()]);
    let unsettled = watch
        .monitor
        .set_settled(card, false, Worktree::Keep, Asker::User);
    unsettled.unwrap();
    assert_eq!(watch.hands.take(), ["unsettle t-1"]);
    assert_eq!(watch.role(card), ColumnRole::InProgress);
    let by = moved_by(&watch, card);
    assert_eq!(by, "auto-move: you unsettled its thread");
    assert!(!watch.card(card).moves_with_agent);

    watch.go(card, MoveTo::Role(ColumnRole::Done), By::User);
    watch.eyes.settled(THREAD, Some(false));
    watch.eyes.unsettled_in_t3(THREAD);
    watch.monitor.refresh(card);
    watch.wait(Span::minutes(20));
    watch.monitor.poll(true);
    assert_eq!(watch.role(card), ColumnRole::Done);
    assert_eq!(moved_by(&watch, card), "you");
}

#[test]
fn a_look_during_an_unsettling_of_clawbans_own_does_not_move_the_card() {
    let watch = Watch::new();
    let card = watch.with_card(ColumnRole::Done, settled(&[]));
    let monitor = Arc::downgrade(&watch.monitor);
    let (eyes, engine) = (Arc::clone(&watch.eyes), watch.engine.clone());
    *watch.hands.on_settle.lock().unwrap() = Some(Box::new(move |on| {
        eyes.settled(THREAD, Some(on));
        monitor.upgrade().unwrap().refresh(card);
        let card = engine.view().card(card).cloned().unwrap();
        assert_eq!(card.last_move, None, "not yet");
    }));
    let unsettled = watch
        .monitor
        .set_settled(card, false, Worktree::Keep, Asker::User);
    unsettled.unwrap();
    assert_eq!(watch.role(card), ColumnRole::InProgress);
    let by = moved_by(&watch, card);
    assert_eq!(by, "auto-move: you unsettled its thread");
    assert!(!watch.agent(card).settled);
}

#[test]
fn unsettling_from_clawban_asks_the_board_and_not_the_card() {
    for (board_moves, role) in [(true, ColumnRole::InProgress), (false, ColumnRole::Done)] {
        let watch = Watch::new();
        let card = watch.with_card(ColumnRole::Done, settled(&[]));
        watch.run(CardCommand::SetAutoMove(card, false));
        if !board_moves {
            stop_auto_move(&watch, watch.card(card).board_id);
        }
        let unsettled = watch
            .monitor
            .set_settled(card, false, Worktree::Keep, Asker::User);
        unsettled.unwrap();
        assert_eq!(watch.role(card), role);
        assert!(!watch.agent(card).settled);
    }
}

#[test]
fn a_card_stays_when_unsettling_fails_or_its_thread_is_settled() {
    let watch = Watch::new();
    let board = watch.t3_board();
    let card = watch.add_agent(board, ColumnRole::Done, settled(&[]));
    let refused = RuntimeError::Failed("T3 refused".to_owned());
    watch.hands.fail(refused);
    let failed = watch
        .monitor
        .set_settled(card, false, Worktree::Keep, Asker::User);
    assert_eq!(failed.unwrap_err().to_string(), "T3 refused");
    assert_eq!(watch.role(card), ColumnRole::Done);
    assert!(watch.agent(card).settled);

    let other = watch.add_agent(board, ColumnRole::Review, completed("t-2"));
    let done = watch
        .monitor
        .set_settled(other, true, Worktree::Keep, Asker::User);
    done.unwrap();
    assert_eq!(watch.role(other), ColumnRole::Review);
    assert!(watch.agent(other).settled);
}

#[test]
fn a_settled_card_whose_work_merged_is_looked_at_once_t3_shows_it_unsettled() {
    let watch = Watch::new();
    let card = watch.with_card(ColumnRole::Done, settled(&[merged_pr()]));
    watch.eyes.pulls(THREAD, &[merged_pr()]);
    watch.eyes.settled(THREAD, Some(false));
    watch.monitor.poll(true);
    assert_eq!(watch.eyes.looks(), 0);
    assert_eq!(watch.role(card), ColumnRole::Done);

    watch.eyes.unsettled_in_t3(THREAD);
    watch.monitor.poll(true);
    assert_eq!(watch.eyes.looks(), 1);
    assert_eq!(watch.role(card), ColumnRole::InProgress);
    assert!(!watch.agent(card).settled);
}

#[test]
fn a_merged_card_is_looked_at_again_when_its_thread_ran_and_goes_back_to_review() {
    let watch = Watch::new();
    let merged = with_pulls(THREAD, AgentStatus::Completed, &[merged_pr()]);
    let card = watch.with_card(ColumnRole::Done, merged);
    watch.put(|work| {
        let board = work.cards.get(card).unwrap().board_id;
        work.boards.get_mut(board).unwrap().auto_settle_on_done = false;
    });
    watch.eyes.pulls(THREAD, &[merged_pr()]);
    watch.monitor.poll(true);
    assert_eq!(watch.eyes.looks(), 1, "once after a launch");
    watch.wait(Span::seconds(60));
    watch.monitor.poll(true);
    assert_eq!(watch.eyes.looks(), 1);

    let second = pr(8, PrState::Open);
    watch.eyes.pulls(THREAD, &[merged_pr(), second.clone()]);
    watch.eyes.finished(THREAD, T0 + Span::seconds(55));
    watch.monitor.poll(true);
    assert_eq!(watch.eyes.looks(), 1, "the finish is read after the looks");
    watch.wait(Span::seconds(5));
    watch.monitor.poll(true);
    assert_eq!(watch.eyes.looks(), 2);
    assert_eq!(watch.role(card), ColumnRole::Review);
    let by = moved_by(&watch, card);
    let why = "auto-move: its agent opened another PR after its work merged";
    assert_eq!(by, why);
    assert!(watch.card(card).moves_with_agent);

    // Its labels are the card's own.
    let own = Some(vec!["ci-improvements".to_owned()]);
    watch.run(CardCommand::Edit(card, vec![CardField::PrLabels(own)]));
    let mut board = watch.board(watch.card(card).board_id);
    board.pr_labels = vec!["board-label".to_owned()];
    let among = HashSet::from([second.url.clone()]);
    let now = watch.card(card);
    let pulls = prs_to_label(&now, &board, Some(&among), |_| None);
    assert_eq!(pulls, [&second]);
    assert_eq!(now.agent_pr_labels(&board), ["ci-improvements"]);
}

#[test]
fn a_merged_card_is_looked_at_now_and_then_anyway() {
    let watch = Watch::new();
    let merged = with_pulls(THREAD, AgentStatus::Completed, &[merged_pr()]);
    let card = watch.with_card(ColumnRole::InProgress, merged);
    watch.eyes.pulls(THREAD, &[merged_pr()]);
    watch.monitor.poll(true);
    watch
        .eyes
        .pulls(THREAD, &[merged_pr(), pr(8, PrState::Open)]);
    watch.wait(Span::seconds(599));
    watch.monitor.poll(true);
    assert_eq!(watch.eyes.looks(), 1);
    watch.wait(Span::seconds(1));
    watch.monitor.poll(true);
    assert_eq!(watch.eyes.looks(), 2);
    assert_eq!(watch.role(card), ColumnRole::Review);
}

#[test]
fn a_merged_card_with_auto_move_off_stays_in_done_with_its_new_pull_request() {
    let watch = Watch::new();
    let merged = with_pulls(THREAD, AgentStatus::Completed, &[merged_pr()]);
    let card = watch.with_card(ColumnRole::Done, merged);
    watch.run(CardCommand::SetAutoMove(card, false));
    watch
        .eyes
        .pulls(THREAD, &[merged_pr(), pr(8, PrState::Open)]);
    watch.monitor.poll(true);
    assert_eq!(watch.eyes.looks(), 1);
    assert_eq!(watch.agent(card).open_pr_count(), 1);
    assert_eq!(watch.role(card), ColumnRole::Done);
}

#[test]
fn a_merged_thread_is_rechecked_after_a_launch_a_run_or_a_while() {
    let minute = T0 + Span::minutes(1);
    let second = Span::seconds(1);
    assert!(rechecks_merged(None, None, T0));
    assert!(!rechecks_merged(Some(T0), Some(T0 - second), minute));
    assert!(rechecks_merged(Some(T0), Some(T0 + second), minute));
    assert!(rechecks_merged(Some(T0), None, T0 + MERGED));
}

// BackgroundWorkTests

fn watching(watch: &Watch, work: Option<&str>) {
    let work = work.map(str::to_owned);
    watch.eyes.show(THREAD, |seen| seen.background_work = work);
}

#[test]
fn a_watched_pull_request_holds_the_card_until_the_watch_ends() {
    let watch = Watch::new();
    let running = with_pulls(THREAD, AgentStatus::Running, &[open_pr()]);
    let card = watch.with_card(ColumnRole::InProgress, running);
    watch.eyes.status(THREAD, AgentStatus::Running);
    watch.eyes.pulls(THREAD, &[open_pr()]);
    watch.monitor.refresh(card);
    assert_eq!(watch.role(card), ColumnRole::InProgress);

    watch.eyes.status(THREAD, AgentStatus::Completed);
    watching(&watch, Some("Watching PR #7"));
    watch.monitor.refresh(card);
    watch.monitor.refresh(card);
    assert_eq!(watch.role(card), ColumnRole::InProgress);
    assert_eq!(watch.agent(card).display_state(false), "Watching PR #7");

    watching(&watch, None);
    watch.monitor.refresh(card);
    assert_eq!(watch.role(card), ColumnRole::Review);
    assert_eq!(watch.agent(card).display_state(false), "PR open");
}

/// T3 says "waiting" of a thread whose turn ended while it watches its pull request.
#[test]
fn a_waiting_thread_that_asks_nothing_moves_on_once_its_wait_ends() {
    for (pulls, end) in [
        (vec![open_pr()], ColumnRole::Review),
        (vec![merged_pr()], ColumnRole::Done),
        (vec![], ColumnRole::Review),
    ] {
        let watch = Watch::new();
        let running = with_pulls(THREAD, AgentStatus::Running, &pulls);
        let card = watch.with_card(ColumnRole::InProgress, running);
        review_on_finish(&watch, watch.card(card).board_id);
        watch.eyes.pulls(THREAD, &pulls);
        watch.eyes.status(THREAD, AgentStatus::Waiting);
        watch.monitor.refresh(card);
        assert_eq!(watch.role(card), ColumnRole::InProgress);
        assert!(!watch.agent(card).needs_input());
        watch.eyes.status(THREAD, AgentStatus::Completed);
        watch.monitor.refresh(card);
        assert_eq!(watch.role(card), end);
    }
}

#[test]
fn a_pull_request_opened_during_a_run_waits_for_its_end() {
    let watch = Watch::new();
    let card = watch.with_card(ColumnRole::InProgress, agent(THREAD, AgentStatus::Running));
    watch.eyes.status(THREAD, AgentStatus::Running);
    watch.eyes.pulls(THREAD, &[open_pr()]);
    watch.monitor.refresh(card);
    assert_eq!(watch.role(card), ColumnRole::InProgress);
    watch.eyes.status(THREAD, AgentStatus::Completed);
    watch.monitor.refresh(card);
    assert_eq!(watch.role(card), ColumnRole::Review);
}

#[test]
fn a_card_in_review_stays_there_while_its_agent_watches() {
    let watch = Watch::new();
    let done = with_pulls(THREAD, AgentStatus::Completed, &[open_pr()]);
    let card = watch.with_card(ColumnRole::Review, done);
    watch.eyes.pulls(THREAD, &[open_pr()]);
    watching(&watch, Some("Watching PR #7"));
    watch.monitor.refresh(card);
    assert_eq!(watch.role(card), ColumnRole::Review);
    assert_eq!(watch.agent(card).display_state(false), "Watching PR #7");
}

#[test]
fn a_merge_during_background_work_moves_to_done_once_that_ends() {
    let watch = Watch::new();
    let running = with_pulls(THREAD, AgentStatus::Running, &[open_pr()]);
    let card = watch.with_card(ColumnRole::InProgress, running);
    watch.eyes.status(THREAD, AgentStatus::Completed);
    watch.eyes.pulls(THREAD, &[merged_pr()]);
    watching(&watch, Some("Waiting for deploy"));
    watch.monitor.refresh(card);
    assert_eq!(watch.role(card), ColumnRole::InProgress);
    watching(&watch, None);
    watch.monitor.refresh(card);
    assert_eq!(watch.role(card), ColumnRole::Done);
}

// AgentsInFlightTests

#[test]
fn a_dismissed_turn_comes_back_once_the_agent_runs_again() {
    let watch = Watch::new();
    let mut dismissed = completed(THREAD);
    dismissed.turn_dismissed = true;
    let card = watch.with_card(ColumnRole::Todo, dismissed);
    watch.monitor.refresh(card);
    assert!(watch.agent(card).turn_dismissed);
    watch.eyes.status(THREAD, AgentStatus::Running);
    watch.monitor.refresh(card);
    assert!(!watch.agent(card).turn_dismissed);
}

#[test]
fn a_card_moved_by_a_tool_that_unsettled_its_thread_says_so() {
    let watch = Watch::new();
    let card = watch.with_card(ColumnRole::Done, settled(&[]));
    let unsettled = watch
        .monitor
        .set_settled(card, false, Worktree::Keep, Asker::Tool);
    unsettled.unwrap();
    assert_eq!(watch.role(card), ColumnRole::InProgress);
    let by = moved_by(&watch, card);
    assert_eq!(
        by,
        "auto-move: a clawban_settle_thread tool call unsettled its thread"
    );
}
