//! Labels for the pull requests agents open: which are still to be labelled, and which failed and go again.

use std::collections::{HashMap, HashSet};

use clawban_domain::ids::CardId;
use clawban_domain::time::{Span, Timestamp};

/// How long one that failed waits.
pub const RETRY: Span = Span::minutes(10);

/// A pull request to label, for the card whose agent opened it. The labels are looked up when it's done, so a retry uses
/// the ones chosen by then.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Job {
    pub card: CardId,
    pub pull: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    /// Somebody is at it.
    Working,
    Failed(Timestamp),
}

/// How labelling one ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    /// Done, or no use trying again: GitHub has no such label.
    Settled,
    Failed(Timestamp),
}

/// What is known about the labelling under way. A pull request that isn't here has nothing to wait for.
#[derive(Debug, Default)]
pub struct Labelling(HashMap<String, (CardId, State)>);

impl Labelling {
    /// Takes those of `jobs` nobody is at.
    pub fn begin(&mut self, jobs: Vec<Job>) -> Vec<Job> {
        let mut taken = Vec::new();
        for job in jobs {
            let state = self.0.get(&job.pull).map(|(_, state)| *state);
            if state != Some(State::Working) {
                self.0.insert(job.pull.clone(), (job.card, State::Working));
                taken.push(job);
            }
        }
        taken
    }

    pub fn end(&mut self, job: &Job, end: End) {
        match end {
            End::Settled => self.0.remove(&job.pull),
            End::Failed(at) => {
                let failed = (job.card, State::Failed(at));
                self.0.insert(job.pull.clone(), failed)
            }
        };
    }

    /// The cards of those that failed or are being worked on.
    pub fn cards(&self) -> impl Iterator<Item = CardId> {
        self.0.values().map(|(card, _)| *card)
    }

    /// These cards are gone. One being worked on goes when that ends.
    pub fn forget(&mut self, cards: &HashSet<CardId>) {
        let is_over = |state: &State| *state != State::Working;
        self.0
            .retain(|_, (card, state)| !(cards.contains(card) && is_over(state)));
    }

    /// Those that failed long enough ago.
    pub fn due(&self, now: Timestamp) -> Vec<Job> {
        let is_due = |state: &State| matches!(state, State::Failed(at) if now.since(*at) >= RETRY);
        let due = self.0.iter().filter(|(_, (_, state))| is_due(state));
        let mut due: Vec<_> = due
            .map(|(pull, (card, _))| Job {
                card: *card,
                pull: pull.clone(),
            })
            .collect();
        due.sort_by(|a, b| a.pull.cmp(&b.pull));
        due
    }
}
