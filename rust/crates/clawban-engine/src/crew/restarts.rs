//! Which coordinators' sessions Clawban restarted, and when: `session-restarts.json` in the data folder.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use clawban_domain::ids::ThreadId;
use clawban_domain::time::{Span, Timestamp};
use clawban_store::atomic;
use clawban_store::paths::DataRoot;
use serde::{Deserialize, Serialize};

use crate::files::{self, FileError};

const VERSION: u32 = 1;
/// A session that lost its tools is restarted at most once in this time.
pub const COOLDOWN: Span = Span::minutes(10);
/// And this often in a day.
pub const PER_DAY: usize = 3;
const DAY: Span = Span::hours(24);

/// Where it is kept.
pub fn path(root: &DataRoot) -> PathBuf {
    root.path().join("session-restarts.json")
}

/// The restarts of one thread's session.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Record {
    /// The build of Clawban whose tools the session knows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    build: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    last: Option<Timestamp>,
    /// The last day's restarts for lost tools.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    recovered: Vec<Timestamp>,
}

impl Record {
    pub fn knows(&self, build: &str) -> bool {
        self.build.as_deref() == Some(build)
    }

    /// When it was last restarted, for whatever reason.
    pub const fn last(&self) -> Option<Timestamp> {
        self.last
    }

    /// Whether it may be restarted for lost tools again.
    pub fn may_recover(&self, now: Timestamp) -> bool {
        let is_today = |at: &&Timestamp| now.since(**at) < DAY;
        let today: Vec<_> = self.recovered.iter().filter(is_today).collect();
        let is_rested = |at: &&Timestamp| now.since(**at) >= COOLDOWN;
        today.len() < PER_DAY && today.iter().all(is_rested)
    }

    pub fn restarted_for(&mut self, build: &str, now: Timestamp) {
        self.build = Some(build.to_owned());
        self.last = Some(now);
    }

    pub fn recovered(&mut self, now: Timestamp) {
        self.recovered.retain(|at| now.since(*at) < DAY);
        self.recovered.push(now);
        self.last = Some(now);
    }
}

type Records = BTreeMap<ThreadId, Record>;

#[derive(Serialize, Deserialize)]
struct Saved {
    version: u32,
    threads: Records,
}

fn load(path: &Path) -> Result<Records, FileError> {
    let Some(bytes) = atomic::read(path)? else {
        return Ok(Records::new());
    };
    match files::version(path, &bytes)? {
        Some(version) if version != VERSION => {
            let path = path.to_owned();
            Err(FileError::OtherVersion { path, version })
        }
        _ => Ok(files::parse::<Saved>(path, &bytes)?.threads),
    }
}

#[derive(Default)]
struct Desk {
    /// `None` until the file could be read.
    records: Option<Records>,
    trouble: Option<Arc<FileError>>,
}

/// The records and their file. As long as the file can't be read, nothing is known, so no session is restarted.
pub struct Restarts {
    path: PathBuf,
    desk: Mutex<Desk>,
}

impl Restarts {
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            desk: Mutex::default(),
        }
    }

    fn desk(&self) -> MutexGuard<'_, Desk> {
        self.desk.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Why the file couldn't be read or saved the last time, for the user to correct.
    pub fn trouble(&self) -> Option<Arc<FileError>> {
        self.desk().trouble.clone()
    }

    /// What is known of a thread. `None` while the file can't be read.
    pub fn of(&self, thread: &ThreadId) -> Option<Record> {
        let mut desk = self.desk();
        if desk.records.is_none() {
            match load(&self.path) {
                Ok(records) => {
                    desk.records = Some(records);
                    desk.trouble = None;
                }
                Err(why) => desk.trouble = Some(Arc::new(why)),
            }
        }
        let records = desk.records.as_ref()?;
        Some(records.get(thread).cloned().unwrap_or_default())
    }

    /// Notes a restart. It holds until Clawban quits even when it can't be saved.
    pub fn note(&self, thread: &ThreadId, change: impl FnOnce(&mut Record)) {
        let mut desk = self.desk();
        let records = desk.records.get_or_insert_default();
        change(records.entry(thread.clone()).or_default());
        let threads = records.clone();
        let saved = Saved {
            version: VERSION,
            threads,
        };
        // Somebody may have broken it since.
        let written = load(&self.path).and_then(|_| files::write(&self.path, &saved));
        desk.trouble = written.err().map(Arc::new);
    }
}
