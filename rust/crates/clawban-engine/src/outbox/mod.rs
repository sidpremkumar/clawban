//! Messages that wait until a coordinator can take them: the event lines for captains, minions and mission mates, put
//! together into one message per thread.
//!
//! A send that fails is tried again after a growing wait. After [`MAX_ATTEMPTS`] the batch is kept as a dead letter,
//! never thrown away, so the user can see it and send it again. [`Outbox`] has no clock and sends nothing: its caller
//! passes the time in and does the sending, which is what [`Dispatcher`] is for. `file` keeps it on disk, so quitting
//! loses nothing.

mod dispatch;
pub mod file;
mod mail;

pub use dispatch::{BATCH_DELAY, Dispatcher};
pub use mail::{Mail, MailState, REPLY_WAIT, Replies};

use std::collections::{BTreeMap, BTreeSet};

use clawban_domain::coordinator::obligations::DeadLetter;
use clawban_domain::coordinator::report;
use clawban_domain::ids::{BatchId, CardId, ThreadId};
use clawban_domain::pr::events::EventId;
use clawban_domain::time::{Span, Timestamp};
use serde::{Deserialize, Serialize};

/// How often a batch is sent before it becomes a dead letter.
pub const MAX_ATTEMPTS: u32 = 5;
/// The most dead letters kept; the oldest go first.
pub const MAX_DEAD_LETTERS: usize = 100;
/// The wait after the first failed send. It doubles after each further one, up to [`MAX_RETRY_DELAY`].
pub const FIRST_RETRY_DELAY: Span = Span::seconds(30);
pub const MAX_RETRY_DELAY: Span = Span::minutes(5);
/// The wait after a batch was held back without a send.
pub const DEFER_DELAY: Span = Span::seconds(60);
/// Heads a message that may have arrived before.
pub const RETRIED_NOTE: &str = "[Clawban] (retried) An earlier send of the lines below failed or timed out, so some may \
     have reached you already. Don't act on a line twice.";

/// The wait after the `attempts`th failed send.
pub fn retry_delay(attempts: u32) -> Span {
    let doublings = attempts.saturating_sub(1).min(16);
    let delay = FIRST_RETRY_DELAY.as_seconds() << doublings;
    Span::seconds(delay).min(MAX_RETRY_DELAY)
}

/// One event in words, and what it is about.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Line {
    pub text: String,
    /// The card it is about, so making the card hands-off can take it back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub card: Option<CardId>,
    /// Its entries in the log of pull request events. The log starts anew with each launch, so they aren't saved.
    #[serde(skip)]
    pub events: Vec<EventId>,
}

impl Line {
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            card: None,
            events: Vec::new(),
        }
    }

    pub fn about(card: CardId, text: impl Into<String>) -> Self {
        Self {
            card: Some(card),
            ..Self::new(text)
        }
    }
}

/// Where a batch stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Stage {
    /// It goes out again at this time.
    Waiting(Timestamp),
    Sending,
    /// Out of attempts. Only the user sends it again.
    Dead,
}

/// One message for one thread.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Batch {
    pub id: BatchId,
    #[serde(rename = "threadID")]
    pub thread: ThreadId,
    pub lines: Vec<Line>,
    pub stage: Stage,
    /// Failed sends since it was queued, or since the user sent a dead letter again.
    pub attempts: u32,
    /// Failed sends ever. Any means the thread may have the lines already: a send that timed out can still arrive.
    pub failed_sends: u32,
    /// How often it was held back because its thread couldn't take a message.
    pub deferrals: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_failed_at: Option<Timestamp>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_error: Option<String>,
}

impl Batch {
    fn new(id: BatchId, thread: ThreadId, lines: Vec<Line>, stage: Stage) -> Self {
        Self {
            id,
            thread,
            lines,
            stage,
            attempts: 0,
            failed_sends: 0,
            deferrals: 0,
            first_failed_at: None,
            last_error: None,
        }
    }

    /// The message its thread gets.
    pub fn message(&self) -> String {
        let lines: Vec<_> = self.lines.iter().map(|l| l.text.clone()).collect();
        let message = report::message(&lines);
        if self.failed_sends > 0 {
            format!("{RETRIED_NOTE}\n{message}")
        } else {
            message
        }
    }

    /// The pull request events its lines are about.
    pub fn events(&self) -> Vec<EventId> {
        events_of(&self.lines)
    }

    /// Takes in an older batch for the same thread, whose lines come first.
    fn take_in_older(&mut self, older: Self) {
        self.lines.splice(0..0, older.lines);
        self.failed_sends += older.failed_sends;
        self.deferrals += older.deferrals;
        self.first_failed_at = older.first_failed_at.or(self.first_failed_at);
    }
}

fn events_of(lines: &[Line]) -> Vec<EventId> {
    lines.iter().flat_map(|l| l.events.clone()).collect()
}

/// What a failed send did to its batch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    /// It goes out again at this time.
    Retry(Timestamp),
    DeadLettered,
    /// The batch was dropped while it was being sent.
    Gone,
}

/// What was taken out of the outbox unsent.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Dropped {
    pub lines: usize,
    pub events: Vec<EventId>,
}

/// Everything on its way to a coordinator.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Outbox {
    /// Lines that aren't in a batch yet, in the order they came.
    pending: BTreeMap<ThreadId, Vec<Line>>,
    /// Per thread at most one is waiting and one being sent. Both at once only when what waits is older: dead letters
    /// the user sent again, or a replaced thread's lines. In the order they reached their stage.
    batches: Vec<Batch>,
}

impl Outbox {
    pub fn is_empty(&self) -> bool {
        self.pending.is_empty() && self.batches.is_empty()
    }

    pub fn queue(&mut self, thread: &ThreadId, line: Line) {
        self.pending.entry(thread.clone()).or_default().push(line);
    }

    /// When [`Self::take_due`] next has something, going by the batches that wait. `None` when none does.
    pub fn next_retry(&self) -> Option<Timestamp> {
        let waiting = self.batches.iter().filter_map(|b| match b.stage {
            Stage::Waiting(at) => Some(at),
            Stage::Sending | Stage::Dead => None,
        });
        waiting.min()
    }

    /// Lines are waiting that were never sent.
    pub fn has_pending(&self) -> bool {
        !self.pending.is_empty()
    }

    /// Something for the thread is on its way. Dead letters don't count: nothing sends them until the user asks.
    pub fn has_live(&self, thread: &ThreadId) -> bool {
        let is_live = |b: &Batch| b.thread == *thread && b.stage != Stage::Dead;
        self.pending.contains_key(thread) || self.batches.iter().any(is_live)
    }

    /// Every thread there is something for.
    pub fn threads(&self) -> BTreeSet<ThreadId> {
        let batched = self.batches.iter().map(|b| b.thread.clone());
        self.pending.keys().cloned().chain(batched).collect()
    }

    /// The batches that aren't dead letters.
    pub fn live(&self) -> impl Iterator<Item = &Batch> {
        self.batches.iter().filter(|b| b.stage != Stage::Dead)
    }

    /// The dead letters, oldest first.
    pub fn dead(&self) -> impl Iterator<Item = &Batch> {
        self.batches.iter().filter(|b| b.stage == Stage::Dead)
    }

    /// The dead letters, as the board's obligations want them.
    pub fn dead_letters(&self) -> Vec<DeadLetter> {
        let letters = self.dead().map(|b| DeadLetter {
            id: b.id,
            thread_id: b.thread.clone(),
            events: b.lines.len(),
            attempts: b.attempts,
            last_error: b.last_error.clone(),
            first_failed_at: b.first_failed_at,
        });
        letters.collect()
    }

    /// The batches to send now, one per thread. New lines go with their thread's waiting batch once that is due, never
    /// ahead of it, so the thread reads its events in the order they happened.
    pub fn take_due(&mut self, now: Timestamp, mut new_id: impl FnMut() -> BatchId) -> Vec<Batch> {
        let mut busy = BTreeSet::new();
        for batch in &mut self.batches {
            match batch.stage {
                Stage::Waiting(at) if at > now => {
                    busy.insert(batch.thread.clone());
                }
                Stage::Sending => {
                    busy.insert(batch.thread.clone());
                }
                Stage::Waiting(_) | Stage::Dead => {}
            }
        }
        let mut due = Vec::new();
        for batch in &mut self.batches {
            if matches!(batch.stage, Stage::Waiting(_)) && !busy.contains(&batch.thread) {
                let fresh = self.pending.remove(&batch.thread);
                batch.lines.extend(fresh.unwrap_or_default());
                batch.stage = Stage::Sending;
                busy.insert(batch.thread.clone());
                due.push(batch.clone());
            }
        }
        let free: Vec<_> = self
            .pending
            .extract_if(.., |thread, _| !busy.contains(thread))
            .collect();
        for (thread, lines) in free {
            let batch = Batch::new(new_id(), thread, lines, Stage::Sending);
            self.batches.push(batch.clone());
            due.push(batch);
        }
        due
    }

    /// Takes the batch out if it is being sent.
    fn finish(&mut self, id: BatchId) -> Option<Batch> {
        let is_it = |b: &Batch| b.id == id && b.stage == Stage::Sending;
        let at = self.batches.iter().position(is_it)?;
        Some(self.batches.remove(at))
    }

    /// The batch arrived. False when it was dropped meanwhile.
    pub fn succeeded(&mut self, id: BatchId) -> bool {
        self.finish(id).is_some()
    }

    /// The send failed: the batch waits for its next attempt, or is a dead letter now.
    pub fn failed(&mut self, id: BatchId, error: &str, now: Timestamp) -> Failure {
        let Some(mut batch) = self.finish(id) else {
            return Failure::Gone;
        };
        batch.attempts += 1;
        batch.failed_sends += 1;
        batch.first_failed_at.get_or_insert(now);
        batch.last_error = Some(error.to_owned());
        if batch.attempts >= MAX_ATTEMPTS {
            batch.stage = Stage::Dead;
            self.batches.push(batch);
            self.trim_dead();
            return Failure::DeadLettered;
        }
        let at = now + retry_delay(batch.attempts);
        batch.stage = Stage::Waiting(at);
        self.wait_behind(batch);
        Failure::Retry(at)
    }

    /// The batch wasn't sent, because its thread can't take a message now: T3 is down, or a pane is busy. It waits
    /// without losing an attempt, so a busy thread never makes a dead letter. When it goes out; `None` if it was dropped.
    pub fn deferred(&mut self, id: BatchId, reason: &str, now: Timestamp) -> Option<Timestamp> {
        let mut batch = self.finish(id)?;
        let at = now + DEFER_DELAY;
        batch.deferrals += 1;
        batch.last_error = Some(reason.to_owned());
        batch.stage = Stage::Waiting(at);
        self.wait_behind(batch);
        Some(at)
    }

    /// Puts these threads' dead letters back in line, due now with all their attempts, ahead of newer lines. How many.
    pub fn retry_dead(&mut self, threads: &BTreeSet<ThreadId>, now: Timestamp) -> usize {
        let is_theirs = |b: &mut Batch| b.stage == Stage::Dead && threads.contains(&b.thread);
        let revived: Vec<_> = self.batches.extract_if(.., is_theirs).collect();
        let count = revived.len();
        // Newest first, since each goes ahead of what is there.
        for mut batch in revived.into_iter().rev() {
            batch.attempts = 0;
            batch.stage = Stage::Waiting(now);
            self.wait_ahead(batch);
        }
        count
    }

    /// Adds a batch that has to wait after a send. What waits for its thread already is older and goes ahead of it.
    fn wait_behind(&mut self, mut batch: Batch) {
        let is_waiting =
            |b: &Batch| b.thread == batch.thread && matches!(b.stage, Stage::Waiting(_));
        let older = self.batches.iter().position(is_waiting);
        if let Some(at) = older {
            batch.take_in_older(self.batches.remove(at));
        }
        self.batches.push(batch);
    }

    /// Adds a waiting batch that is older than any other waiting for its thread.
    fn wait_ahead(&mut self, older: Batch) {
        let is_waiting =
            |b: &&mut Batch| b.thread == older.thread && matches!(b.stage, Stage::Waiting(_));
        if let Some(waiting) = self.batches.iter_mut().find(is_waiting) {
            waiting.attempts = waiting.attempts.min(older.attempts);
            if let (Stage::Waiting(a), Stage::Waiting(b)) = (waiting.stage, older.stage) {
                waiting.stage = Stage::Waiting(a.min(b));
            }
            waiting.take_in_older(older);
        } else {
            self.batches.push(older);
        }
    }

    /// Forgets everything for a thread: its board is completed, or it was settled or replaced.
    pub fn drop_thread(&mut self, thread: &ThreadId) -> Dropped {
        let batches = self.batches.extract_if(.., |b| b.thread == *thread);
        let mut lines: Vec<_> = batches.flat_map(|b| b.lines).collect();
        lines.extend(self.pending.remove(thread).unwrap_or_default());
        Dropped {
            lines: lines.len(),
            events: events_of(&lines),
        }
    }

    /// Takes back the lines about a card that haven't been sent, and leaves the others. Dead letters stay.
    pub fn drop_card(&mut self, card: CardId) -> Dropped {
        let mut gone = Vec::new();
        let mut take = |lines: &mut Vec<Line>| {
            gone.extend(lines.extract_if(.., |line| line.card == Some(card)));
            lines.is_empty()
        };
        self.pending.retain(|_, lines| !take(lines));
        self.batches
            .retain_mut(|b| !(matches!(b.stage, Stage::Waiting(_)) && take(&mut b.lines)));
        Dropped {
            lines: gone.len(),
            events: events_of(&gone),
        }
    }

    /// A coordinator went on in a new thread: what waits for the old one is for that now, ahead of what is there. A
    /// batch being sent is left to arrive at the old one.
    pub fn move_thread(&mut self, old: &ThreadId, new: &ThreadId) {
        if old == new {
            return;
        }
        if let Some(lines) = self.pending.remove(old) {
            let there = self.pending.entry(new.clone()).or_default();
            there.splice(0..0, lines);
        }
        let is_waiting = |b: &mut Batch| b.thread == *old && matches!(b.stage, Stage::Waiting(_));
        let waiting: Vec<_> = self.batches.extract_if(.., is_waiting).collect();
        for mut batch in waiting.into_iter().rev() {
            batch.thread = new.clone();
            self.wait_ahead(batch);
        }
        let dead = self.batches.iter_mut().filter(|b| b.stage == Stage::Dead);
        for batch in dead.filter(|b| b.thread == *old) {
            batch.thread = new.clone();
        }
    }

    /// Puts what an earlier run left ahead of what is here.
    fn take_in_older(&mut self, mut older: Self) {
        for (thread, lines) in std::mem::take(&mut self.pending) {
            older.pending.entry(thread).or_default().extend(lines);
        }
        for mut batch in std::mem::take(&mut self.batches) {
            let is_waiting = |b: &Batch| matches!(b.stage, Stage::Waiting(_));
            let waits_too =
                |b: &mut Batch| is_waiting(b) && is_waiting(&batch) && b.thread == batch.thread;
            let waiting = older.batches.extract_if(.., waits_too).next();
            if let Some(waiting) = waiting {
                batch.take_in_older(waiting);
            }
            older.batches.push(batch);
        }
        *self = older;
        self.trim_dead();
    }

    fn trim_dead(&mut self) {
        let mut extra = self.dead().count().saturating_sub(MAX_DEAD_LETTERS);
        self.batches.retain(|b| {
            let goes = extra > 0 && b.stage == Stage::Dead;
            extra -= usize::from(goes);
            !goes
        });
    }
}

#[cfg(test)]
mod tests;
