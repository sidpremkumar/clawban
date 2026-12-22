//! What waits for coordinators, shared by the monitor and whoever puts a new session in the place of an old one.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use clawban_domain::ids::ThreadId;
use clawban_domain::time::{Span, Timestamp};

use super::Outbox;

/// After this long, a question to an agent is no longer waited on.
pub const REPLY_WAIT: Span = Span::hours(12);

#[derive(Clone, Debug, PartialEq, Eq)]
struct Asked {
    by: ThreadId,
    at: Timestamp,
}

/// Coordinators that asked a card's agent something while the board's events go to another thread. Each is told once,
/// when the run that follows ends.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Replies(HashMap<ThreadId, Asked>);

impl Replies {
    /// `by` asked the agent something. When it is the one that hears of the agent anyway, there is nothing to wait for.
    pub fn asked(
        &mut self,
        agent: &ThreadId,
        by: &ThreadId,
        hears: Option<&ThreadId>,
        at: Timestamp,
    ) {
        if hears.is_some_and(|hears| hears != by) {
            let by = by.clone();
            self.0.insert(agent.clone(), Asked { by, at });
        }
    }

    /// Who waits on the agent.
    pub fn asker(&self, agent: &ThreadId) -> Option<&ThreadId> {
        self.0.get(agent).map(|asked| &asked.by)
    }

    /// The agent's run ended: who to tell besides `hears`, who gets the events.
    pub fn take(&mut self, agent: &ThreadId, hears: &ThreadId, now: Timestamp) -> Option<ThreadId> {
        let asked = self.0.remove(agent)?;
        (now.since(asked.at) < REPLY_WAIT && asked.by != *hears).then_some(asked.by)
    }

    fn move_thread(&mut self, old: &ThreadId, new: &ThreadId) {
        for asked in self.0.values_mut().filter(|asked| asked.by == *old) {
            asked.by = new.clone();
        }
    }
}

/// The outbox, and who waits on an answer.
#[derive(Debug, Default)]
pub struct MailState {
    pub outbox: Outbox,
    pub replies: Replies,
}

impl MailState {
    /// `new` has taken the place of `old`, and gets what was on its way.
    pub fn move_thread(&mut self, old: &ThreadId, new: &ThreadId) {
        self.outbox.move_thread(old, new);
        self.replies.move_thread(old, new);
    }
}

/// [`MailState`] behind a lock. Whoever looks up a coordinator to write to it holds the lock meanwhile, so nothing is
/// put down for a thread that is being replaced.
#[derive(Debug, Default)]
pub struct Mail(Mutex<MailState>);

impl Mail {
    pub fn new(outbox: Outbox) -> Self {
        let replies = Replies::default();
        Self(Mutex::new(MailState { outbox, replies }))
    }

    pub fn lock(&self) -> MutexGuard<'_, MailState> {
        // Every change is made in one call, so one that panicked left nothing half done.
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
