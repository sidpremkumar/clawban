//! What pull requests do to cards, and labelling them.

use clawban_domain::board::column::ColumnRole;
use clawban_domain::card::agent::{AgentStatus, CardAgent};
use clawban_domain::card::loop_guard::LoopKind;
use clawban_domain::coordinator::report::PrTransition;
use clawban_domain::ids::CardId;
use clawban_domain::inbox::InboxKind;
use clawban_domain::pr::{PrChecks, PrDetails, PrReview, PrState};
use clawban_domain::time::Span;

use super::{merged_pr, open_pr};
use crate::command::{BoardCommand, BoardField, By, CardCommand, MoveTo};
use crate::monitor::fakes::{PANE, Watch, completed, with_pulls};
use crate::monitor::pulls::{being_worked_on, to_read};
use crate::testing::{T0, agent, on_a_pool, pr};

fn details(checks: PrChecks, sha: &str) -> PrDetails {
    PrDetails {
        checks,
        head_sha: Some(sha.to_owned()),
        ..PrDetails::open(7, open_pr().url, "Fix the loop")
    }
}

/// GitHub said this about pull request 7, and Clawban read it.
fn says(watch: &Watch, pull: PrDetails) {
    let url = pull.url.clone();
    watch.eyes.news(pull);
    watch.monitor.read_pulls(&[url], true);
}

fn fails(watch: &Watch, shas: &[&str]) {
    for sha in shas {
        says(watch, details(PrChecks::Failing, sha));
    }
}

fn bounces(watch: &Watch, card: CardId) -> u32 {
    let state = watch.agent(card).loop_state;
    state.map_or(0, |state| state.bounce_count)
}

fn open_inbox(watch: &Watch, card: CardId) -> usize {
    let board = watch.board(watch.card(card).board_id);
    board.open_inbox().count()
}

fn card(watch: &Watch) -> CardId {
    let agent = with_pulls("t-1", AgentStatus::Completed, &[open_pr()]);
    watch.with_card(ColumnRole::InProgress, agent)
}

fn is_paused(watch: &Watch, card: CardId) -> bool {
    watch.agent(card).is_loop_paused()
}

// CardLoopGuardTests

#[test]
fn a_failure_seen_again_counts_once() {
    let watch = Watch::new();
    let card = card(&watch);
    fails(&watch, &["aaa1111", "aaa1111", "aaa1111"]);
    let state = watch.agent(card).loop_state.unwrap();
    assert_eq!(state.kind, LoopKind::CiLoop);
    assert_eq!((state.bounce_count, state.seen_attempt_keys.len()), (1, 1));
    assert!(!state.is_paused() && state.inbox_item_id.is_none());
    assert_eq!(open_inbox(&watch, card), 0);
}

#[test]
fn three_failures_pause_the_card_and_file_one_inbox_item() {
    let watch = Watch::new();
    let card = card(&watch);
    let board = watch.card(card).board_id;
    watch.set_captain(board, "captain");
    watch.set_minion(board, "minion");
    fails(&watch, &["111aaaa", "222bbbb"]);
    assert_eq!((bounces(&watch, card), is_paused(&watch, card)), (2, false));
    fails(&watch, &["333cccc"]);
    let state = watch.agent(card).loop_state.unwrap();
    assert!(state.is_paused());
    assert_eq!(state.badge_label(), "Loop paused · 3x CI");
    let on = watch.board(board);
    let items: Vec<_> = on.open_inbox().collect();
    assert_eq!(items.len(), 1);
    assert_eq!(state.inbox_item_id.as_ref(), Some(&items[0].id));
    assert_eq!(items[0].kind, InboxKind::Action);
    assert_eq!(items[0].linked_card_id(), Some(card));
    assert!(on.inbox_item_needs_user(items[0]));

    fails(&watch, &["444dddd"]);
    let after = watch.agent(card).loop_state.unwrap();
    assert_eq!(after.bounce_count, 4);
    assert_eq!(after.inbox_item_id, state.inbox_item_id);
    assert_eq!(open_inbox(&watch, card), 1);
}

#[test]
fn passing_checks_reset_the_guard_on_drafts_and_approved_ones_too() {
    let watch = Watch::new();
    let card = card(&watch);
    let draft = PrDetails {
        is_draft: true,
        ..details(PrChecks::Passing, "ddd4444")
    };
    let approved = PrDetails {
        review: PrReview::Approved,
        ..details(PrChecks::Passing, "1118888")
    };
    let rounds = [
        (["aaa1111", "bbb2222", "ccc3333"], draft),
        (["eee5555", "fff6666", "0007777"], approved),
    ];
    for (shas, passing) in rounds {
        fails(&watch, &shas);
        assert!(is_paused(&watch, card));
        let item = watch.agent(card).loop_state.unwrap().inbox_item_id;
        assert!(!PrTransition::is_ready(&passing));
        says(&watch, passing);
        assert_eq!(watch.agent(card).loop_state, None);
        assert_eq!(open_inbox(&watch, card), 0);
        let board = watch.board(watch.card(card).board_id);
        let answered = board.resolved_inbox().into_iter();
        assert!(answered.map(|i| Some(&i.id)).any(|id| id == item.as_ref()));
    }
}

#[test]
fn nothing_is_counted_on_a_hands_off_card() {
    let watch = Watch::new();
    let card = card(&watch);
    watch.run(CardCommand::SetHandsOff(card, true));
    fails(&watch, &["111aaaa", "222bbbb", "333cccc", "444dddd"]);
    for minute in 0..4 {
        let at = T0 + Span::minutes(minute);
        watch.eyes.fails("t-1", "Build failed", Some(at));
        watch.monitor.refresh(card);
    }
    assert_eq!(watch.agent(card).status, AgentStatus::Failed);
    assert_eq!(watch.agent(card).loop_state, None);
    assert_eq!(open_inbox(&watch, card), 0);

    watch.run(CardCommand::SetHandsOff(card, false));
    fails(&watch, &["555eeee", "666ffff", "7770000"]);
    assert!(is_paused(&watch, card));
    assert_eq!(open_inbox(&watch, card), 1);
}

#[test]
fn a_paused_card_taken_over_by_hand_is_freed_when_its_pull_request_recovers() {
    let passing = || details(PrChecks::Passing, "999aaaa");
    let merged = PrDetails {
        state: PrState::Merged,
        ..passing()
    };
    for recovered in [passing(), merged] {
        let watch = Watch::new();
        let card = card(&watch);
        fails(&watch, &["111aaaa", "222bbbb", "333cccc"]);
        assert!(is_paused(&watch, card));
        watch.run(CardCommand::SetHandsOff(card, true));
        says(&watch, recovered);
        assert_eq!(watch.agent(card).loop_state, None);
        assert_eq!(open_inbox(&watch, card), 0);
    }
}

#[test]
fn a_failed_run_without_a_time_counts_once_and_later_ones_go_on_from_there() {
    let watch = Watch::new();
    let card = watch.with_card(ColumnRole::InProgress, agent("t-1", AgentStatus::Failed));
    for _ in 0..5 {
        watch.eyes.fails("t-1", "Exit code 1", None);
        watch.monitor.refresh(card);
        watch.wait(Span::seconds(15));
    }
    assert_eq!((bounces(&watch, card), is_paused(&watch, card)), (1, false));
    assert_eq!(open_inbox(&watch, card), 0);
    for (minute, count) in [(5, 2), (10, 3)] {
        let at = T0 + Span::minutes(minute);
        watch.eyes.fails("t-1", "Exit code 1", Some(at));
        watch.monitor.refresh(card);
        assert_eq!(bounces(&watch, card), count);
    }
    assert!(is_paused(&watch, card));
    assert_eq!(open_inbox(&watch, card), 1);

    watch.monitor.reset_loop(card, "The user reset it");
    assert_eq!(watch.agent(card).loop_state, None);
    assert_eq!(open_inbox(&watch, card), 0);
}

#[test]
fn a_message_from_clawban_resets_the_guard() {
    let watch = Watch::new();
    let card = card(&watch);
    fails(&watch, &["111aaaa", "222bbbb", "333cccc"]);
    watch.monitor.send(card, "Try the other way").unwrap();
    assert_eq!(watch.agent(card).loop_state, None);
    assert_eq!(open_inbox(&watch, card), 0);
}

// GitHubPRDiscoveryTests

#[test]
fn a_merge_on_github_moves_a_card_in_rex_to_done() {
    let watch = Watch::new();
    let card = watch.with_pane(|agent| {
        agent.status = AgentStatus::Completed;
        agent.pull_requests = vec![open_pr()];
    });
    watch.go(card, MoveTo::Role(ColumnRole::Review), By::Clawban);
    says(&watch, details(PrChecks::Passing, "aaa1111"));
    assert_eq!(watch.role(card), ColumnRole::Review);
    says(
        &watch,
        PrDetails {
            state: PrState::Merged,
            ..details(PrChecks::Passing, "aaa1111")
        },
    );
    assert_eq!(watch.agent(card).pull_requests, [merged_pr()]);
    assert_eq!(watch.role(card), ColumnRole::Done);
}

#[test]
fn a_pull_request_on_the_branch_of_a_pane_is_found_read_and_labelled() {
    let watch = Watch::new();
    let card = watch.with_pane(|_| {});
    let board = watch.card(card).board_id;
    let labels = BoardField::PrLabels(vec!["agent".to_owned()]);
    watch.run(BoardCommand::Edit(board, labels));
    watch.eyes.status(PANE, AgentStatus::Running);
    watch.monitor.poll(true);
    assert_eq!(watch.eyes.searches(), 1);
    watch.eyes.on_branch("clawban/rex-card", &[open_pr()]);
    watch.wait(Span::seconds(10));
    watch.monitor.poll(true);
    assert_eq!(watch.eyes.searches(), 1, "at most twice a minute");
    watch.wait(Span::seconds(20));
    watch.monitor.poll(true);
    assert_eq!(watch.agent(card).pull_requests, [open_pr()]);
    assert_eq!(watch.eyes.asked_pulls(), [open_pr().url]);
    let label = format!("label {} agent", open_pr().url);
    assert_eq!(watch.hands.take(), [label]);
    assert!(watch.card(card).labelled_prs.contains(&open_pr().url));
}

// Reading and labelling.

#[test]
fn open_pull_requests_are_read_first_and_each_once() {
    let watch = Watch::new();
    let board = watch.t3_board();
    let (merged, open, shared) = (
        pr(1, PrState::Merged),
        pr(2, PrState::Open),
        pr(3, PrState::Open),
    );
    let first = [merged.clone(), shared.clone()];
    let done = with_pulls("t-1", AgentStatus::Completed, &first);
    let runs = with_pulls("t-2", AgentStatus::Running, &[open.clone(), shared.clone()]);
    watch.add_agent(board, ColumnRole::Todo, done);
    watch.add_agent(board, ColumnRole::Todo, runs);
    let view = watch.view();
    let urls = to_read(&view);
    assert_eq!(urls.len(), 3);
    assert_eq!(urls[2], merged.url);
    let working = being_worked_on(&view);
    assert_eq!(working, [open.url, shared.url].into());
}

#[test]
fn a_new_pull_request_is_labelled_once_and_a_board_again_on_request() {
    let watch = Watch::new();
    let card = watch.with_card(ColumnRole::Todo, completed("t-1"));
    let board = watch.card(card).board_id;
    let labels = BoardField::PrLabels(vec!["agent".to_owned()]);
    watch.run(BoardCommand::Edit(board, labels));
    watch.eyes.pulls("t-1", &[open_pr()]);
    watch.monitor.refresh(card);
    watch.monitor.refresh(card);
    let label = [format!("label {} agent", open_pr().url)];
    assert_eq!(watch.hands.take(), label);
    watch.monitor.label_unlabelled(card);
    assert!(watch.hands.take().is_empty());
    assert_eq!(watch.monitor.label_board(board).labelled, 1);
    assert_eq!(watch.hands.take(), label);
}

#[test]
fn a_deleted_thread_takes_nothing_else_with_it() {
    let watch = Watch::new();
    let agent = CardAgent {
        pull_requests: vec![open_pr()],
        ..completed("t-1")
    };
    let card = watch.with_card(ColumnRole::Review, agent);
    watch.eyes.status("t-1", AgentStatus::Missing);
    watch.monitor.refresh(card);
    assert_eq!(watch.role(card), ColumnRole::Review);
    assert_eq!(watch.monitor.refresh(card), []);
}

#[test]
fn a_label_that_panics_failed_and_can_be_tried_again() {
    let watch = Watch::new();
    let done = CardAgent {
        pull_requests: vec![open_pr()],
        ..completed("t-1")
    };
    let card = watch.with_card(ColumnRole::Review, done);
    let board = watch.card(card).board_id;
    let labels = BoardField::PrLabels(vec!["agent".to_owned()]);
    watch.run(BoardCommand::Edit(board, labels));
    watch.hands.bug.plant("label");
    let mut report = None;
    on_a_pool(|| report = Some(watch.monitor.label_board(board)));
    let again = watch.monitor.label_board(board);
    assert_eq!(again.labelled, 1);
    let report = report.unwrap();
    assert_eq!((report.labelled, report.failed), (0, 1));
}
