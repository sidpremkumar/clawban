//! The pull request events sent to boards' coordinators since Clawban started. Kept in memory, for the debug report:
//! "did the minion hear that #12 merged?"

use std::collections::{HashMap, VecDeque};

use clawban_domain::coordinator::report::{CardEvent, PrChange};
use clawban_domain::ids::ThreadId;
use clawban_domain::time::Timestamp;

/// Most events kept.
pub const LIMIT: usize = 300;

/// What made it an event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Via {
    /// A card's agent opened the pull request.
    Card,
    /// A coordinator watches it.
    Watch,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Queued,
    Sending,
    Delivered,
    Failed,
    Dropped,
}

impl Outcome {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Sending => "sending",
            Self::Delivered => "delivered",
            Self::Failed => "failed",
            Self::Dropped => "dropped",
        }
    }
}

/// Names one event, to set its outcome later.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct EventId(u64);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Event {
    pub id: EventId,
    pub at: Timestamp,
    pub thread: ThreadId,
    pub number: u64,
    /// "merged", "checks failing".
    pub what: String,
    pub via: Via,
    pub outcome: Outcome,
}

/// The latest [`LIMIT`] events.
#[derive(Clone, Debug)]
pub struct EventLog {
    started_at: Timestamp,
    next: u64,
    events: VecDeque<Event>,
}

impl EventLog {
    pub const fn new(started_at: Timestamp) -> Self {
        Self {
            started_at,
            next: 0,
            events: VecDeque::new(),
        }
    }

    /// Records an event on its way to `thread`.
    pub fn add(
        &mut self,
        at: Timestamp,
        thread: ThreadId,
        number: u64,
        what: impl Into<String>,
        via: Via,
    ) -> EventId {
        let id = EventId(self.next);
        self.next += 1;
        if self.events.len() == LIMIT {
            self.events.pop_front();
        }
        self.events.push_back(Event {
            id,
            at,
            thread,
            number,
            what: what.into(),
            via,
            outcome: Outcome::Queued,
        });
        id
    }

    /// Records a card's event when it is about a pull request.
    pub fn add_card_event(
        &mut self,
        at: Timestamp,
        thread: ThreadId,
        event: &CardEvent,
    ) -> Option<EventId> {
        let (number, what) = about_pr(event)?;
        Some(self.add(at, thread, number, what, Via::Card))
    }

    /// Says what became of these events.
    pub fn set(&mut self, ids: &[EventId], outcome: Outcome) {
        for event in self.events.iter_mut().filter(|e| ids.contains(&e.id)) {
            event.outcome = outcome;
        }
    }

    /// Oldest first.
    pub fn events(&self) -> impl Iterator<Item = &Event> {
        self.events.iter()
    }

    /// Lines for the debug report: the events of the threads in `roles` ("captain", "minion"), newest first, `max` at
    /// most.
    pub fn report(
        &self,
        roles: &HashMap<ThreadId, &str>,
        now: Timestamp,
        max: usize,
    ) -> Vec<String> {
        let mine: Vec<_> = self
            .events
            .iter()
            .rev()
            .filter_map(|e| Some((e, *roles.get(&e.thread)?)))
            .collect();
        if mine.is_empty() {
            let ago = now.since(self.started_at).ago();
            return vec![format!("- none since Clawban started {ago}")];
        }
        let mut out: Vec<String> = mine
            .iter()
            .take(max)
            .map(|(e, role)| {
                format!(
                    "- #{} {} → {role} · {} ({}) · {} · {}",
                    e.number,
                    e.what,
                    now.since(e.at).ago(),
                    Timestamp::from_unix(e.at.unix_millis().div_euclid(1000)),
                    match e.via {
                        Via::Card => "card",
                        Via::Watch => "watch",
                    },
                    e.outcome.as_str()
                )
            })
            .collect();
        if mine.len() > max {
            out.push(format!("- … {} older", mine.len() - max));
        }
        out
    }
}

/// The pull request a card's event is about, and what it says; `None` for other events.
pub fn about_pr(event: &CardEvent) -> Option<(u64, &'static str)> {
    let (pr, what) = match event {
        CardEvent::PrOpened(pr) => (pr, "opened"),
        CardEvent::PrMerged(pr) => (pr, "merged"),
        CardEvent::PrReady { pr, .. } => (pr, "green, ready for review"),
        CardEvent::PrChecksFailing { pr, .. } => (pr, "checks failing"),
        CardEvent::PrChanged { pr, change, .. } => (
            pr,
            match change {
                PrChange::Approved => "approved",
                PrChange::ChangesRequested => "changes requested",
                PrChange::Queued => "entered the merge queue",
                PrChange::ReadyToMerge => "ready to merge",
                PrChange::Closed => "closed without merging",
            },
        ),
        CardEvent::NeedsInput { .. }
        | CardEvent::Answered(_)
        | CardEvent::Completed { .. }
        | CardEvent::Stopped(_)
        | CardEvent::Failed { .. }
        | CardEvent::UserMessaged { .. } => return None,
    };
    Some((pr.number, what))
}
