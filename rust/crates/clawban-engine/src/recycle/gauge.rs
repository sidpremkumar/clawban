//! How full the context of every coordinator is, for the panels to show.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use clawban_domain::agent_runtime::{RexCli, RuntimeKind};
use clawban_domain::board::workspace::ThreadModel;
use clawban_domain::coordinator::CoordinatorThread;
use clawban_domain::ids::ThreadId;
use clawban_integrations::rex::telemetry::Telemetry;
use clawban_integrations::t3::db::Database;
use clawban_store::settings::Settings;

use super::pressure::ContextHealth;
use super::rex_meter::{Request, RexMeter};
use super::t3_meter::T3Meter;
use crate::crew::seats;
use crate::engine::Engine;
use crate::events::Change;
use crate::query::View;

/// From one look at the sessions to the next.
const EVERY: Duration = Duration::from_secs(15);

/// A session to measure.
#[derive(Clone, Debug, PartialEq)]
pub struct Session {
    pub thread: CoordinatorThread,
    /// The folder its board works in.
    pub workspace: Option<PathBuf>,
    /// What its board starts T3 threads like it with.
    pub model: Option<ThreadModel>,
    /// Its turn just ended.
    pub turn_ended: bool,
}

/// Reads how full sessions are.
pub trait Measure: Send + Sync {
    /// Those of `sessions` it can tell about. Blocks.
    fn measure(&self, sessions: &[Session]) -> HashMap<ThreadId, ContextHealth>;
}

/// Keeps what was measured last.
pub struct Gauge {
    engine: Engine,
    measure: Option<Arc<dyn Measure>>,
    health: Mutex<HashMap<ThreadId, ContextHealth>>,
    /// Whether anybody can see the counts.
    is_shown: AtomicBool,
    next: Mutex<Option<Instant>>,
}

impl Gauge {
    /// Without `measure` nothing is known about any session.
    pub fn new(engine: Engine, measure: Option<Arc<dyn Measure>>) -> Self {
        Self {
            engine,
            measure,
            health: Mutex::default(),
            is_shown: AtomicBool::new(true),
            next: Mutex::default(),
        }
    }

    /// Nothing is measured while nobody can see it. The next [`Self::tick`] does what came due meanwhile.
    pub fn show(&self, is_shown: bool) {
        self.is_shown.store(is_shown, Ordering::Relaxed);
    }

    pub fn is_shown(&self) -> bool {
        self.is_shown.load(Ordering::Relaxed)
    }

    /// Measures when it is time and somebody can see it. Blocks.
    pub fn tick(&self) {
        if !self.is_shown() {
            return;
        }
        let now = self.engine.ports().clock.instant();
        let mut next = self.next.lock().unwrap_or_else(PoisonError::into_inner);
        if next.is_some_and(|due| now < due) {
            return;
        }
        *next = Some(now + EVERY);
        drop(next);
        self.look(&[]);
    }

    /// `None` until a session could be measured.
    pub fn health(&self, thread: &ThreadId) -> Option<ContextHealth> {
        let health = self.health.lock().unwrap_or_else(PoisonError::into_inner);
        health.get(thread).copied()
    }

    /// Measures every coordinator at work. `ended` are the threads whose turn just ended. One that can't be measured
    /// now keeps its last count. Says [`Change::ContextChanged`] when something is different. Blocks.
    pub fn look(&self, ended: &[ThreadId]) {
        let Some(measure) = &self.measure else {
            return;
        };
        let sessions = at_work(&self.engine.view(), &self.engine.settings(), ended);
        let measured = measure.measure(&sessions);
        let known: HashSet<_> = sessions.iter().map(|s| &s.thread.thread_id).collect();
        let mut health = self.health.lock().unwrap_or_else(PoisonError::into_inner);
        let mut next = health.clone();
        next.extend(measured);
        next.retain(|thread, _| known.contains(thread));
        if *health != next {
            *health = next;
            drop(health);
            self.engine.announce(Change::ContextChanged);
        }
    }
}

/// The captains, minions and mission mates of the boards that aren't completed.
fn at_work(view: &View, settings: &Settings, ended: &[ThreadId]) -> Vec<Session> {
    let boards = view.workspace().boards.iter();
    let open = boards.filter(|board| !board.is_completed());
    let places = open.flat_map(|board| seats(view, board.id));
    let sessions = places.filter_map(|place| {
        let thread = place.thread()?;
        let repo = place.board.rex.as_ref().map(|rex| &rex.repo_path);
        let project = place.board.t3.as_ref().map(|t3| &t3.workspace_root);
        Some(Session {
            thread: thread.clone(),
            workspace: repo.or(project).map(PathBuf::from),
            model: place.model(settings),
            turn_ended: ended.contains(&thread.thread_id),
        })
    });
    sessions.collect()
}

/// Measures the sessions of this Mac.
pub struct RealMeasure {
    database: Arc<Database>,
    telemetry: Arc<Telemetry>,
    /// Claude Code's transcripts, `~/.claude/projects`.
    projects: PathBuf,
    meters: Mutex<HashMap<ThreadId, Meter>>,
}

enum Meter {
    T3(Box<T3Meter>),
    Rex(Box<RexMeter>),
}

impl RealMeasure {
    pub fn new(database: Arc<Database>, telemetry: Arc<Telemetry>, projects: PathBuf) -> Self {
        Self {
            database,
            telemetry,
            projects,
            meters: Mutex::default(),
        }
    }

    fn of(&self, session: &Session, meter: &mut Meter) -> Option<ContextHealth> {
        match meter {
            Meter::T3(meter) => {
                let model = session.model.as_ref();
                let model = model.map(|m| (m.model.as_str(), Some(m.provider.as_str())));
                meter.measure(&self.database, model).ok().flatten()
            }
            Meter::Rex(meter) => {
                let pane = session.thread.rex.as_ref()?;
                // The others write no counts that Clawban could read.
                if pane.cli != RexCli::Claude {
                    return None;
                }
                let hook = self.telemetry.snapshot(&pane.agent_id, &pane.block_id);
                meter.measure(&Request {
                    workspace: session.workspace.as_deref()?,
                    projects: &self.projects,
                    hook: hook.as_ref(),
                    model: pane.model.as_deref(),
                    turn_ended: session.turn_ended,
                })
            }
        }
    }
}

impl Measure for RealMeasure {
    fn measure(&self, sessions: &[Session]) -> HashMap<ThreadId, ContextHealth> {
        let mut meters = self.meters.lock().unwrap_or_else(PoisonError::into_inner);
        let known: HashSet<_> = sessions.iter().map(|s| &s.thread.thread_id).collect();
        meters.retain(|thread, _| known.contains(thread));
        let mut all = HashMap::new();
        for session in sessions {
            let thread = &session.thread.thread_id;
            let new = || match session.thread.effective_runtime() {
                RuntimeKind::T3 => Meter::T3(Box::new(T3Meter::new(thread.clone()))),
                RuntimeKind::Rex => Meter::Rex(Box::default()),
            };
            let meter = meters.entry(thread.clone()).or_insert_with(new);
            if let Some(health) = self.of(session, meter) {
                all.insert(thread.clone(), health);
            }
        }
        all
    }
}

#[cfg(test)]
mod tests {
    use clawban_domain::time::Span;

    use super::*;
    use crate::events::Event;
    use crate::testing::{Rig, pane};

    #[derive(Default)]
    struct Fake {
        says: Mutex<HashMap<ThreadId, u64>>,
        asked: Mutex<Vec<Session>>,
    }

    impl Measure for Fake {
        fn measure(&self, sessions: &[Session]) -> HashMap<ThreadId, ContextHealth> {
            *self.asked.lock().unwrap() = sessions.to_vec();
            let says = self.says.lock().unwrap();
            let says = says.iter();
            says.map(|(id, tokens)| (id.clone(), ContextHealth::exact(*tokens, 200_000)))
                .collect()
        }
    }

    #[test]
    fn coordinators_at_work_are_measured_and_news_is_told_once() {
        let rig = Rig::new();
        let (board, done) = (rig.project("Work"), rig.project("Finished"));
        rig.use_t3(board);
        rig.set_captain(board, "captain-1");
        rig.set_minion(board, "minion-1");
        rig.set_captain(done, "captain-2");
        rig.put(|work| {
            let found = work.boards.get_mut(done);
            found.unwrap().completed_at = Some(crate::testing::T0);
        });
        let fake = Arc::new(Fake::default());
        let gauge = Gauge::new(rig.engine.clone(), Some(fake.clone()));
        let captain = ThreadId::from("captain-1");
        let told = |ended: &[ThreadId]| {
            rig.heard();
            gauge.look(ended);
            rig.heard() == [Event::Change(Change::ContextChanged)]
        };

        assert!(!told(&[]), "nothing is known yet");
        fake.says.lock().unwrap().insert(captain.clone(), 150_000);
        assert!(told(std::slice::from_ref(&captain)));
        assert_eq!(gauge.health(&captain).unwrap().percent(), 75);
        let asked = fake.asked.lock().unwrap().clone();
        let asked = asked
            .iter()
            .map(|s| (s.thread.thread_id.as_str(), s.turn_ended));
        assert_eq!(
            asked.collect::<Vec<_>>(),
            [("captain-1", true), ("minion-1", false)]
        );
        assert!(!told(&[]), "the same again");

        // It can't be read for a moment.
        fake.says.lock().unwrap().clear();
        assert!(!told(&[]));
        assert!(gauge.health(&captain).is_some());
        // Another session has the seat.
        rig.set_captain(board, "captain-3");
        assert!(told(&[]));
        assert_eq!(gauge.health(&captain), None);
    }

    #[test]
    fn nothing_is_measured_while_nobody_can_see_it_and_once_when_somebody_can() {
        let rig = Rig::new();
        let board = rig.project("Work");
        rig.set_captain(board, "captain-1");
        let fake = Arc::new(Fake::default());
        let gauge = Gauge::new(rig.engine.clone(), Some(fake.clone()));
        let is_asked = || {
            gauge.tick();
            !std::mem::take(&mut *fake.asked.lock().unwrap()).is_empty()
        };
        assert!(is_asked());
        assert!(!is_asked(), "too soon");
        rig.fakes.clock.advance(Span::seconds(15));
        assert!(is_asked());

        gauge.show(false);
        for _ in 0..60 {
            rig.fakes.clock.advance(Span::minutes(1));
            assert!(!is_asked());
        }
        gauge.show(true);
        assert!(is_asked());
        assert!(!is_asked());
        gauge.show(false);
        gauge.show(true);
        assert!(!is_asked(), "nothing came due");
    }

    #[test]
    fn a_claude_pane_is_counted_from_the_transcript_its_hook_names() {
        use clawban_integrations::rex::private_files;
        use clawban_integrations::rex::redact::Redactor;
        use clawban_integrations::rex::transcript::project_folder_name;

        let rig = Rig::new();
        let board = rig.project("Work");
        rig.use_rex(board);
        rig.set_captain(board, "captain-1");
        let mut rex = pane("block:1");
        rex.agent_id = format!("cb_{:032x}", 1).as_str().into();
        rig.put(|work| {
            let captain = work
                .boards
                .get_mut(board)
                .unwrap()
                .captain
                .as_mut()
                .unwrap();
            captain.thread.runtime = Some(RuntimeKind::Rex);
            captain.thread.rex = Some(rex.clone());
        });
        let home = tempfile::tempdir().unwrap();
        let (states, projects) = (home.path().join("states"), home.path().join("projects"));
        let folder = projects.join(project_folder_name("/nowhere/repo".as_ref()));
        std::fs::create_dir_all(&folder).unwrap();
        let transcript = folder.join("s-1.jsonl");
        let answer = r#"{"type":"assistant","message":{"role":"assistant","model":"claude-opus-4-6","usage":{"input_tokens":170000}}}"#;
        std::fs::write(&transcript, format!("{answer}\n")).unwrap();
        let clock = rig.fakes.clock.clone();
        let telemetry = Telemetry::new(states, Arc::new(Redactor::default()), clock.clone());
        let state_file = telemetry.file_of(&rex.agent_id, &rex.block_id);
        let database = Database::new(home.path().join("none.sqlite"), clock);
        let real = RealMeasure::new(Arc::new(database), Arc::new(telemetry), projects);
        let gauge = Gauge::new(rig.engine.clone(), Some(Arc::new(real)));
        let captain = ThreadId::from("captain-1");
        gauge.look(&[]);
        assert_eq!(gauge.health(&captain), None, "its hook has said nothing");
        let state = format!(
            r#"{{"agent_id":"{}","block_id":"{}","provider":"claude","event":"Stop","state":"completed","transcript_path":"{}"}}"#,
            rex.agent_id,
            rex.block_id,
            transcript.display()
        );
        private_files::write(&state_file, state.as_bytes()).unwrap();
        gauge.look(&[]);
        assert_eq!(
            gauge.health(&captain).unwrap().summary(),
            "85% high (170k / 200k, exact)"
        );
    }
}
