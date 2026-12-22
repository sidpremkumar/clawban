//! The engine: the one owner of the open workspace, and the way every change to it goes.

mod diff;
mod draft;
mod kept;
#[cfg(test)]
mod tests;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};

use clawban_domain::agent_runtime::RuntimeRegistry;
use clawban_domain::ids::{BoardId, CanvasId};
use clawban_domain::time::Timestamp;
use clawban_store::files::Files;
use clawban_store::paths::DataRoot;
use clawban_store::seed::{NoRandomness, Seed};
use clawban_store::settings::ui_state::UiState;
use clawban_store::settings::{Settings, SettingsError};
use clawban_store::store::Store;
use clawban_store::workspace::Workspace;
use clawban_store::workspace::file::SaveError;

use crate::command::{Command, CommandError, Made, Outcome};
use crate::events::{Change, Errand, Event, Hub};
use crate::ports::Ports;
use crate::query::{Loadable, Pages, View, read_page};
use crate::services::{Care, Desk};
use crate::tokens::Tokens;

pub(crate) use draft::Draft;
use kept::Kept;

/// Why an engine can't start.
#[derive(Debug, thiserror::Error)]
pub enum StartError {
    #[error(transparent)]
    Settings(#[from] SettingsError),
    #[error(transparent)]
    Seed(#[from] NoRandomness),
}

/// Why something isn't saved.
#[derive(Debug, thiserror::Error)]
pub enum NotSaved {
    #[error(transparent)]
    Workspace(#[from] SaveError),
    #[error(transparent)]
    Settings(#[from] SettingsError),
}

/// A handle on the running engine. Clones share it; the last one to go saves what is left to save.
#[derive(Clone)]
pub struct Engine {
    inner: Arc<Inner>,
}

/// An engine that somebody else keeps open.
#[derive(Clone, Default)]
pub(crate) struct WeakEngine(Weak<Inner>);

impl WeakEngine {
    pub(crate) fn upgrade(&self) -> Option<Engine> {
        self.0.upgrade().map(|inner| Engine { inner })
    }
}

struct Inner {
    store: Store,
    settings: Kept<Settings>,
    ui: Kept<UiState>,
    files: Files,
    ports: Ports,
    hub: Arc<Hub>,
    pages: Arc<Pages>,
    /// Held while a command runs, so commands go one after the other. Readers never wait for it. Its value makes new
    /// ids.
    turn: Mutex<Seed>,
    /// The view of the newest workspace that was asked for.
    view: Mutex<Option<Arc<View>>>,
    /// Kept by the running [`Services`](crate::services::Services), which hold the engine.
    services: Mutex<Weak<Desk>>,
    /// Outlives a set of services, for the workers the app has besides.
    care: Arc<Care>,
    /// Services run, or are about to.
    is_served: AtomicBool,
}

impl Drop for Inner {
    fn drop(&mut self) {
        // Nobody is left to tell. The store saves itself.
        let _ = self.settings.save();
        let _ = self.ui.save();
    }
}

fn locked<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    // A command works on a copy, so one that panicked left nothing half done.
    value.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Engine {
    /// An engine over `store`, with the settings that are beside it. Nothing runs in the background until
    /// [`crate::services::start`].
    pub fn new(store: Store, ports: Ports) -> Result<Self, StartError> {
        Self::with_seed(store, ports, Seed::random()?)
    }

    /// Like [`Engine::new`], and `seed` decides every id the engine makes. For tests and demos.
    pub fn with_seed(store: Store, ports: Ports, seed: Seed) -> Result<Self, StartError> {
        let now = Timestamp::from(ports.clock.now());
        let root = store.root().clone();
        let hub = Arc::<Hub>::default();
        if let Some(tokens) = &ports.tokens {
            let hub = Arc::clone(&hub);
            tokens.on_t3_change(move || hub.publish(&[Change::T3ConnectionChanged], &[]));
        }
        let outside = ports.outside.as_ref();
        let redactor = outside.map(|outside| outside.redactor());
        let care = Care::new(&root, ports.clock.clone(), redactor.unwrap_or_default());
        let care = Arc::new(care);
        let hears = Arc::clone(&care);
        store.on_panic(move |panic| hears.note("store", "goes on", panic));
        Ok(Self {
            inner: Arc::new(Inner {
                settings: Kept::load(&root, now)?,
                ui: Kept::load(&root, now)?,
                files: Files::new(root),
                hub,
                pages: Arc::default(),
                turn: Mutex::new(seed),
                view: Mutex::new(None),
                services: Mutex::default(),
                care,
                is_served: AtomicBool::new(false),
                store,
                ports,
            }),
        })
    }

    /// Makes one change. When it is refused, nothing has changed. What did change is saved a moment later.
    ///
    /// Commands whose [`Command::touches_files`] is true read or write files besides, so give them from a background
    /// thread.
    pub fn apply(&self, command: impl Into<Command>) -> Result<Outcome, CommandError> {
        self.apply_all([command.into()])
    }

    /// Makes several changes as one: subscribers hear once, and when one is refused none is made. The outcome's `made`
    /// is the last command's.
    pub fn apply_all(
        &self,
        commands: impl IntoIterator<Item = Command>,
    ) -> Result<Outcome, CommandError> {
        self.apply_in_turn(&mut locked(&self.inner.turn), commands)
    }

    /// Looks at the workspace, decides what to change, and changes it as one: nobody gets in between. `choose` has to be
    /// quick, and can't give commands itself. The bytes it is given make new ids.
    pub(crate) fn decide<T>(
        &self,
        choose: impl FnOnce(&Workspace, &mut Seed) -> (Vec<Command>, T),
    ) -> Result<T, CommandError> {
        let mut seed = locked(&self.inner.turn);
        let (commands, value) = choose(&self.inner.store.snapshot(), &mut seed);
        if !commands.is_empty() {
            self.apply_in_turn(&mut seed, commands)?;
        }
        Ok(value)
    }

    /// Passes on something to do that no command asked for.
    pub(crate) fn tell(&self, errand: Errand) {
        self.inner.hub.publish(&[], &[errand]);
    }

    /// Says that something changed that isn't in the workspace.
    pub(crate) fn announce(&self, change: Change) {
        self.inner.hub.publish(&[change], &[]);
    }

    fn apply_in_turn(
        &self,
        seed: &mut Seed,
        commands: impl IntoIterator<Item = Command>,
    ) -> Result<Outcome, CommandError> {
        let inner = &*self.inner;
        let before = inner.store.snapshot();
        let (settings, ui) = (inner.settings.get(), inner.ui.get());
        let mut draft = Draft {
            work: Workspace::clone(&before),
            settings: Settings::clone(&settings),
            ui: UiState::clone(&ui),
            now: self.now(),
            zone: &*inner.ports.zone,
            seed,
            errands: Vec::new(),
            told: Vec::new(),
            files: draft::FileChanges::default(),
            deleted_boards: Vec::new(),
            is_sync: false,
        };
        let mut made = Made::Nothing;
        for command in commands {
            made = command.run(&mut draft)?;
        }
        draft.finish(&before);
        let changes = diff::changes(
            diff::State::of(&before, &settings, &ui),
            diff::State::of(&draft.work, &draft.settings, &draft.ui),
        );
        let Draft {
            work,
            settings: new_settings,
            ui: new_ui,
            errands,
            told,
            files,
            deleted_boards,
            ..
        } = draft;
        // First, so a page that can't be written changes nothing.
        files.write(&inner.files)?;
        if work != *before {
            inner.store.replace(Arc::new(work));
        }
        inner.settings.set(new_settings);
        inner.ui.set(new_ui);
        files.remove(&inner.files);
        if let Some(tokens) = &inner.ports.tokens {
            tokens.end_on(&deleted_boards);
        }
        inner.hub.publish(&changes, &errands);
        Ok(Outcome {
            made,
            changes,
            errands,
            told,
        })
    }

    /// Everything that happens from now on, in order. Dropping the receiver ends it.
    pub fn subscribe(&self) -> Receiver<Event> {
        self.inner.hub.subscribe()
    }

    /// Calls `listener` with every event until it returns false. For services that only need a nudge.
    pub(crate) fn listen(&self, listener: impl Fn(&Event) -> bool + Send + 'static) {
        self.inner.hub.listen(listener);
    }

    /// The workspace as it is now, with its indexes. Cheap to ask for again while nothing changed.
    pub fn view(&self) -> Arc<View> {
        let workspace = self.inner.store.snapshot();
        let mut kept = locked(&self.inner.view);
        if let Some(view) = kept.as_ref().filter(|v| v.is_of(&workspace)) {
            return Arc::clone(view);
        }
        let view = Arc::new(View::new(workspace));
        *kept = Some(Arc::clone(&view));
        view
    }

    pub fn settings(&self) -> Arc<Settings> {
        self.inner.settings.get()
    }

    /// The remembered view state.
    pub fn ui_state(&self) -> Arc<UiState> {
        self.inner.ui.get()
    }

    pub fn now(&self) -> Timestamp {
        Timestamp::from(self.inner.ports.clock.now())
    }

    /// Swaps the workspace without a command, for tests of states that take many commands to get to.
    #[cfg(test)]
    pub(crate) fn put_workspace(&self, workspace: clawban_store::workspace::Workspace) {
        self.inner.store.replace(workspace.into());
    }

    /// Bytes nobody has seen, to make an id from.
    pub(crate) fn unique(&self) -> [u8; 16] {
        locked(&self.inner.turn).bytes()
    }

    /// Where its files are.
    pub fn root(&self) -> &DataRoot {
        self.inner.store.root()
    }

    pub fn ports(&self) -> &Ports {
        &self.inner.ports
    }

    pub(crate) fn downgrade(&self) -> WeakEngine {
        WeakEngine(Arc::downgrade(&self.inner))
    }

    /// What acts for the user, while the services run and there is an outside to act on. Anything that leaves the app goes
    /// through this set and no other.
    pub fn services(&self) -> Option<Arc<Desk>> {
        locked(&self.inner.services).upgrade()
    }

    /// Looks after whatever runs by itself, so that a panic doesn't end it.
    pub fn care(&self) -> Arc<Care> {
        Arc::clone(&self.inner.care)
    }

    /// Whether the caller, and nobody else, may start the services now.
    pub(crate) fn claim_services(&self) -> bool {
        !self.inner.is_served.swap(true, Ordering::AcqRel)
    }

    /// Whoever had the claim has stopped them.
    pub(crate) fn release_services(&self) {
        self.inner.is_served.store(false, Ordering::Release);
    }

    pub(crate) fn offer(&self, desk: &Arc<Desk>) {
        *locked(&self.inner.services) = Arc::downgrade(desk);
    }

    pub(crate) fn withdraw_services(&self) {
        *locked(&self.inner.services) = Weak::new();
    }

    /// The tokens for T3's server and for agents in Rex. `None` in a demo.
    pub fn tokens(&self) -> Option<Arc<Tokens>> {
        self.inner.ports.tokens.clone()
    }

    /// The runtimes that may be used, going by the settings.
    pub fn runtimes(&self) -> RuntimeRegistry {
        let mut runtimes = self.inner.ports.runtimes.clone();
        runtimes.rex_enabled = self.settings().rex.enabled;
        runtimes
    }

    /// The page of a board's canvas. The first time it is asked for, it may be read later, and
    /// [`Change::PageRead`] says when to ask again.
    pub fn canvas_page(&self, board: BoardId, canvas: &CanvasId) -> Loadable<Arc<str>> {
        let inner = &*self.inner;
        let work = inner.store.snapshot();
        let canvases = work.boards.iter().filter(|b| b.id == board);
        let Some(found) = canvases.flat_map(|b| &b.canvases).find(|c| c.id == *canvas) else {
            return Loadable::Failed(CommandError::CanvasGone.to_string());
        };
        let key = (canvas.clone(), found.version);
        let hub = Arc::clone(&inner.hub);
        let files = inner.files.clone();
        let from_disk = move |canvas: &CanvasId| read_page(&files, canvas);
        inner.pages.get(key, self.care(), from_disk, move |read| {
            inner.ports.later.run(Box::new(move || {
                read();
                hub.publish(&[Change::PageRead(board)], &[]);
            }));
        })
    }

    /// Forgets that a canvas's page couldn't be read, so the next [`Engine::canvas_page`] tries again.
    pub fn retry_canvas_page(&self, canvas: &CanvasId) {
        self.inner.pages.retry(canvas);
    }

    /// The canvas pages and icon images. Reading them blocks.
    pub fn files(&self) -> &Files {
        &self.inner.files
    }

    /// Saves everything that isn't saved yet and waits for it: for quitting.
    pub fn save_now(&self) -> Result<(), NotSaved> {
        self.inner.store.save_now()?;
        self.save_settings()
    }

    /// Saves the settings and the view state, if they changed. The store saves the workspace by itself.
    pub(crate) fn save_settings(&self) -> Result<(), NotSaved> {
        self.inner.settings.save()?;
        self.inner.ui.save()?;
        Ok(())
    }

    /// Why the boards couldn't be saved last time, until they are.
    pub fn last_save_error(&self) -> Option<String> {
        self.inner.store.last_error()
    }

    /// Says so while the boards aren't saved because saving them panicked.
    pub(crate) fn save_trouble(&self) -> Option<String> {
        self.inner.store.has_panicked().then(|| {
            "Clawban's \"store\" service failed, so your last changes to the boards aren't saved. It tries again with the \
             next change and when you quit. What went wrong is in logs/services.log."
                .to_owned()
        })
    }
}
