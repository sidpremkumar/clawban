//! The outbox on disk: `outbox.json` in the data folder, readable only by the user, since lines quote agents.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use clawban_domain::ids::{BatchId, CardId, ThreadId};
use clawban_domain::time::Timestamp;
use clawban_store::atomic::{self, ReadError, WriteError};
use clawban_store::paths::DataRoot;
use serde::{Deserialize, Serialize};

use super::{Batch, Line, MAX_ATTEMPTS, Outbox, Stage};

const VERSION: u32 = 2;

/// Where the outbox is kept.
pub fn path(root: &DataRoot) -> PathBuf {
    root.path().join("outbox.json")
}

/// Why the outbox couldn't be read or saved. The file is as it was.
#[derive(Debug, thiserror::Error)]
pub enum OutboxError {
    #[error(transparent)]
    Read(#[from] ReadError),
    /// Says only where, since the parser's own message can quote a line.
    #[error("{} isn't valid at line {line}, column {column}. Correct it or delete it.", path.display())]
    Malformed {
        path: PathBuf,
        line: usize,
        column: usize,
    },
    #[error("{} is from another version of Clawban ({version}).", path.display())]
    OtherVersion { path: PathBuf, version: u32 },
    #[error(transparent)]
    Write(#[from] WriteError),
}

fn parse<'a, T: Deserialize<'a>>(path: &Path, bytes: &'a [u8]) -> Result<T, OutboxError> {
    serde_json::from_slice(bytes).map_err(|error| OutboxError::Malformed {
        path: path.to_owned(),
        line: error.line(),
        column: error.column(),
    })
}

#[derive(Serialize, Deserialize)]
struct Saved {
    version: u32,
    pending: BTreeMap<ThreadId, Vec<Line>>,
    batches: Vec<Batch>,
}

/// Writes the outbox. A batch that is being sent is written as waiting and possibly arrived: if Clawban quits before
/// the answer, the next launch sends it again and says so. A file that can't be read is never replaced.
pub fn save(outbox: &Outbox, path: &Path, now: Timestamp) -> Result<(), OutboxError> {
    load(path)?;
    let mut batches = outbox.batches.clone();
    for batch in &mut batches {
        if batch.stage == Stage::Sending {
            batch.stage = Stage::Waiting(now);
            batch.failed_sends += 1;
        }
    }
    let saved = Saved {
        version: VERSION,
        pending: outbox.pending.clone(),
        batches,
    };
    let bytes = serde_json::to_vec(&saved).map_err(|e| WriteError {
        path: path.to_owned(),
        source: e.into(),
    })?;
    Ok(atomic::write(path, &bytes)?)
}

/// The saved outbox; an empty one only when there is no file.
pub fn load(path: &Path) -> Result<Outbox, OutboxError> {
    let Some(bytes) = atomic::read(path)? else {
        return Ok(Outbox::default());
    };
    #[derive(Deserialize)]
    struct Probe {
        version: Option<u32>,
    }
    let probe: Probe = parse(path, &bytes)?;
    let mut outbox = match probe.version {
        Some(VERSION) => {
            let saved: Saved = parse(path, &bytes)?;
            Outbox {
                pending: saved.pending,
                batches: saved.batches,
            }
        }
        Some(version) => {
            let path = path.to_owned();
            return Err(OutboxError::OtherVersion { path, version });
        }
        None => parse::<Swift>(path, &bytes)?.into(),
    };
    outbox.pending.retain(|_, lines| !lines.is_empty());
    outbox.batches.retain(|b| !b.lines.is_empty());
    outbox.trim_dead();
    Ok(outbox)
}

/// The file as the Swift app writes it, which an import brings along. It always has all three.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Swift {
    pending: BTreeMap<ThreadId, SwiftLines>,
    retrying: Vec<SwiftBatch>,
    dead_letters: Vec<SwiftBatch>,
}

#[derive(Default, Deserialize)]
struct SwiftLines {
    #[serde(default)]
    lines: Vec<String>,
    /// One for each line; older files have none, or too few.
    #[serde(default, rename = "lineCardIDs")]
    cards: Option<Vec<Option<CardId>>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SwiftBatch {
    id: BatchId,
    #[serde(rename = "threadID")]
    thread: ThreadId,
    #[serde(flatten)]
    lines: SwiftLines,
    #[serde(default)]
    attempts: u32,
    #[serde(default)]
    failed_sends: u32,
    #[serde(default)]
    deferrals: u32,
    first_failed_at: Option<SwiftDate>,
    next_attempt_at: Option<SwiftDate>,
    last_error: Option<String>,
}

/// Seconds since the start of 2001.
#[derive(Clone, Copy, Deserialize)]
#[serde(transparent)]
struct SwiftDate(f64);

impl From<SwiftDate> for Timestamp {
    fn from(date: SwiftDate) -> Self {
        const START_OF_2001: f64 = 978_307_200.0;
        #[expect(clippy::cast_possible_truncation, reason = "`as` stops at the ends")]
        let millis = ((date.0 + START_OF_2001) * 1000.0) as i64;
        Self::from_unix_millis(millis)
    }
}

impl From<SwiftLines> for Vec<Line> {
    fn from(from: SwiftLines) -> Self {
        let cards = from.cards.unwrap_or_default().into_iter();
        let cards = cards.chain(std::iter::repeat(None));
        let lines = from.lines.into_iter().zip(cards);
        let line = |(text, card)| Line {
            card,
            ..Line::new(text)
        };
        lines.map(line).collect()
    }
}

impl SwiftBatch {
    fn into_batch(self, stage: Stage) -> Batch {
        Batch {
            attempts: self.attempts,
            failed_sends: self.failed_sends,
            deferrals: self.deferrals,
            first_failed_at: self.first_failed_at.map(Into::into),
            last_error: self.last_error,
            ..Batch::new(self.id, self.thread, self.lines.into(), stage)
        }
    }
}

impl From<Swift> for Outbox {
    fn from(from: Swift) -> Self {
        let waiting = from.retrying.into_iter().map(|b| {
            // One without a time was being sent when the app quit: due at once.
            let at = b
                .next_attempt_at
                .map_or(Timestamp::from_unix(0), Into::into);
            b.into_batch(Stage::Waiting(at))
        });
        let dead = from.dead_letters.into_iter().map(|mut b| {
            b.attempts = b.attempts.max(MAX_ATTEMPTS);
            b.into_batch(Stage::Dead)
        });
        Self {
            batches: waiting.chain(dead).collect(),
            pending: from
                .pending
                .into_iter()
                .map(|(thread, lines)| (thread, lines.into()))
                .collect(),
        }
    }
}
