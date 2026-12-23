//! How agents in Rex are doing: the state files the hook writes, and the events Rex prints as they happen.

use std::collections::HashMap;
use std::os::fd::OwnedFd;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use clawban_domain::agent_runtime::RexAgentRef;
use clawban_domain::ids::{AgentId, RexBlockId};
use clawban_domain::inbox::review::LatestRun;
use clawban_domain::time::{Clock, Span, Timestamp};
use clawban_rex_protocol::event::MAX_LINE_BYTES;
use clawban_rex_protocol::id;
use clawban_rex_protocol::state::{MAX_STATE_FILE_BYTES, StateFile, file_name};
use rustix::fs::{Mode, OFlags};

pub use clawban_rex_protocol::Provider;
pub use clawban_rex_protocol::event::RexEvent;
pub use clawban_rex_protocol::state::HookState;

use super::private_files;
use super::redact::Redactor;
use crate::poller::{CancelToken, Poller};
use crate::process::{Invocation, ProcessError, ProcessStreamer, Tool};

/// How long the state file of an agent stays when nothing deletes it.
const KEEP_STATES: Span = Span::days(7);
/// Wait this long before listening again after Rex ended the stream, twice as long after each failure.
const RESTART_AFTER: Span = Span::seconds(1);
const RESTART_AT_MOST: Span = Span::seconds(30);

/// What the hook last said about an agent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HookSnapshot {
    pub provider: Option<Provider>,
    pub event: String,
    pub state: HookState,
    pub updated_at: Timestamp,
    pub transcript_path: Option<String>,
    /// Without secrets.
    pub message: Option<String>,
    pub tool_name: Option<String>,
    pub cwd: Option<String>,
}

/// How a pane's program ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Exit {
    pub code: i32,
    pub at: Timestamp,
}

/// Why the stream of events stopped.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum StreamError {
    #[error(transparent)]
    Process(#[from] ProcessError),
    #[error("rex events ended without an event (exit {0})")]
    Ended(i32),
}

/// A parsed state file, and how to tell that the file is still the same.
struct Cached {
    file: (u64, i64, i64, i64),
    snapshot: HookSnapshot,
}

/// Reads and keeps what is known about agents in Rex.
pub struct Telemetry {
    folder: PathBuf,
    redactor: Arc<Redactor>,
    clock: Arc<dyn Clock>,
    exits: Mutex<HashMap<String, Exit>>,
    cache: Mutex<HashMap<String, Cached>>,
}

impl Telemetry {
    /// `folder` is the one the hook writes to.
    pub fn new(folder: impl Into<PathBuf>, redactor: Arc<Redactor>, clock: Arc<dyn Clock>) -> Self {
        Self {
            folder: folder.into(),
            redactor,
            clock,
            exits: Mutex::default(),
            cache: Mutex::default(),
        }
    }

    /// Where the hook writes in the app's data folder, the path of a `DataRoot`. It has the name the Swift app
    /// gave it, whose hooks may still be in agents' settings. The hook's installer and everything that reads what it wrote
    /// take the folder from here.
    pub fn states_dir_in(data_root: &Path) -> PathBuf {
        data_root.join("rex-state")
    }

    /// The file the hook writes about an agent.
    pub fn file_of(&self, agent: &AgentId, block: &RexBlockId) -> PathBuf {
        self.folder.join(file_name(agent.as_str(), block.as_str()))
    }

    /// Notes that the program in a pane ended.
    pub fn record_exit(&self, block: &RexBlockId, code: i32) -> Exit {
        let at = self.clock.now().into();
        let exit = Exit { code, at };
        if id::is_block(block.as_str()) {
            lock(&self.exits).insert(block.to_string(), exit);
        }
        exit
    }

    pub fn exit_of(&self, block: &RexBlockId) -> Option<Exit> {
        lock(&self.exits).get(block.as_str()).copied()
    }

    /// What the hook last said about `agent`. `None` when it said nothing, or when the file could be somebody else's
    /// doing: a link, a pipe, another user's, too large, or about another agent.
    pub fn snapshot(&self, agent: &AgentId, block: &RexBlockId) -> Option<HookSnapshot> {
        if !id::is_agent(agent.as_str()) || !id::is_block(block.as_str()) {
            return None;
        }
        let name = file_name(agent.as_str(), block.as_str());
        let Some((file, key)) = self.open(&name) else {
            lock(&self.cache).remove(&name);
            return None;
        };
        if let Some(cached) = lock(&self.cache).get(&name)
            && cached.file == key
        {
            return Some(cached.snapshot.clone());
        }
        let path = self.folder.join(&name);
        let (bytes, stat) = private_files::read_open(file, &path, MAX_STATE_FILE_BYTES).ok()?;
        let read: StateFile = serde_json::from_slice(&bytes).ok()?;
        if read.agent_id != agent.as_str() || read.block_id != block.as_str() {
            return None;
        }
        let epoch = read.updated_at_epoch.map(|seconds| seconds * 1000.0);
        let updated_at = epoch
            .map(|millis| Timestamp::from_unix_millis(millis as i64))
            .or_else(|| read.updated_at.as_deref()?.parse().ok())
            .unwrap_or(Timestamp::from_unix(stat.st_mtime));
        let snapshot = HookSnapshot {
            provider: read.provider.as_deref().and_then(Provider::parse),
            event: read.event.unwrap_or_default(),
            state: HookState::parse(&read.state)?,
            updated_at,
            transcript_path: read.transcript_path,
            message: read.message.map(|text| self.redactor.redact(&text)),
            tool_name: read.tool_name,
            cwd: read.cwd,
        };
        let cached = Cached {
            file: key,
            snapshot: snapshot.clone(),
        };
        lock(&self.cache).insert(name, cached);
        Some(snapshot)
    }

    fn open(&self, name: &str) -> Option<(OwnedFd, (u64, i64, i64, i64))> {
        let folder = private_files::open_folder(&self.folder).ok()?;
        // Without NONBLOCK, opening a pipe would wait for somebody to write to it.
        let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
        let file = rustix::fs::openat(&folder, name, flags, Mode::empty()).ok()?;
        let stat = private_files::checked(&file, &self.folder.join(name)).ok()?;
        let key = (stat.st_ino, stat.st_size, stat.st_mtime, stat.st_mtime_nsec);
        Some((file, key))
    }

    /// The state of an agent. The end of its program counts before a file written earlier. `None` when neither is known.
    pub fn state(&self, agent: &AgentId, block: &RexBlockId) -> Option<HookState> {
        match self.exit_of(block) {
            Some(Exit { code: 0, .. }) => Some(HookState::Completed),
            Some(_) => Some(HookState::Failed),
            None => Some(self.snapshot(agent, block)?.state),
        }
    }

    /// The latest run of a coordinator, to tell when it has had a chance to look at the inbox.
    pub fn latest_run(&self, coordinator: &RexAgentRef) -> Option<LatestRun> {
        if let Some(exit) = self.exit_of(&coordinator.block_id) {
            return Some(LatestRun::Ended {
                at: Some(exit.at),
                cleanly: exit.code == 0,
            });
        }
        let snapshot = self.snapshot(&coordinator.agent_id, &coordinator.block_id)?;
        Some(match snapshot.state {
            HookState::Running | HookState::Waiting => LatestRun::Active,
            HookState::Completed | HookState::Failed => LatestRun::Ended {
                at: Some(snapshot.updated_at),
                cleanly: snapshot.state == HookState::Completed,
            },
        })
    }

    /// Forgets an agent and deletes its state files.
    pub fn forget(&self, agent: &AgentId, block: &RexBlockId) {
        lock(&self.exits).remove(block.as_str());
        if id::is_agent(agent.as_str()) {
            let start = format!("{agent}.");
            private_files::remove_matching(&self.folder, |name, _| {
                name.starts_with(&start) && name.ends_with(".json")
            });
        }
    }

    /// Deletes the state files of a week ago and longer.
    pub fn delete_old_states(&self) {
        let now = Timestamp::from(self.clock.now());
        private_files::remove_matching(&self.folder, |name, changed| {
            name.ends_with(".json") && now.since(Timestamp::from_unix(changed)) >= KEEP_STATES
        });
    }

    /// Reads one line of `rex events --json`. An ended program is noted before it's returned.
    pub fn take_line(&self, line: &[u8]) -> Option<RexEvent> {
        let event = RexEvent::parse(line)?;
        if let RexEvent::ChildExited { block, code, .. } = &event {
            self.record_exit(&RexBlockId::from(block.as_str()), *code);
        }
        Some(event)
    }

    /// Listens to Rex until `cancel`, starting over when the stream ends, and later each time that fails. `on_gap` is
    /// called after each stream, since events could have been missed. Blocks; give it a thread of its own.
    pub fn listen(
        &self,
        streamer: &dyn ProcessStreamer,
        cancel: &CancelToken,
        on_event: &mut dyn FnMut(RexEvent),
        on_gap: &mut dyn FnMut(),
    ) {
        let poller = Poller::new(Arc::clone(&self.clock), RESTART_AFTER, RESTART_AT_MOST);
        poller.run(cancel, || {
            let result = self.listen_once(streamer, cancel, on_event);
            if !cancel.is_cancelled() {
                on_gap();
            }
            result
        });
    }

    fn listen_once(
        &self,
        streamer: &dyn ProcessStreamer,
        cancel: &CancelToken,
        on_event: &mut dyn FnMut(RexEvent),
    ) -> Result<(), StreamError> {
        let args = ["--autostart=false", "events", "--all", "--json"];
        let run = Invocation::new(Tool::Rex, args);
        let end = streamer.stream(&run, MAX_LINE_BYTES, cancel, &mut |line| {
            if let Some(event) = self.take_line(line) {
                on_event(event);
            }
        })?;
        match end.status {
            Some(0) if end.printed => Ok(()),
            status => Err(StreamError::Ended(status.unwrap_or(-1))),
        }
    }
}

fn lock<T>(of: &Mutex<T>) -> MutexGuard<'_, T> {
    of.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests;
