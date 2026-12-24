//! The demo boards for tests: a folder of their own, fakes for everything outside it.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;
use std::sync::Arc;

use clawban_domain::ids::BoardId;
use clawban_engine::engine::Engine;
use clawban_engine::ports::Later;
use clawban_engine::ports::fakes::{FakeClock, Fakes, HeldBack};
use clawban_engine::services::Care;
use clawban_kit::testing::use_golden_fonts;
use clawban_store::paths::DataRoot;
use rune::{AppHandle, AppSpec, Env, Key, KeyEvent, Mods, Runtime, Tx};
use tempfile::TempDir;

use crate::app;
use crate::shell::command::Command;
use crate::shell::state::{AppState, Build, Outside, Phase};
use crate::shell::views;
use crate::startup::{Found, Place, PortsFor, Session};
use crate::update::NoUpdates;

pub struct Demo {
    pub engine: Engine,
    pub root: DataRoot,
    _folder: TempDir,
}

impl Demo {
    pub fn board(&self, name: &str) -> BoardId {
        board(&self.engine, name)
    }
}

pub fn board(engine: &Engine, name: &str) -> BoardId {
    let view = engine.view();
    let board = view.boards().into_iter().find(|b| b.name == name);
    board
        .unwrap_or_else(|| panic!("no board is called `{name}`"))
        .id
}

/// The demo's boards as the app opens them, services and all.
pub fn demo_session() -> (Session, TempDir) {
    let folder = tempfile::tempdir().unwrap();
    let Found::Boards(session) = Place::demo(folder.path()).unwrap().open().unwrap() else {
        panic!("the demo has boards");
    };
    (*session, folder)
}

/// The same without services, for a test that starts its own.
pub fn demo_engine() -> Demo {
    let (session, folder) = demo_session();
    if let Some(services) = session.services {
        services.stop();
    }
    let root = Place::demo(folder.path()).unwrap().root;
    // Written by the services as they stopped.
    let _ = std::fs::remove_file(root.ui_state());
    Demo {
        engine: session.engine,
        root,
        _folder: folder,
    }
}

/// Runs it as Rune's pool runs a task: nobody hears of a panic.
pub fn on_a_pool(work: impl FnOnce()) {
    let _ = catch_unwind(AssertUnwindSafe(work));
}

/// Looks after a worker under test, and the folder it writes in.
pub fn care_in_a_folder() -> (TempDir, Arc<Care>) {
    let folder = tempfile::tempdir().unwrap();
    let root = DataRoot::new(folder.path().canonicalize().unwrap()).unwrap();
    let clock = Arc::new(FakeClock::at(clawban_engine::demo::NOW));
    (folder, Arc::new(Care::new(&root, clock, Arc::default())))
}

/// The panics that were written down.
pub fn services_log(folder: &TempDir) -> Vec<String> {
    let file = folder.path().join("logs/services.log");
    let text = std::fs::read_to_string(file).unwrap_or_default();
    text.lines().map(str::to_owned).collect()
}

/// The app at `place`, which updates nothing. An app takes every link, as on a Mac with all of them installed.
pub fn app_at(place: Place, phase: Phase) -> AppState {
    // A system font that one test loads stays for the whole process: a golden drawn after it would have its ⌘ and ⏎.
    use_golden_fonts();
    let exe = std::path::Path::new("/nowhere/clawban");
    let build = Build {
        identity: crate::identity::Identity::of(exe),
        updates: Err(NoUpdates::NotConfigured),
    };
    let outside = Outside {
        has_handler: |_| true,
        donzo_task: |ticket| (ticket == "TRL-7").then(|| "tsk:7".to_owned()),
        t3: || crate::shell::t3_gate::T3Presence::Running,
    };
    let mut app = AppState::new(place, phase, build, outside);
    // Only the scene about them shows them, so the other pictures have the sidebar to themselves.
    app.sidebar.sample_projects.clear();
    app
}

const SIZE: (f32, f32) = (1280.0, 800.0);

/// The whole app on the demo's boards, without a window.
pub struct Rig {
    pub rt: Runtime<AppState>,
    handle: AppHandle<AppState>,
    _folder: TempDir,
}

impl Rig {
    pub fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        let place = Place::demo(folder.path()).unwrap();
        let phase = Phase::of(place.open());
        Self::with(app_at(place, phase), folder)
    }

    pub fn with(app: AppState, folder: TempDir) -> Self {
        Self::of(app, folder, app::spec("Clawban".to_owned()))
    }

    /// A scene as in a window on screen, where macOS turns what moves for hours.
    pub fn on_screen(scene: fn(&mut AppState)) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let place = Place::demo(folder.path()).unwrap();
        let phase = Phase::of(place.open());
        let mut spec = app::spec("Clawban".to_owned());
        spec.view = views::on_screen;
        let mut app = app_at(place, phase);
        scene(&mut app);
        Self::of(app, folder, spec)
    }

    fn of(app: AppState, folder: TempDir, spec: AppSpec<AppState>) -> Self {
        let shell = app::shell(spec);
        let handle = shell.handle();
        let mut rt = shell
            .init(move || app)
            .headless_runtime(SIZE, Env::new(true, 1.0));
        for _ in 0..3 {
            rt.frame(1.0 / 60.0);
        }
        Self {
            rt,
            handle,
            _folder: folder,
        }
    }

    pub fn app(&self) -> &AppState {
        &self.rt.state
    }

    pub fn fakes(&self) -> &Fakes {
        match &self.app().place.ports {
            PortsFor::Demo(fakes) => fakes,
            PortsFor::ThisMac => panic!("this app has no fakes"),
        }
    }

    /// From here on [`AppState::in_background`] works as in a running app, except that nothing is done before the test
    /// says so.
    pub fn hold_back(&mut self) -> Arc<HeldBack> {
        let held = Arc::new(HeldBack::default());
        let (keeps, handle) = (Arc::clone(&held), self.handle.clone());
        self.update(|app, _| {
            app.handle = Some(handle);
            app.background = Rc::new(move |work| {
                keeps.run(work);
                Ok(())
            });
        });
        held
    }

    pub fn board(&self, name: &str) -> BoardId {
        board(self.app().engine().unwrap(), name)
    }

    /// Draws everything again ten times, as while something else moves.
    pub fn redraw(&mut self) {
        for _ in 0..10 {
            self.rt.invalidate();
            self.rt.frame(1.0 / 60.0);
        }
    }

    pub fn frames(&mut self) {
        for _ in 0..3 {
            self.rt.frame(1.0 / 60.0);
        }
    }

    pub fn update(&mut self, change: impl FnOnce(&mut AppState, &mut Tx)) {
        self.rt.update(change);
        self.frames();
    }

    pub fn run(&mut self, command: Command) {
        self.update(|app, tx| app.run(command, tx));
    }

    pub fn key(&mut self, key: Key, mods: Mods) {
        self.rt.key(KeyEvent { key, mods });
        self.frames();
    }

    pub fn click(&mut self, key: &str) {
        let (x, y) = self
            .rt
            .find(key)
            .unwrap_or_else(|| panic!("{key} isn't built"));
        self.rt.pointer_move(x, y);
        self.rt.pointer_down(x, y);
        self.rt.pointer_up(x, y);
        self.frames();
    }

    /// Whether these words are somewhere in the window, where they can be seen.
    pub fn says(&self, words: &str) -> bool {
        let elements = self.rt.elements();
        elements.iter().any(|e| {
            let [x, y, width, height] = e.rect;
            let is_inside = x >= 0.0 && y >= 0.0 && x + width <= SIZE.0 && y + height <= SIZE.1;
            let said = [&e.text, &e.label, &e.accessible_name];
            is_inside && said.iter().any(|s| s.as_deref() == Some(words))
        })
    }
}
