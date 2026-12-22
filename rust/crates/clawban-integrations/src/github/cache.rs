//! What GitHub said about the pull requests on the boards, each read again on its own schedule.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use clawban_domain::pr::PrDetails;
use clawban_domain::time::Timestamp;

use super::client::{Client, GhError};
use super::pr::{BATCH_SIZE, Batch};
use super::schedule::{self, Entry};

/// A pull request that isn't what it was.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Changed {
    /// `None` the first time it is read.
    pub old: Option<PrDetails>,
    pub new: PrDetails,
}

/// What a refresh found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Refreshed {
    pub changed: Vec<Changed>,
    /// Why some of them couldn't be read, or why none were asked for.
    pub error: Option<GhError>,
}

#[derive(Default)]
struct Known {
    details: Option<PrDetails>,
    fetched_at: Option<Timestamp>,
    failed_at: Option<Timestamp>,
    /// When it last changed between two reads, which keeps it on the fast schedule for a while.
    changed_at: Option<Timestamp>,
    is_in_flight: bool,
}

/// Pull requests by link. Share one between threads: the lock is never held while `gh` runs.
pub struct PrCache {
    client: Arc<Client>,
    known: Mutex<HashMap<String, Known>>,
}

impl PrCache {
    pub fn new(client: Arc<Client>) -> Self {
        Self {
            client,
            known: Mutex::default(),
        }
    }

    /// What is known about a pull request. Asks nobody.
    pub fn details(&self, url: &str) -> Option<PrDetails> {
        self.known().get(url).and_then(|k| k.details.clone())
    }

    /// Puts details in without reading them, for demo data and tests.
    pub fn seed(&self, list: impl IntoIterator<Item = PrDetails>) {
        for details in list {
            self.store(details.url.clone(), details);
        }
    }

    /// Reads the ones whose time has come, in the order given. `working` are those whose agent is at work. `force`
    /// reads all but the ones read seconds ago. Does nothing while the client is paused.
    pub fn refresh(&self, urls: &[String], working: &HashSet<String>, force: bool) -> Refreshed {
        let mut refreshed = Refreshed::default();
        let started = self.client.now();
        let due = schedule::select(&self.entries(urls, working, started), force, started);
        let mut due = due.into_iter().peekable();
        while due.peek().is_some() {
            if let Some(why) = self.client.paused() {
                refreshed.error = Some(why);
                break;
            }
            // Claimed one batch at a time, so a caller that needs a few now isn't stuck behind a long sweep.
            let batch = self.claim(&mut due, started);
            if batch.is_empty() {
                break;
            }
            let result = self.fetch(&batch, &mut refreshed.changed);
            self.release(&batch);
            refreshed.error = result.err().or(refreshed.error);
        }
        refreshed
    }

    fn entries(&self, urls: &[String], working: &HashSet<String>, now: Timestamp) -> Vec<Entry> {
        let known = self.known();
        let mut seen = HashSet::new();
        let nothing = Known::default();
        urls.iter()
            .filter(|url| seen.insert(*url))
            .map(|url| (url, known.get(url).unwrap_or(&nothing)))
            .filter(|(_, k)| !k.is_in_flight)
            .map(|(url, k)| Entry {
                url: url.clone(),
                fetched_at: k.fetched_at,
                failed_at: k.failed_at,
                interval: schedule::interval(
                    k.details.as_ref(),
                    working.contains(url),
                    k.changed_at,
                    now,
                ),
            })
            .collect()
    }

    /// The next batch, without what another call is reading or has read since this one started.
    fn claim(&self, due: &mut impl Iterator<Item = String>, started: Timestamp) -> Vec<String> {
        let mut known = self.known();
        due.filter(|url| {
            let k = known.entry(url.clone()).or_default();
            let is_free = !k.is_in_flight && k.fetched_at.is_none_or(|at| at < started);
            k.is_in_flight |= is_free;
            is_free
        })
        .take(BATCH_SIZE)
        .collect()
    }

    fn release(&self, urls: &[String]) {
        let mut known = self.known();
        for url in urls {
            known.entry(url.clone()).or_default().is_in_flight = false;
        }
    }

    fn fetch(&self, urls: &[String], changed: &mut Vec<Changed>) -> Result<(), GhError> {
        let batch = Batch::build(urls.iter().map(String::as_str));
        self.failed(&batch.invalid);
        if batch.slots.is_empty() {
            return Ok(());
        }
        match batch.fetch(&self.client) {
            Ok(fetched) => {
                for (url, details) in fetched.details {
                    changed.extend(self.store(url, details));
                }
                self.failed(&fetched.missing);
                Ok(())
            }
            Err(error) => {
                // A pause holds everything back already; it says nothing about these.
                if self.client.paused().is_none() {
                    self.failed(batch.slots.keys());
                }
                Err(error)
            }
        }
    }

    fn failed<'a>(&self, urls: impl IntoIterator<Item = &'a String>) {
        let now = self.client.now();
        let mut known = self.known();
        for url in urls {
            known.entry(url.clone()).or_default().failed_at = Some(now);
        }
    }

    fn store(&self, url: String, new: PrDetails) -> Option<Changed> {
        let now = self.client.now();
        let mut known = self.known();
        let k = known.entry(url).or_default();
        k.fetched_at = Some(now);
        k.failed_at = None;
        if k.details.as_ref() == Some(&new) {
            return None;
        }
        let old = k.details.replace(new.clone());
        if old.is_some() {
            k.changed_at = Some(now);
        }
        Some(Changed { old, new })
    }

    fn known(&self) -> MutexGuard<'_, HashMap<String, Known>> {
        self.known.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
