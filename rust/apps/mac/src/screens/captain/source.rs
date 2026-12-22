//! Where transcripts come from. A thread of its own reads the one on show, over and over while its chat is open, and
//! tells the window only when something changed.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::Duration;

use clawban_domain::agent_runtime::{RexAgentRef, RuntimeKind};
use clawban_domain::ids::{CanvasId, ProjectId, ThreadId, TranscriptItemId};
use clawban_domain::inbox::review::LatestRun;
use clawban_domain::time::{Clock, SystemClock};
use clawban_integrations::process::SystemRunner;
use clawban_integrations::rex::RexClient;
use clawban_integrations::rex::import::Pane;
use clawban_integrations::rex::redact::Redactor;
use clawban_integrations::rex::telemetry::Telemetry;
use clawban_integrations::rex::transcript::{self as rex, TranscriptSources, Update};
use clawban_integrations::t3::db::queue::Queue;
use clawban_integrations::t3::db::threads::{ThreadModelState, ThreadRow};
use clawban_integrations::t3::db::{Database, Reading};
use clawban_integrations::t3::models::{self, Provider};
use clawban_integrations::t3::paths::T3Paths;
use clawban_integrations::t3::requests::{Form, PendingRequest};
use clawban_integrations::t3::skills::{Skill, SkillFolders, config_dir};
use clawban_integrations::t3::transcript::{
    self as t3, RunState, ThreadItem, inline_canvases, pending_request, run_state,
};
use clawban_store::paths::DataRoot;
use rune::AppHandle;

use super::thread::{Ask, Line};
use crate::shell::state::AppState;

/// How often a chat is read while its agent works, and while nothing goes on.
const BUSY: Duration = Duration::from_millis(400);
const IDLE: Duration = Duration::from_secs(3);

/// What a runtime says about a thread besides its items.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Facts {
    pub run: RunState,
    /// The request to answer under the chat.
    pub request: Option<PendingRequest>,
    /// The canvas each tool call drew.
    pub canvases: HashMap<TranscriptItemId, CanvasId>,
    pub queue: Queue,
    /// What a T3 thread runs with.
    pub model: Option<ThreadModelState>,
}

impl Default for Facts {
    fn default() -> Self {
        Self {
            run: RunState::Idle,
            request: None,
            canvases: HashMap::new(),
            queue: Queue::default(),
            model: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Lines {
    /// New ones, and those that changed.
    Merge(Vec<Line>),
    /// All there are: the ones before are gone.
    All(Vec<Line>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Batch {
    pub lines: Lines,
    pub facts: Facts,
}

/// What reading a thread found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Read {
    Changed(Box<Batch>),
    /// The runtime has no such thread.
    Missing,
    /// Why it couldn't be read.
    Failed(String),
}

/// A thread being followed.
pub trait Transcript: Send {
    /// What is new since the last call; `None` when nothing is. Blocks.
    fn read(&mut self) -> Option<Read>;
}

/// Which thread to read, and with what.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Key {
    pub thread: ThreadId,
    /// An agent in Rex, and the folder it works in.
    pub rex: Option<(RexAgentRef, PathBuf)>,
}

/// Opens transcripts.
pub trait Library: Send + Sync {
    fn open(&self, key: &Key) -> Box<dyn Transcript>;

    /// A T3 project's threads, last active first. Blocks.
    fn threads(&self, project: &ProjectId) -> Result<Vec<ThreadRow>, String>;

    /// The panes in Rex. Blocks.
    fn panes(&self) -> Result<Vec<Pane>, String>;
}

/// T3 Code and Rex as they are on this Mac. Reading them changes nothing there.
pub struct ThisMac {
    database: Arc<Database>,
    attachments: PathBuf,
    rex: TranscriptSources,
}

impl ThisMac {
    /// `redactor` is the engine's, which knows the user's keys.
    pub fn new(root: &DataRoot, redactor: Arc<Redactor>) -> Self {
        let runner = Arc::new(SystemRunner::new());
        let home = runner.home().to_owned();
        let clock: Arc<dyn Clock> = Arc::new(SystemClock);
        let paths = T3Paths::of_user(&home);
        let states = root.path().join("rex/states");
        Self {
            database: Arc::new(Database::new(paths.database(), clock.clone())),
            attachments: paths.attachments(),
            rex: TranscriptSources {
                projects: home.join(".claude/projects"),
                client: RexClient::new(runner, &home, || {}),
                telemetry: Arc::new(Telemetry::new(states, redactor.clone(), clock.clone())),
                redactor,
                clock,
            },
        }
    }
}

impl Library for ThisMac {
    fn open(&self, key: &Key) -> Box<dyn Transcript> {
        match &key.rex {
            Some((agent, workspace)) => Box::new(InRex {
                telemetry: self.rex.telemetry.clone(),
                agent: agent.clone(),
                reader: rex::TranscriptReader::new(
                    agent.clone(),
                    workspace.clone(),
                    self.rex.clone(),
                ),
                read: 0,
                run: None,
            }),
            None => Box::new(InT3::new(
                self.database.clone(),
                self.attachments.clone(),
                key.thread.clone(),
            )),
        }
    }

    fn threads(&self, project: &ProjectId) -> Result<Vec<ThreadRow>, String> {
        let threads = self.database.threads().map_err(|why| why.to_string())?;
        Ok(super::picker::of_project(threads, project))
    }

    fn panes(&self) -> Result<Vec<Pane>, String> {
        clawban_integrations::rex::import::panes(&self.rex.client).map_err(|why| why.to_string())
    }
}

/// The user's own folder.
pub fn home() -> PathBuf {
    SystemRunner::new().home().to_owned()
}

/// What T3 Code can run a thread with. Reads files.
pub fn providers() -> Vec<Provider> {
    models::load(&T3Paths::of_user(&home()))
}

/// The skills and commands an agent of `runtime` can run in `workspace`. Reads many files.
pub fn skills(runtime: RuntimeKind, workspace: Option<&Path>) -> Vec<Skill> {
    let runner = SystemRunner::new();
    let home = runner.home();
    let claude = config_dir(&T3Paths::of_user(home), None, home);
    let folders = SkillFolders {
        claude: &claude,
        home,
        workspace,
    };
    folders.discover(runtime)
}

pub struct InT3 {
    database: Arc<Database>,
    attachments: PathBuf,
    thread: ThreadId,
    reader: t3::TranscriptReader,
    items: Vec<ThreadItem>,
    facts: Facts,
    last: Option<Read>,
}

impl InT3 {
    pub fn new(database: Arc<Database>, attachments: PathBuf, thread: ThreadId) -> Self {
        Self {
            reader: t3::TranscriptReader::new(thread.clone()),
            database,
            attachments,
            thread,
            items: Vec::new(),
            facts: Facts::default(),
            last: None,
        }
    }

    /// Something that isn't a transcript is said once.
    fn once(&mut self, read: Read) -> Option<Read> {
        let is_new = self.last.as_ref() != Some(&read);
        self.last = Some(read.clone());
        is_new.then_some(read)
    }

    fn line(item: &ThreadItem) -> Line {
        let ask = item.request.as_ref().map(|request| Ask {
            kind: request.kind,
            form: match &request.form {
                Form::Questions(questions) => Some(questions.questions.len()),
                Form::Approval(_) | Form::Secret(_) => Some(1),
                Form::InT3 => None,
            },
        });
        Line {
            ordinal: item.ordinal,
            item: item.item.clone(),
            ask,
        }
    }
}

impl Transcript for InT3 {
    fn read(&mut self) -> Option<Read> {
        let read = self
            .reader
            .read_changes(&self.database, &self.attachments)
            .and_then(|read| {
                let model = self.database.model_selection(&self.thread)?;
                Ok((read, self.database.queue(&self.thread)?, model))
            });
        let (read, queue, model) = match read {
            Ok(read) => read,
            Err(why) => return self.once(Read::Failed(why.to_string())),
        };
        let changed = match read {
            Reading::Unchanged if queue == self.facts.queue && model == self.facts.model => {
                return None;
            }
            Reading::Unchanged => Vec::new(),
            Reading::Changed(batch) => {
                let lines = batch.items.iter().map(Self::line).collect();
                t3::merge(&mut self.items, batch.items);
                self.facts.run = run_state(batch.latest_run, &self.items);
                self.facts.request = pending_request(&self.items).cloned();
                self.facts.canvases = inline_canvases(&self.items);
                lines
            }
        };
        self.facts.queue = queue;
        self.facts.model = model;
        if self.items.is_empty() && self.facts.queue == Queue::default() {
            let named = self.database.titles(std::slice::from_ref(&self.thread));
            if named.is_ok_and(|titles| titles.is_empty()) {
                return self.once(Read::Missing);
            }
        }
        self.last = None;
        Some(Read::Changed(Box::new(Batch {
            lines: Lines::Merge(changed),
            facts: self.facts.clone(),
        })))
    }
}

struct InRex {
    telemetry: Arc<Telemetry>,
    agent: RexAgentRef,
    reader: rex::TranscriptReader,
    /// How many items were read so far.
    read: i64,
    run: Option<RunState>,
}

impl Transcript for InRex {
    fn read(&mut self) -> Option<Read> {
        let update = self.reader.read_changes();
        let run = match self.telemetry.latest_run(&self.agent) {
            None => RunState::Idle,
            Some(LatestRun::Active) => RunState::Running,
            Some(LatestRun::Ended { cleanly: true, .. }) => RunState::Done,
            Some(LatestRun::Ended { .. }) => RunState::Failed(None),
        };
        let is_same = self.run.as_ref() == Some(&run);
        let (items, replaces) = match update {
            Update::Unchanged if is_same => return None,
            Update::Unchanged => (Vec::new(), false),
            Update::Added(items) => (items, false),
            Update::Replaced(items) => (items, true),
        };
        self.run = Some(run.clone());
        let lines = items.into_iter().map(|item| {
            self.read += 1;
            Line {
                ordinal: self.read,
                item,
                ask: None,
            }
        });
        let lines: Vec<_> = lines.collect();
        Some(Read::Changed(Box::new(Batch {
            lines: if replaces {
                Lines::All(lines)
            } else {
                Lines::Merge(lines)
            },
            facts: Facts {
                run,
                ..Facts::default()
            },
        })))
    }
}

enum Order {
    Follow(Key),
    /// Something was sent: look now.
    Look,
    /// No chat is on show.
    Rest,
}

/// The reading thread. It ends with this.
pub struct Follower(Sender<Order>);

impl Follower {
    /// `heard` gets what is read, in the window.
    pub fn start(
        library: Arc<dyn Library>,
        handle: AppHandle<AppState>,
        heard: fn(&mut AppState, &ThreadId, Read, &mut rune::Tx),
    ) -> std::io::Result<Self> {
        let (orders, taken) = channel();
        std::thread::Builder::new()
            .name("clawban-chat".to_owned())
            .spawn(move || {
                follow(&*library, &taken, |thread, read| {
                    let thread = thread.clone();
                    handle.update(move |app, tx| heard(app, &thread, read, tx));
                });
            })?;
        Ok(Self(orders))
    }

    /// Reads this thread from now on, and no other.
    pub fn follow(&self, key: Key) {
        // The thread is only gone when the app is ending.
        let _ = self.0.send(Order::Follow(key));
    }

    pub fn look(&self) {
        let _ = self.0.send(Order::Look);
    }

    pub fn rest(&self) {
        let _ = self.0.send(Order::Rest);
    }
}

fn follow(library: &dyn Library, orders: &Receiver<Order>, mut say: impl FnMut(&ThreadId, Read)) {
    let mut open: Option<(Key, Box<dyn Transcript>)> = None;
    let mut wait = IDLE;
    loop {
        match orders.recv_timeout(wait) {
            Ok(Order::Follow(key)) => {
                if open.as_ref().is_none_or(|(now, _)| *now != key) {
                    let transcript = library.open(&key);
                    open = Some((key, transcript));
                }
            }
            Ok(Order::Look) | Err(RecvTimeoutError::Timeout) => {}
            Ok(Order::Rest) => open = None,
            Err(RecvTimeoutError::Disconnected) => return,
        }
        let Some((key, transcript)) = &mut open else {
            continue;
        };
        if let Some(read) = transcript.read() {
            if let Read::Changed(batch) = &read {
                let is_busy = matches!(batch.facts.run, RunState::Running);
                wait = if is_busy { BUSY } else { IDLE };
            }
            say(&key.thread, read);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;

    /// Says what it is given, one thing at a time.
    struct Script(Mutex<Vec<Option<Read>>>);

    impl Library for Script {
        fn threads(&self, _: &ProjectId) -> Result<Vec<ThreadRow>, String> {
            Ok(Vec::new())
        }

        fn panes(&self) -> Result<Vec<Pane>, String> {
            Ok(Vec::new())
        }

        fn open(&self, _: &Key) -> Box<dyn Transcript> {
            Box::new(Steps(std::mem::take(&mut *self.0.lock().unwrap())))
        }
    }

    struct Steps(Vec<Option<Read>>);

    impl Transcript for Steps {
        fn read(&mut self) -> Option<Read> {
            if self.0.is_empty() {
                None
            } else {
                self.0.remove(0)
            }
        }
    }

    fn key() -> Key {
        Key {
            thread: ThreadId::new("t"),
            rex: None,
        }
    }

    #[test]
    fn a_t3_that_isnt_here_is_told_once() {
        let folder = tempfile::tempdir().unwrap();
        let clock: Arc<dyn Clock> = Arc::new(SystemClock);
        let database = Database::new(folder.path().join("state.sqlite"), clock);
        let mut chat = InT3::new(
            Arc::new(database),
            folder.path().to_owned(),
            ThreadId::new("t"),
        );
        assert!(matches!(chat.read(), Some(Read::Failed(why)) if why.contains("no database")));
        assert_eq!(chat.read(), None);
    }

    #[test]
    fn a_look_that_finds_nothing_new_tells_the_window_nothing() {
        let (orders, taken) = channel();
        let script = Script(Mutex::new(vec![
            Some(Read::Missing),
            None,
            None,
            Some(Read::Missing),
        ]));
        orders.send(Order::Follow(key())).unwrap();
        for _ in 0..3 {
            orders.send(Order::Look).unwrap();
        }
        // The same thread again is no news either.
        orders.send(Order::Follow(key())).unwrap();
        drop(orders);
        let mut told = 0;
        follow(&script, &taken, |_, _| told += 1);
        assert_eq!(told, 2);
    }
}
