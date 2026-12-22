//! Where transcripts come from. A thread of its own reads the one on show, over and over while its chat is open
//! and the window can be seen, and tells the window only when something changed.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::Duration;

use clawban_domain::agent_runtime::RexAgentRef;
use clawban_domain::ids::{CanvasId, ThreadId, TranscriptItemId};
use clawban_domain::inbox::review::LatestRun;
use clawban_engine::ports::{Lookups, T3Transcripts};
use clawban_engine::services::{Care, Patient};
use clawban_integrations::process::SystemRunner;
use clawban_integrations::rex::telemetry::Telemetry;
use clawban_integrations::rex::transcript::{self as rex, TranscriptSources, Update};
use clawban_integrations::t3::db::Reading;
use clawban_integrations::t3::db::queue::Queue;
use clawban_integrations::t3::db::threads::ThreadModelState;
use clawban_integrations::t3::requests::{Form, PendingRequest};
use clawban_integrations::t3::transcript::{
    self as t3, RunState, ThreadItem, inline_canvases, pending_request, run_state,
};
use rune::AppHandle;

use super::thread::{Ask, Line};
use crate::repeat::next_order;
use crate::shell::state::AppState;

/// How often a chat is read while its agent works, and while nothing goes on.
const BUSY: Duration = Duration::from_millis(400);
const IDLE: Duration = Duration::from_secs(3);
/// Why a chat isn't read when reading it panicked.
const PANICKED: &str = "Reading this chat failed. What went wrong is in logs/services.log.";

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
    /// `None` when there is none.
    fn open(&self, key: &Key) -> Option<Box<dyn Transcript>>;
}

impl Library for Arc<dyn Lookups> {
    fn open(&self, key: &Key) -> Option<Box<dyn Transcript>> {
        Some(match &key.rex {
            Some((agent, workspace)) => {
                let sources = self.rex_transcripts()?;
                Box::new(InRex::new(sources, agent.clone(), workspace.clone()))
            }
            None => Box::new(InT3::new(self.t3_transcripts()?, key.thread.clone())),
        })
    }
}

/// The user's own folder.
pub fn home() -> PathBuf {
    SystemRunner::new().home().to_owned()
}

pub struct InT3 {
    from: T3Transcripts,
    thread: ThreadId,
    reader: t3::TranscriptReader,
    items: Vec<ThreadItem>,
    facts: Facts,
    last: Option<Read>,
}

impl InT3 {
    pub fn new(from: T3Transcripts, thread: ThreadId) -> Self {
        Self {
            reader: t3::TranscriptReader::new(thread.clone(), from.redactor.clone()),
            from,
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

    /// `item` as the chat shows it.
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
        let T3Transcripts {
            database,
            attachments,
            ..
        } = &self.from;
        // The items last: the reader has moved past them then, so nothing after it may fail.
        let model = database.model_selection(&self.thread);
        let read = model.and_then(|model| {
            let queue = database.queue(&self.thread)?;
            let read = self.reader.read_changes(database, attachments)?;
            Ok((read, queue, model))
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
            let named = self
                .from
                .database
                .titles(std::slice::from_ref(&self.thread));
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

impl InRex {
    fn new(sources: TranscriptSources, agent: RexAgentRef, workspace: PathBuf) -> Self {
        Self {
            telemetry: sources.telemetry.clone(),
            agent: agent.clone(),
            reader: rex::TranscriptReader::new(agent, workspace, sources),
            read: 0,
            run: None,
        }
    }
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
    /// Whether the window can be seen. Nothing is read while it can't.
    Show(bool),
}

/// The reading thread. It ends with this.
pub struct Follower(Sender<Order>);

impl Follower {
    /// `heard` gets what is read, in the window. A read that panics is written down by `care`.
    pub fn start(
        library: Arc<dyn Library>,
        handle: AppHandle<AppState>,
        heard: fn(&mut AppState, &ThreadId, Read, &mut rune::Tx),
        care: &Arc<Care>,
    ) -> std::io::Result<Self> {
        let (orders, taken) = channel();
        let patient = care.of("chat", IDLE);
        std::thread::Builder::new()
            .name("clawban-chat".to_owned())
            .spawn(move || {
                follow(&*library, &taken, patient, |thread, read| {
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

    /// Stops reading while the window can't be seen, and reads once as soon as it can.
    pub fn show(&self, is_visible: bool) {
        let _ = self.0.send(Order::Show(is_visible));
    }
}

/// What is read, and what is to be.
#[derive(Default)]
struct OnShow {
    open: Option<(Key, Box<dyn Transcript>)>,
    wanted: Option<Key>,
}

impl OnShow {
    /// Opens what is wanted and looks what is new in it.
    fn look(&mut self, library: &dyn Library) -> Option<(ThreadId, Read)> {
        if let Some(key) = &self.wanted {
            if self.open.as_ref().is_none_or(|(now, _)| now != key) {
                self.open = None;
                // Still wanted while it is opened, for if that panics.
                let transcript = library.open(key);
                let key = self.wanted.take()?;
                let Some(transcript) = transcript else {
                    return Some((key.thread, Read::Missing));
                };
                self.open = Some((key, transcript));
            }
            self.wanted = None;
        }
        let (key, transcript) = self.open.as_mut()?;
        let read = transcript.read()?;
        Some((key.thread.clone(), read))
    }

    /// Looking panicked. How far the transcript got can't be told, so it is opened anew the next time. Which thread it
    /// was.
    fn start_over(&mut self) -> Option<ThreadId> {
        let open = self.open.take().map(|(key, _)| key);
        self.wanted = self.wanted.take().or(open);
        self.wanted.as_ref().map(|key| key.thread.clone())
    }
}

fn follow(
    library: &dyn Library,
    orders: &Receiver<Order>,
    mut patient: Patient,
    mut say: impl FnMut(&ThreadId, Read),
) {
    let mut on_show = OnShow::default();
    let mut wait = IDLE;
    // Instead of `wait`, since a look that panicked.
    let mut pause = None;
    let mut is_visible = true;
    loop {
        match next_order(orders, is_visible.then_some(pause.unwrap_or(wait))) {
            Ok(Order::Follow(key)) => {
                on_show.wanted = Some(key);
                pause = None;
            }
            Ok(Order::Show(now)) if now == is_visible => continue,
            Ok(Order::Show(now)) => is_visible = now,
            Ok(Order::Look) | Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        if !is_visible {
            continue;
        }
        match patient.serve(|| on_show.look(library)) {
            Ok(found) => {
                pause = None;
                let Some((thread, read)) = found else {
                    continue;
                };
                if let Read::Changed(batch) = &read {
                    let is_busy = matches!(batch.facts.run, RunState::Running);
                    wait = if is_busy { BUSY } else { IDLE };
                }
                say(&thread, read);
            }
            Err(longer) => {
                let thread = on_show.start_over();
                // Said once, however often it panics.
                if let (Some(thread), None) = (thread, pause.replace(longer)) {
                    say(&thread, Read::Failed(PANICKED.to_owned()));
                }
            }
        }
    }
}

#[cfg(test)]
pub mod tests {
    use std::sync::Mutex;

    use clawban_domain::agent_runtime::{RexCli, WorktreeKind};
    use clawban_domain::time::{Clock, SystemClock};
    use clawban_integrations::rex::RexClient;
    use clawban_integrations::rex::redact::Redactor;
    use clawban_integrations::t3::db::Database;
    use clawban_integrations::t3::db::sample::{Layout, SampleHome};

    use super::*;
    use crate::testing::{care_in_a_folder as lab, services_log};

    /// Says what it is given, one thing at a time.
    pub struct Script(pub Mutex<Vec<Option<Read>>>);

    impl Library for Script {
        fn open(&self, _: &Key) -> Option<Box<dyn Transcript>> {
            let steps = std::mem::take(&mut *self.0.lock().unwrap());
            Some(Box::new(Steps(steps)))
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
        let from = T3Transcripts {
            database: Arc::new(database),
            attachments: folder.path().to_owned(),
            redactor: Arc::default(),
        };
        let mut chat = InT3::new(from, ThreadId::new("t"));
        assert!(matches!(chat.read(), Some(Read::Failed(why)) if why.contains("no database")));
        assert_eq!(chat.read(), None);
    }

    #[test]
    fn what_was_said_is_still_there_after_a_read_that_failed_halfway() {
        const TABLE: &[u8] = b"orchestration_v2_projection_provider_threads";
        let sample = SampleHome::build(Layout::Current).unwrap();
        // The same database without what a thread's model is read from.
        let mut bytes = std::fs::read(sample.database()).unwrap();
        let names = bytes.windows(TABLE.len()).enumerate();
        let ends = names.filter(|(_, name)| *name == TABLE);
        let ends: Vec<_> = ends.map(|(at, _)| at + TABLE.len() - 1).collect();
        for end in ends {
            bytes[end] = b'z';
        }
        let broken = sample.database().with_file_name("broken.sqlite");
        std::fs::write(&broken, bytes).unwrap();
        let from = |file| T3Transcripts {
            database: Arc::new(Database::new(file, Arc::new(SystemClock))),
            attachments: sample.paths().attachments(),
            redactor: Arc::default(),
        };
        let mut chat = InT3::new(from(broken), ThreadId::new("thread-maps"));
        assert!(matches!(chat.read(), Some(Read::Failed(_))));
        chat.from = from(sample.database());
        let Some(Read::Changed(batch)) = chat.read() else {
            panic!("it can be read again");
        };
        assert!(matches!(&batch.lines, Lines::Merge(lines) if !lines.is_empty()));
    }

    /// Everything a first read shows.
    fn shown(chat: &mut dyn Transcript) -> String {
        match chat.read() {
            Some(Read::Changed(batch)) => format!("{batch:?}"),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_registered_token_in_a_t3_thread_is_shown_masked() {
        let sample = SampleHome::build(Layout::Current).unwrap();
        let read = |thread: &str, token: Option<&str>| {
            let redactor = Redactor::default();
            token.iter().for_each(|token| redactor.register(token));
            let database = Database::new(sample.database(), Arc::new(SystemClock));
            let from = T3Transcripts {
                database: Arc::new(database),
                attachments: sample.paths().attachments(),
                redactor: Arc::new(redactor),
            };
            shown(&mut InT3::new(from, ThreadId::new(thread)))
        };
        // In what a command was given, and in the form under the chat.
        for (thread, token, masked) in [
            ("thread-maps", "TileSource", "rg -l [REDACTED] src"),
            (
                "thread-cleanup",
                "old-photos",
                "prompt: \"rm -rf build/[REDACTED]\"",
            ),
        ] {
            assert!(read(thread, None).contains(token));
            let shown = read(thread, Some(token));
            assert!(!shown.contains(token), "{shown}");
            assert!(shown.contains(masked), "{shown}");
        }
    }

    #[test]
    fn a_registered_token_in_a_rex_pane_is_shown_masked() {
        const AGENT: &str = "cb_11111111111111111111111111111111";
        const BLOCK: &str = "block:01a2726e-b61e-7f43-9f7e-50d7a73c0b42";
        let folder = tempfile::tempdir().unwrap();
        let workspace = folder.path().join("site");
        std::fs::create_dir(&workspace).unwrap();
        let projects = folder.path().join("projects");
        let own = projects.join(rex::project_folder_name(&workspace));
        std::fs::create_dir_all(&own).unwrap();
        let file = own.join("session.jsonl");
        let token = "sample-token-1234";
        let said = format!(
            r#"{{"uuid":"1","type":"assistant","message":{{"role":"assistant","content":"KEY={token}"}}}}"#
        );
        std::fs::write(&file, said + "\n").unwrap();

        let agent = RexAgentRef {
            agent_id: AGENT.into(),
            session_id: "session:1".into(),
            window_id: "window:1".into(),
            block_id: BLOCK.into(),
            cli: RexCli::Claude,
            model: None,
            worktree_kind: WorktreeKind::None,
            pane_count: None,
        };
        let redactor = Arc::new(Redactor::default());
        redactor.register(token);
        let clock: Arc<dyn Clock> = Arc::new(SystemClock);
        let states = Telemetry::states_dir_in(folder.path());
        std::fs::create_dir_all(&states).unwrap();
        let telemetry = Telemetry::new(states, redactor.clone(), clock.clone());
        let state = format!(
            r#"{{"agent_id":"{AGENT}","block_id":"{BLOCK}","state":"running","transcript_path":"{}"}}"#,
            file.display()
        );
        let at = telemetry.file_of(&agent.agent_id, &agent.block_id);
        std::fs::write(at, state).unwrap();
        let runner = Arc::new(SystemRunner::new());
        let sources = TranscriptSources {
            projects,
            client: RexClient::new(runner, folder.path(), || {}),
            telemetry: Arc::new(telemetry),
            redactor,
            clock,
        };
        let masked = shown(&mut InRex::new(sources, agent, workspace));
        assert!(masked.contains("KEY=[REDACTED]"), "{masked}");
        assert!(!masked.contains(token), "{masked}");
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
        follow(&script, &taken, lab().1.of("chat", IDLE), |_, _| told += 1);
        assert_eq!(told, 2);
    }

    /// Whose thread `bad` panics when it is opened, and whose others do at their first look.
    struct Broken(Mutex<usize>);

    impl Library for Broken {
        fn open(&self, key: &Key) -> Option<Box<dyn Transcript>> {
            assert!(key.thread != ThreadId::new("bad"), "can't open it");
            let mut opened = self.0.lock().unwrap();
            *opened += 1;
            Some(Box::new(Shaky(*opened == 1)))
        }
    }

    struct Shaky(bool);

    impl Transcript for Shaky {
        fn read(&mut self) -> Option<Read> {
            assert!(!self.0, "can't read it");
            Some(Read::Changed(Box::new(Batch {
                lines: Lines::Merge(Vec::new()),
                facts: Facts::default(),
            })))
        }
    }

    /// The orders are all there before the first is taken, so no pause comes in.
    #[test]
    fn a_look_that_panics_is_told_once_and_the_next_one_reads_the_chat() {
        let (orders, taken) = channel();
        let bad = Key {
            thread: ThreadId::new("bad"),
            rex: None,
        };
        for order in [
            Order::Follow(key()),
            Order::Look,
            Order::Follow(bad),
            Order::Look,
            Order::Look,
            Order::Look,
            Order::Follow(key()),
        ] {
            orders.send(order).unwrap();
        }
        drop(orders);
        let (folder, care) = lab();
        let mut told = Vec::new();
        follow(
            &Broken(Mutex::new(0)),
            &taken,
            care.of("chat", IDLE),
            |thread, read| told.push((thread.clone(), matches!(read, Read::Changed(_)))),
        );
        let told: Vec<_> = told
            .iter()
            .map(|(on, is_read)| (on.as_str(), *is_read))
            .collect();
        assert_eq!(
            told,
            [("t", false), ("t", true), ("bad", false), ("t", true)]
        );
        let log = services_log(&folder);
        assert_eq!(log.len(), 5, "{log:?}");
        assert!(log[0].ends_with("chat panicked and goes on: can't read it"));
        assert!(log[1].ends_with("chat panicked and goes on: can't open it"));
        assert!(care.troubles().is_empty(), "it goes on");
    }

    /// The orders are all there before the first is taken, so no pause between two looks comes in.
    #[test]
    fn a_window_that_cannot_be_seen_reads_nothing_and_once_when_it_can() {
        let news = || Some(Read::Missing);
        let (orders, taken) = channel();
        let script = Script(Mutex::new(vec![news(), news(), news(), news()]));
        orders.send(Order::Follow(key())).unwrap();
        orders.send(Order::Show(false)).unwrap();
        for _ in 0..100 {
            orders.send(Order::Look).unwrap();
            orders.send(Order::Follow(key())).unwrap();
        }
        orders.send(Order::Show(true)).unwrap();
        // It could be seen already.
        orders.send(Order::Show(true)).unwrap();
        drop(orders);
        let mut told = 0;
        follow(&script, &taken, lab().1.of("chat", IDLE), |_, _| told += 1);
        assert_eq!(told, 2, "one before it was hidden and one after");
    }
}
