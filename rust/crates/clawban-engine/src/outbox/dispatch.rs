//! Sends what is in the outbox, and keeps the outbox on disk.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use clawban_domain::card::automation::{AutomationAction, hands_off_line};
use clawban_domain::coordinator::CoordinatorThread;
use clawban_domain::ids::{BatchId, BoardId, CardId};
use clawban_domain::pr::events::Outcome;
use clawban_domain::time::{Span, Timestamp};

use super::file::{self, OutboxError};
use super::{Batch, Failure, MailState, Outbox};
use crate::events::Errand;
use crate::notify::{Sent, Tools, coordinator_in, coordinators_on};
use crate::query::View;

/// How long new lines wait for others to go with them.
pub const BATCH_DELAY: Span = Span::seconds(5);

struct Desk {
    /// What the file says. `None` until it could be read: until then it isn't written either.
    saved: Option<Outbox>,
    /// Since when lines wait that no send was tried for.
    waiting_since: Option<Timestamp>,
    trouble: Option<Arc<OutboxError>>,
}

/// Sends what is due. Its calls block for as long as a send takes, so they are made from a thread of its own.
pub struct Dispatcher {
    tools: Tools,
    path: PathBuf,
    desk: Mutex<Desk>,
}

impl Dispatcher {
    /// Takes in what the file at `path` holds from the last run. When it can't be read, [`Self::trouble`] says why, and
    /// the file is left alone.
    pub fn new(tools: Tools, path: PathBuf) -> Self {
        let post = Self {
            tools,
            path,
            desk: Mutex::new(Desk {
                saved: None,
                waiting_since: None,
                trouble: None,
            }),
        };
        {
            let mut desk = post.desk();
            desk.trouble = post.read(&mut desk).err().map(Arc::new);
        }
        post
    }

    fn read(&self, desk: &mut Desk) -> Result<(), OutboxError> {
        if desk.saved.is_none() {
            let saved = file::load(&self.path)?;
            self.tools.mail.lock().outbox.take_in_older(saved.clone());
            desk.saved = Some(saved);
        }
        Ok(())
    }

    fn desk(&self) -> MutexGuard<'_, Desk> {
        self.desk.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Sends what is due by now and saves what changed. Call it about once a second.
    pub fn tick(&self) {
        if self.is_due() {
            self.flush();
        }
        self.save();
    }

    fn is_due(&self) -> bool {
        let now = self.tools.engine.now();
        let (has_lines, retry) = {
            let mail = self.tools.mail.lock();
            (mail.outbox.has_pending(), mail.outbox.next_retry())
        };
        let mut desk = self.desk();
        let since = desk.waiting_since.unwrap_or(now);
        desk.waiting_since = has_lines.then_some(since);
        let is_batched = has_lines && now.since(since) >= BATCH_DELAY;
        is_batched || retry.is_some_and(|at| at <= now)
    }

    /// Sends everything that can go now, one message for each coordinator, all at once.
    pub fn flush(&self) {
        self.desk().waiting_since = None;
        let (batches, messages): (Vec<_>, Vec<_>) = self.take_due().into_iter().unzip();
        if batches.is_empty() {
            return;
        }
        let sent = self.tools.send_all(&messages);
        for (batch, sent) in batches.iter().zip(sent) {
            self.settle(batch, sent);
        }
    }

    fn take_due(&self) -> Vec<(Batch, (CoordinatorThread, String))> {
        let mut mail = self.tools.mail.lock();
        let (view, now) = (self.tools.engine.view(), self.tools.engine.now());
        drop_orphans(&mut mail, &view);
        let new_id = || BatchId::from_bytes(self.tools.engine.unique());
        let mut due = Vec::new();
        for mut batch in mail.outbox.take_due(now, new_id) {
            // Its card may have become hands-off since a line was put down.
            batch.lines.retain(|line| {
                let card = line.card.and_then(|id| view.card(id));
                AutomationAction::CoordinatorEvent.is_allowed_on(card)
            });
            let Some(to) = coordinator_in(&view, &batch.thread) else {
                continue;
            };
            if batch.lines.is_empty() {
                mail.outbox.succeeded(batch.id);
            } else if let Some(why) = self.tools.obstacle(to) {
                mail.outbox.deferred(batch.id, why, now);
            } else {
                mail.log.set(&batch.events(), Outcome::Sending);
                let message = batch.message();
                due.push((batch, (to.clone(), message)));
            }
        }
        due
    }

    /// Notes how a send went. A batch that was dropped meanwhile stays gone.
    fn settle(&self, batch: &Batch, sent: Sent) {
        let now = self.tools.engine.now();
        let mut mail = self.tools.mail.lock();
        let outbox = &mut mail.outbox;
        let outcome = match sent {
            Sent::Delivered => outbox.succeeded(batch.id).then_some(Outcome::Delivered),
            Sent::DryRun => outbox.succeeded(batch.id).then_some(Outcome::Dropped),
            Sent::NotNow(why) => {
                let again = outbox.deferred(batch.id, &why, now);
                again.map(|_| Outcome::Queued)
            }
            Sent::Failed(why) => {
                let failure = outbox.failed(batch.id, &why, now);
                (failure != Failure::Gone).then_some(Outcome::Failed)
            }
        };
        if let Some(outcome) = outcome {
            mail.log.set(&batch.events(), outcome);
        }
    }

    /// "Retry outbox": sends a board's dead letters again. How many there were.
    pub fn retry_dead(&self, board: BoardId) -> usize {
        let now = self.tools.engine.now();
        let view = self.tools.engine.view();
        let Some(board) = view.board(board) else {
            return 0;
        };
        let threads = coordinators_on(board, view.missions_on(board.id));
        let threads = threads.map(|c| c.thread_id.clone()).collect();
        let count = self.tools.mail.lock().outbox.retry_dead(&threads, now);
        if count > 0 {
            self.flush();
        }
        count
    }

    /// The user took a card from its coordinators, or gave it back: what waits to be told about it isn't any more.
    pub fn hands_off(&self, card: CardId, on: bool, watches: usize) {
        let dropped = if on {
            self.tools.mail.lock().drop_card(card)
        } else {
            0
        };
        let view = self.tools.engine.view();
        let card = view.card(card);
        let line = card.and_then(|card| {
            let board = &view.board(card.board_id)?.name;
            Some(hands_off_line(card, board, on, watches, dropped))
        });
        if let Some(line) = line {
            self.tools.engine.tell(Errand::LogMove(line));
        }
    }

    /// Writes the outbox to its file if it isn't what the file says. What fails is tried again with the next tick, so a
    /// broken file that the user corrects is taken in then.
    pub fn save(&self) {
        let mut desk = self.desk();
        desk.trouble = self.follow(&mut desk).err().map(Arc::new);
    }

    fn follow(&self, desk: &mut Desk) -> Result<(), OutboxError> {
        self.read(desk)?;
        let outbox = self.tools.mail.lock().outbox.clone();
        if desk.saved.as_ref() != Some(&outbox) {
            file::save(&outbox, &self.path, self.tools.engine.now())?;
            desk.saved = Some(outbox);
        }
        Ok(())
    }

    /// Why the outbox couldn't be read or saved, until it is. The app shows it.
    pub fn trouble(&self) -> Option<Arc<OutboxError>> {
        self.desk().trouble.clone()
    }
}

/// Forgets what waits for threads that coordinate nothing any more: nobody reads them for a board now, and no board
/// would show their dead letters.
fn drop_orphans(mail: &mut MailState, view: &View) {
    for thread in mail.outbox.threads() {
        if coordinator_in(view, &thread).is_none() {
            mail.drop_thread(&thread);
        }
    }
}
