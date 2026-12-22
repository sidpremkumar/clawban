//! Sending what the coordinators are told, and what they are owed.

use std::sync::Arc;

use clawban_domain::card::agent::AgentStatus;
use clawban_domain::coordinator::obligations::ObligationKind;
use clawban_domain::ids::ThreadId;
use clawban_domain::time::Span;

use super::{Crew, mins};
use crate::events::Change;
use crate::notify::Tools;
use crate::outbox::file::OutboxError;
use crate::outbox::{Dispatcher, Line, MAX_ATTEMPTS, Mail, file};
use crate::testing::changes;

fn crew() -> Crew {
    Crew::new(AgentStatus::Completed)
}

fn queue(crew: &Crew, to: &str, text: &str) {
    let mut mail = crew.tools.mail.lock();
    mail.outbox.queue(&ThreadId::from(to), Line::new(text));
}

/// A line for a coordinator that failed as often as it is tried.
fn give_up(crew: &Crew, to: &str, text: &str) {
    queue(crew, to, text);
    crew.fail(MAX_ATTEMPTS as usize);
    for _ in 0..MAX_ATTEMPTS {
        crew.post.flush();
        crew.wait(mins(5));
    }
    assert!(crew.outbox().dead().any(|b| b.thread == to.into()));
}

fn tries(crew: &Crew) -> usize {
    crew.hands.take().len()
}

// CoordinatorOutboxTests

#[test]
fn a_failed_send_is_tried_again_later_with_what_is_new() {
    let crew = crew();
    queue(&crew, "minion", "TRL-1: PR #7 merged.");
    crew.fail(1);
    crew.post.flush();
    crew.post.flush();
    assert_eq!(tries(&crew), 1, "it waits first");
    queue(&crew, "minion", "TRL-2: the agent finished.");
    crew.wait(Span::seconds(30));
    let (_, text) = crew.one();
    assert!(text.starts_with("[Clawban]"), "{text}");
    for part in ["(retried)", "PR #7 merged", "the agent finished"] {
        assert!(text.contains(part), "{part}: {text}");
    }
    assert!(crew.triage().owed(crew.board).is_empty());
    crew.wait(Span::hours(1));
    assert!(crew.told().is_empty());
}

#[test]
fn what_waits_and_what_was_given_up_on_survive_a_restart() {
    let crew = crew();
    let path = file::path(&crew.root());
    crew.post.save();
    assert!(!path.exists(), "nothing queued, nothing written");
    give_up(&crew, "captain", "TRL-9: checks failed.");
    queue(&crew, "minion", "TRL-1: PR #7 merged.");
    crew.fail(1);
    crew.post.flush();
    crew.post.save();

    let mail = Arc::new(Mail::new(crew.engine.now()));
    let tools = Tools::new(
        crew.engine.clone(),
        crew.tools.out.clone(),
        mail,
        crew.eyes.clone(),
    );
    let again = Dispatcher::new(tools.clone(), path.clone());
    let owed = crate::notify::inbox::Triage::new(tools).owed(crew.board);
    assert!(matches!(owed[0].kind, ObligationKind::DeadLetter { .. }));
    crew.hands.take_sent();
    crew.wait(mins(10));
    again.tick();
    let sent = crew.hands.take_sent();
    assert_eq!((sent.len(), sent[0].0.as_str()), (1, "minion"));
    assert!(sent[0].1.contains("(retried)") && sent[0].1.contains("PR #7 merged"));
    let saved = file::load(&path).unwrap();
    assert_eq!((saved.live().count(), saved.dead().count()), (0, 1));
}

#[test]
fn lines_wait_a_moment_for_others_and_the_file_follows() {
    let crew = crew();
    let path = file::path(&crew.root());
    queue(&crew, "minion", "one");
    crew.post.tick();
    assert_eq!(file::load(&path).unwrap(), crew.outbox());
    crew.wait(Span::seconds(4));
    queue(&crew, "minion", "two");
    crew.post.tick();
    assert_eq!(tries(&crew), 0);
    crew.wait(Span::seconds(1));
    crew.post.tick();
    let sent = crew.hands.take_sent();
    assert_eq!(sent.len(), 1);
    assert!(sent[0].1.contains("one") && sent[0].1.contains("two"));
    assert!(file::load(&path).unwrap().is_empty());
    assert!(crew.post.trouble().is_none());
}

#[test]
fn an_outbox_that_cannot_be_saved_says_so_until_it_is() {
    let crew = crew();
    let path = crew.root().path().join("taken");
    std::fs::create_dir_all(path.join("child")).unwrap();
    let post = Dispatcher::new(crew.tools.clone(), path.clone());
    queue(&crew, "minion", "one");
    post.save();
    assert!(post.trouble().is_some());
    std::fs::remove_dir_all(&path).unwrap();
    post.save();
    assert!(post.trouble().is_none());
    assert_eq!(file::load(&path).unwrap(), crew.outbox());
}

#[test]
fn a_broken_outbox_file_is_left_alone_until_the_user_corrects_it() {
    let crew = crew();
    let path = file::path(&crew.root());
    queue(&crew, "minion", "from before");
    crew.post.save();
    let good = std::fs::read(&path).unwrap();
    let broken = [&good[..good.len() - 1], b",}"].concat();
    std::fs::write(&path, &broken).unwrap();

    let mail = Arc::new(Mail::new(crew.engine.now()));
    let tools = Tools {
        mail: Arc::clone(&mail),
        ..crew.tools.clone()
    };
    let again = Dispatcher::new(tools, path.clone());
    let is_malformed = || matches!(&*again.trouble().unwrap(), OutboxError::Malformed { .. });
    assert!(is_malformed(), "said at once");
    mail.lock()
        .outbox
        .queue(&"minion".into(), Line::new("from now"));
    again.save();
    again.tick();
    assert!(is_malformed());
    assert_eq!(std::fs::read(&path).unwrap(), broken);

    std::fs::write(&path, &good).unwrap();
    again.save();
    assert!(again.trouble().is_none());
    crew.hands.take_sent();
    again.flush();
    let sent = crew.hands.take_sent();
    let [(_, text)] = &sent[..] else {
        panic!("{sent:?}")
    };
    let (before, now) = (text.find("from before"), text.find("from now"));
    assert!(before.unwrap() < now.unwrap(), "{text}");
}

#[test]
fn a_file_that_breaks_while_clawban_runs_is_not_replaced() {
    let crew = crew();
    let path = file::path(&crew.root());
    queue(&crew, "minion", "one");
    crew.post.save();
    std::fs::write(&path, "oops").unwrap();
    queue(&crew, "minion", "two");
    crew.post.save();
    assert!(crew.post.trouble().is_some());
    assert_eq!(std::fs::read(&path).unwrap(), b"oops");
    std::fs::remove_file(&path).unwrap();
    crew.post.save();
    assert!(crew.post.trouble().is_none());
    assert_eq!(file::load(&path).unwrap(), crew.outbox());
}

#[test]
fn five_failures_give_up_until_the_user_tries_again() {
    let crew = crew();
    give_up(&crew, "minion", "TRL-1: PR #7 merged.");
    assert_eq!(tries(&crew), 5);
    crew.wait(Span::hours(1));
    assert!(crew.told().is_empty() && tries(&crew) == 0);

    let triage = crew.triage();
    let owed = triage.owed(crew.board);
    assert_eq!(owed.len(), 1);
    assert_eq!(owed[0].title, "1 event never reached the minion");
    assert_eq!(owed[0].detail, "Failed 5 sends: T3 is down");
    assert_eq!(crew.post.retry_dead(crew.board), 1);
    let sent = crew.hands.take_sent();
    assert!(sent[0].1.contains("PR #7 merged"));
    assert!(crew.outbox().is_empty() && triage.owed(crew.board).is_empty());
    assert_eq!(crew.post.retry_dead(crew.board), 0);
}

#[test]
fn a_second_try_that_fails_waits_like_the_first() {
    let crew = crew();
    give_up(&crew, "captain", "TRL-3 needs input.");
    crew.fail(1);
    assert_eq!(crew.post.retry_dead(crew.board), 1);
    assert_eq!(crew.outbox().dead().count(), 0);
    crew.wait(Span::seconds(30));
    assert_eq!(crew.told().len(), 1);
}

#[test]
fn completing_a_board_drops_what_waited_for_its_coordinators() {
    let crew = crew();
    let other = crew.project("Other");
    crew.set_captain(other, "elsewhere");
    give_up(&crew, "minion", "x");
    give_up(&crew, "elsewhere", "y");
    crew.monitor.complete_board(crew.board).unwrap();
    let left: Vec<_> = crew.outbox().threads().into_iter().collect();
    assert_eq!(left, ["elsewhere".into()]);
}

#[test]
fn while_t3_is_away_nothing_is_tried_or_given_up() {
    let crew = crew();
    crew.eyes.connected(false);
    queue(&crew, "minion", "TRL-1: PR #7 merged.");
    for _ in 0..12 {
        assert!(crew.told().is_empty());
        crew.wait(mins(1));
    }
    assert_eq!((tries(&crew), crew.outbox().dead().count()), (0, 0));
    crew.eyes.connected(true);
    let (_, text) = crew.one();
    assert!(!text.contains("(retried)"), "{text}");
}

#[test]
fn a_replaced_coordinators_mail_is_dropped() {
    let crew = crew();
    give_up(&crew, "captain", "x");
    queue(&crew, "minion", "TRL-1: PR #7 merged.");
    crew.fail(1);
    crew.post.flush();
    tries(&crew);
    crew.set_minion(crew.board, "minion-2");
    crew.set_captain(crew.board, "captain-2");
    crew.wait(Span::hours(1));
    assert!(crew.told().is_empty() && tries(&crew) == 0);
    assert!(crew.outbox().is_empty());
    assert!(crew.triage().owed(crew.board).is_empty());
}

#[test]
fn a_send_that_fails_after_its_board_was_completed_brings_nothing_back() {
    let crew = crew();
    queue(&crew, "minion", "TRL-1: PR #7 merged.");
    let mut mail = crew.tools.mail.lock();
    let new_id = || clawban_domain::ids::BatchId::from_bytes([1; 16]);
    let batch = mail.outbox.take_due(crew.engine.now(), new_id).remove(0);
    drop(mail);
    crew.monitor.complete_board(crew.board).unwrap();
    crew.tools
        .mail
        .lock()
        .outbox
        .failed(batch.id, "down", crew.engine.now());
    assert!(crew.outbox().is_empty());
}

#[test]
fn what_a_board_owes_is_announced_when_it_changes() {
    let crew = crew();
    let triage = crew.triage();
    triage.refresh_owed();
    crew.heard();
    give_up(&crew, "minion", "x");
    let told = || changes(&crew.heard()).contains(&Change::InboxChanged(crew.board));
    crew.heard();
    triage.refresh_owed();
    assert!(told());
    triage.refresh_owed();
    assert!(!told(), "nothing changed");
    crew.post.retry_dead(crew.board);
    triage.refresh_owed();
    assert!(told());
}

#[test]
fn a_dry_run_sends_nothing_and_keeps_nothing_back() {
    let crew = crew();
    let out = crate::outbound::Outbound::dry_run(crew.engine.ports().clock.clone());
    let mail = Arc::clone(&crew.tools.mail);
    let tools = Tools::new(crew.engine.clone(), out.clone(), mail, crew.eyes.clone());
    let post = Dispatcher::new(tools, file::path(&crew.root()));
    queue(&crew, "minion", "one");
    post.flush();
    assert!(crew.outbox().is_empty() && tries(&crew) == 0);
    assert_eq!(out.entries().len(), 1);
}

#[test]
fn each_coordinator_gets_one_message_of_its_own() {
    let crew = crew();
    for (to, text) in [("minion", "one"), ("captain", "two"), ("minion", "three")] {
        queue(&crew, to, text);
    }
    let mut told = crew.told();
    told.sort();
    let [(captain, two), (minion, both)] = &told[..] else {
        panic!("{told:?}")
    };
    assert_eq!((captain.as_str(), minion.as_str()), ("captain", "minion"));
    assert!(two.contains("two") && !two.contains("one"));
    assert!(both.contains("one") && both.contains("three"));
}
