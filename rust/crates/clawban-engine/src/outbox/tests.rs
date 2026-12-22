use std::os::unix::fs::PermissionsExt;

use clawban_domain::coordinator::report::CardEvent;
use clawban_domain::pr::PrState;
use clawban_domain::pr::events::EventLog;
use proptest::prelude::*;

use super::file::OutboxError;
use super::*;
use crate::testing::{T0, pr};

/// An outbox that makes its own ids.
#[derive(Default)]
struct Box {
    outbox: Outbox,
    made: u8,
}

fn id(n: u8) -> BatchId {
    BatchId::from_bytes([n; 16])
}

fn secs(n: i64) -> Timestamp {
    T0 + Span::seconds(n)
}

fn thread(name: &str) -> ThreadId {
    ThreadId::from(name)
}

fn texts(batch: &Batch) -> Vec<&str> {
    batch.lines.iter().map(|l| &*l.text).collect()
}

impl Box {
    fn queue(&mut self, to: &str, text: &str) {
        self.outbox.queue(&thread(to), Line::new(text));
    }

    fn take(&mut self, now: Timestamp) -> Vec<Batch> {
        let made = &mut self.made;
        self.outbox.take_due(now, || {
            *made += 1;
            id(*made)
        })
    }

    /// Takes the only batch that is due.
    #[track_caller]
    fn one(&mut self, now: Timestamp) -> Batch {
        let [batch] = self.take(now).try_into().unwrap();
        batch
    }

    /// Fails every attempt. When the last one was.
    #[track_caller]
    fn kill(&mut self, to: &str, text: &str, mut now: Timestamp) -> Timestamp {
        self.queue(to, text);
        loop {
            let batch = self.one(now);
            match self.outbox.failed(batch.id, "down", now) {
                Failure::Retry(at) => now = at,
                Failure::DeadLettered => return now,
                Failure::Gone => panic!("the batch is gone"),
            }
        }
    }

    fn dead(&self) -> Vec<(&str, Vec<&str>)> {
        let dead = self.outbox.dead();
        dead.map(|b| (b.thread.as_str(), texts(b))).collect()
    }
}

/// Two entries of an event log.
fn events() -> [EventId; 2] {
    let mut log = EventLog::new(T0);
    [1, 2].map(|n| {
        let merged = CardEvent::PrMerged(pr(n, PrState::Merged));
        log.add_card_event(T0, thread("mate"), &merged).unwrap()
    })
}

// CoordinatorOutboxTests
#[test]
fn it_comes_back_from_disk_as_it_was_in_a_file_only_the_user_can_read() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("outbox.json");
    let mut b = Box::default();
    b.kill("mate", "lost", T0);
    b.queue("mate", "waiting");
    let waiting = b.one(T0);
    b.outbox.failed(waiting.id, "down", T0);
    b.queue("mate", "fresh");
    let card = CardId::from_bytes([9; 16]);
    b.outbox
        .queue(&thread("minion"), Line::about(card, "going"));
    let going = b.one(secs(1));
    assert_eq!(going.thread, thread("minion"));

    file::save(&b.outbox, &path, secs(1)).unwrap();
    let mode = std::fs::metadata(&path).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
    let loaded = file::load(&path).unwrap();
    assert_eq!(loaded.pending[&thread("mate")], [Line::new("fresh")]);
    let find = |id| loaded.batches.iter().find(|b| b.id == id).unwrap();
    let kept = find(waiting.id);
    assert_eq!(kept.stage, Stage::Waiting(secs(30)));
    assert_eq!((kept.attempts, kept.failed_sends), (1, 1));
    // What was being sent goes out at once, marked as possibly received, and hasn't lost an attempt.
    let interrupted = find(going.id);
    assert_eq!(interrupted.stage, Stage::Waiting(secs(1)));
    assert_eq!((interrupted.attempts, interrupted.failed_sends), (0, 1));
    assert_eq!(interrupted.lines, [Line::about(card, "going")]);
    assert!(interrupted.message().starts_with(RETRIED_NOTE));
    assert_eq!(loaded.dead().map(texts).collect::<Vec<_>>(), [["lost"]]);

    file::save(&Outbox::default(), &path, T0).unwrap();
    assert!(file::load(&path).unwrap().is_empty());
    let left: Vec<_> = std::fs::read_dir(dir.path()).unwrap().collect();
    assert_eq!(left.len(), 1, "no temporary file stays behind");
    assert!(
        file::load(&dir.path().join("none.json"))
            .unwrap()
            .is_empty()
    );
}

#[test]
fn a_file_that_cannot_be_read_is_an_error_and_never_replaced() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("outbox.json");
    let mut b = Box::default();
    b.queue("mate", "new");
    let refused = || {
        let read = file::load(&path).unwrap_err();
        let write = file::save(&b.outbox, &path, T0).unwrap_err();
        assert_eq!(read.to_string(), write.to_string());
        assert!(!format!("{read} {read:?}").contains("secret"), "{read:?}");
        read
    };
    for broken in [
        &b""[..],
        b"not json",
        b"{}",
        b"[]",
        b"{\"later\": 1}",
        b"{\"version\":2,\"pending\":{\"mate\":\"secret\"},\"batches\":[]}",
        b"{\"version\":2,\"pending\":{\"mate\":[{\"text\":\"secret\"}]",
        b"{\"version\":2,\"pending\":{\"mate\":[{\"text\":\"\xff\"}]},\"batches\":[]}",
    ] {
        std::fs::write(&path, broken).unwrap();
        assert!(matches!(refused(), OutboxError::Malformed { .. }));
        assert_eq!(std::fs::read(&path).unwrap(), broken);
    }
    let newer = b"{\"version\":3,\"pending\":{},\"batches\":[]}";
    std::fs::write(&path, newer).unwrap();
    assert!(matches!(
        refused(),
        OutboxError::OtherVersion { version: 3, .. }
    ));
    assert_eq!(std::fs::read(&path).unwrap(), newer);

    let elsewhere = dir.path().join("elsewhere");
    std::fs::rename(&path, &elsewhere).unwrap();
    std::os::unix::fs::symlink(&elsewhere, &path).unwrap();
    assert!(matches!(refused(), OutboxError::Read(_)));
    assert_eq!(std::fs::read(&elsewhere).unwrap(), newer);
    std::fs::remove_file(&path).unwrap();
    file::save(&b.outbox, &path, T0).unwrap();
    assert_eq!(file::load(&path).unwrap(), b.outbox);
}

#[test]
fn the_swift_apps_outbox_is_read() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("outbox.json");
    let (a, b) = (id(1), id(2));
    let card = CardId::from_bytes([9; 16]);
    let saved = format!(
        r#"{{"pending":{{"mate":{{"lines":["x","y"],"lineCardIDs":["{card}"],"prEventIDs":[]}}}},
        "retrying":[{{"id":"{a}","threadID":"mate","lines":["w"],"prEventIDs":["{b}"],"attempts":2,"failedSends":3,"deferrals":1,"nextAttemptAt":10.5}}],
        "deadLetters":[{{"id":"{b}","threadID":"minion","lines":["d"],"prEventIDs":[],"attempts":5,"failedSends":5,"deferrals":0,"firstFailedAt":0,"lastError":"down"}}]}}"#
    );
    std::fs::write(&path, saved).unwrap();
    let outbox = file::load(&path).unwrap();
    let pending = &outbox.pending[&thread("mate")];
    assert_eq!(*pending, [Line::about(card, "x"), Line::new("y")]);
    let start = 978_307_200;
    let [waiting, dead] = &outbox.batches[..] else {
        panic!("{outbox:?}")
    };
    let at = Timestamp::from_unix_millis(start * 1000 + 10_500);
    assert_eq!(waiting.stage, Stage::Waiting(at));
    assert_eq!((waiting.attempts, waiting.failed_sends), (2, 3));
    assert_eq!(dead.stage, Stage::Dead);
    assert_eq!(dead.first_failed_at, Some(Timestamp::from_unix(start)));
}

// CoordinatorOutboxTests
#[test]
fn the_wait_doubles_and_never_passes_five_minutes() {
    let waits: Vec<_> = (1..=5).map(|n| retry_delay(n).as_seconds()).collect();
    assert_eq!(waits, [30, 60, 120, 240, 300]);
    assert_eq!(retry_delay(40), Span::minutes(5));
    assert_eq!(MAX_ATTEMPTS, 5);
}

// CoordinatorOutboxTests
#[test]
fn a_threads_lines_go_together_and_a_send_that_works_empties_the_outbox() {
    let mut b = Box::default();
    for (to, text) in [("mate", "a"), ("mate", "b"), ("mate", "c"), ("minion", "x")] {
        b.queue(to, text);
    }
    let due = b.take(T0);
    assert_eq!(
        due.iter().map(texts).collect::<Vec<_>>(),
        [vec!["a", "b", "c"], vec!["x"]]
    );
    assert!(
        b.outbox.has_live(&thread("mate")),
        "being sent still counts"
    );
    assert_eq!(b.take(T0), [], "nothing is sent twice");
    for batch in due {
        assert!(b.outbox.succeeded(batch.id));
    }
    assert!(b.outbox.is_empty());
}

// CoordinatorOutboxTests
#[test]
fn a_failed_send_waits_then_goes_again_with_new_lines_behind_it() {
    let mut b = Box::default();
    b.queue("mate", "first");
    let batch = b.one(T0);
    assert!(!batch.message().contains("(retried)"));
    let failed = b.outbox.failed(batch.id, "down", T0);
    assert_eq!(failed, Failure::Retry(secs(30)));
    assert_eq!(b.outbox.next_retry(), Some(secs(30)));

    b.queue("mate", "second");
    b.queue("minion", "other");
    let early = b.one(secs(29));
    assert_eq!(
        early.thread,
        thread("minion"),
        "the mate's new line waits behind"
    );

    let again = b.one(secs(30));
    assert_eq!(again.id, batch.id);
    assert_eq!(texts(&again), ["first", "second"]);
    assert!(
        again
            .message()
            .starts_with(&format!("{RETRIED_NOTE}\nfirst\nsecond\n"))
    );
    let failed = b.outbox.failed(again.id, "down", secs(30));
    assert_eq!(failed, Failure::Retry(secs(90)));
}

// CoordinatorOutboxTests
#[test]
fn the_fifth_failure_makes_a_dead_letter() {
    let mut b = Box::default();
    let last = b.kill("minion", "PR #7 merged", T0);
    assert_eq!(last, secs(30 + 60 + 120 + 240));
    assert_eq!(b.dead(), [("minion", vec!["PR #7 merged"])]);
    let letters = b.outbox.dead_letters();
    assert_eq!((letters[0].attempts, letters[0].events), (5, 1));
    assert_eq!(letters[0].last_error.as_deref(), Some("down"));
    assert_eq!(letters[0].first_failed_at, Some(T0));
    assert_eq!(b.outbox.next_retry(), None);
    assert_eq!(b.take(last + Span::days(1)), [], "it isn't sent by itself");
    assert!(!b.outbox.has_live(&thread("minion")));
}

// CoordinatorOutboxTests
#[test]
fn dead_letters_go_again_ahead_of_newer_lines() {
    let mut b = Box::default();
    b.kill("minion", "old", T0);
    b.kill("minion", "older than new", secs(1000));
    b.kill("elsewhere", "not mine", T0);
    b.queue("minion", "new");
    let mine = [thread("minion"), thread("mate")].into();
    let now = secs(6000);
    assert_eq!(b.outbox.retry_dead(&mine, now), 2);
    assert_eq!(b.dead(), [("elsewhere", vec!["not mine"])]);
    let batch = b.one(now);
    assert_eq!(texts(&batch), ["old", "older than new", "new"]);
    assert_eq!(batch.attempts, 0, "all its attempts again");
    assert!(batch.message().starts_with(RETRIED_NOTE));
    b.outbox.succeeded(batch.id);
    assert_eq!(b.outbox.retry_dead(&mine, now), 0);
}

// CoordinatorOutboxTests
#[test]
fn dropping_a_thread_forgets_its_batches_and_says_which_events_were_in_them() {
    let [merged, later] = events();
    let mut b = Box::default();
    let line = |text: &str, event| Line {
        events: vec![event],
        ..Line::new(text)
    };
    let mate = thread("mate");
    b.outbox.queue(&mate, line("merged", merged));
    let batch = b.one(T0);
    b.outbox.failed(batch.id, "down", T0);
    b.outbox.queue(&mate, line("later", later));
    let sending = b.one(secs(30));
    let dropped = b.outbox.drop_thread(&mate);
    assert_eq!(dropped.events, [merged, later]);
    assert!(b.outbox.is_empty());
    // A send that ends after that changes nothing.
    assert_eq!(b.outbox.failed(sending.id, "late", T0), Failure::Gone);
    assert_eq!(b.outbox.deferred(sending.id, "late", T0), None);
    assert!(!b.outbox.succeeded(sending.id));
    assert!(b.outbox.is_empty());
}

// CoordinatorOutboxTests
#[test]
fn events_belong_to_their_own_lines() {
    let [first, second] = events();
    let mut b = Box::default();
    let line = |event| Line {
        events: vec![event],
        ..Line::new("PR merged")
    };
    b.outbox.queue(&thread("minion"), line(first));
    let sent = b.one(T0);
    // Queued during the send, so not that batch's.
    b.outbox.queue(&thread("minion"), line(second));
    assert_eq!(sent.events(), [first]);
    b.outbox.succeeded(sent.id);
    assert_eq!(b.one(T0).events(), [second]);
}

// CoordinatorOutboxTests
#[test]
fn a_batch_held_back_keeps_its_attempts() {
    let mut b = Box::default();
    b.queue("captain", "PR #7 merged");
    let mut now = T0;
    for _ in 0..40 {
        let batch = b.one(now);
        let at = b
            .outbox
            .deferred(batch.id, "The pane is busy", now)
            .unwrap();
        assert_eq!(at, now + DEFER_DELAY);
        now = at;
    }
    let batch = b.one(now);
    assert_eq!((batch.attempts, batch.deferrals), (0, 40));
    assert!(!batch.message().contains("(retried)"), "it was never sent");
    let failed = b.outbox.failed(batch.id, "down", now);
    assert_eq!(failed, Failure::Retry(now + Span::seconds(30)));
}

// CoordinatorOutboxTests
#[test]
fn a_new_thread_takes_over_what_waits_for_the_old_one() {
    let mut b = Box::default();
    b.kill("old", "dead", T0);
    b.queue("old", "old-1");
    let batch = b.one(T0);
    b.outbox.failed(batch.id, "down", T0);
    b.queue("old", "old-2");
    b.queue("new", "new-1");
    b.outbox.move_thread(&thread("old"), &thread("new"));
    assert_eq!(b.outbox.threads(), [thread("new")].into());
    assert_eq!(b.dead(), [("new", vec!["dead"])]);
    let moved = b.one(secs(30));
    assert_eq!(texts(&moved), ["old-1", "old-2", "new-1"]);
    assert_eq!(moved.failed_sends, 1);
}

// CoordinatorOutboxTests
#[test]
fn only_the_newest_hundred_dead_letters_are_kept() {
    let mut b = Box::default();
    for n in 0..MAX_DEAD_LETTERS + 25 {
        b.kill(&format!("mate-{n}"), &format!("line-{n}"), T0);
        b.made = 0;
    }
    let dead = b.dead();
    assert_eq!(dead.len(), MAX_DEAD_LETTERS);
    assert_eq!(dead[0].1, ["line-25"]);
    assert_eq!(dead.last().unwrap().1, ["line-124"]);
}

#[test]
fn a_card_that_goes_hands_off_takes_back_only_its_own_lines() {
    let [ours, theirs] = [CardId::from_bytes([1; 16]), CardId::from_bytes([2; 16])];
    let [event, other] = events();
    let mut b = Box::default();
    let mate = thread("mate");
    let line = |card, event| Line {
        events: vec![event],
        ..Line::about(card, "x")
    };
    b.outbox.queue(&mate, line(ours, event));
    b.outbox.queue(&mate, line(theirs, other));
    let waiting = b.one(T0);
    b.outbox.failed(waiting.id, "down", T0);
    b.outbox.queue(&mate, Line::about(ours, "newer"));
    b.outbox
        .queue(&thread("minion"), Line::about(ours, "alone"));
    let dropped = b.outbox.drop_card(ours);
    assert_eq!(
        dropped,
        Dropped {
            lines: 3,
            events: vec![event]
        }
    );
    let left = b.one(secs(30));
    assert_eq!(left.lines, [line(theirs, other)]);
    assert!(!b.outbox.has_live(&thread("minion")));
}

#[derive(Clone, Debug)]
enum Step {
    Queue(u8),
    Take,
    Succeed(usize),
    Fail(usize),
    Defer(usize),
    Revive(u8),
    Wait(i64),
}

proptest! {
    /// Whatever happens, each thread's lines arrive in order, and each is somewhere until it arrives.
    #[test]
    fn no_line_is_lost_or_overtaken(steps in proptest::collection::vec(prop_oneof![
        3 => (0..2_u8).prop_map(Step::Queue),
        3 => Just(Step::Take),
        2 => any::<usize>().prop_map(Step::Succeed),
        2 => any::<usize>().prop_map(Step::Fail),
        1 => any::<usize>().prop_map(Step::Defer),
        1 => (0..2_u8).prop_map(Step::Revive),
        2 => (1..400_i64).prop_map(Step::Wait),
    ], 0..80)) {
        let mut b = Box::default();
        let (mut now, mut queued, mut arrived) = (T0, 0_usize, Vec::<String>::new());
        let mut sending: Vec<Batch> = Vec::new();
        let name = |n: u8| format!("t{n}");
        for step in steps {
            match step {
                Step::Queue(to) => {
                    b.queue(&name(to), &format!("{queued:04}"));
                    queued += 1;
                }
                Step::Take => sending.extend(b.take(now)),
                Step::Wait(s) => now = now + Span::seconds(s),
                Step::Revive(of) => {
                    b.outbox.retry_dead(&[thread(&name(of))].into(), now);
                }
                Step::Succeed(i) | Step::Fail(i) | Step::Defer(i) if !sending.is_empty() => {
                    let batch = sending.remove(i % sending.len());
                    match step {
                        Step::Succeed(_) => {
                            b.outbox.succeeded(batch.id);
                            arrived.extend(batch.lines.iter().map(|l| l.text.clone()));
                            prop_assert!(batch.lines.is_sorted_by_key(|l| &l.text));
                        }
                        Step::Fail(_) => {
                            b.outbox.failed(batch.id, "down", now);
                        }
                        _ => {
                            b.outbox.deferred(batch.id, "busy", now);
                        }
                    }
                }
                Step::Succeed(_) | Step::Fail(_) | Step::Defer(_) => {}
            }
            let one_each: BTreeSet<_> = sending.iter().map(|s| &s.thread).collect();
            prop_assert_eq!(one_each.len(), sending.len());
        }
        let waiting = b.outbox.pending.values().flatten();
        let kept = b.outbox.batches.iter().flat_map(|b| &b.lines).chain(waiting);
        prop_assert_eq!(kept.count() + arrived.len(), queued);
    }
}
