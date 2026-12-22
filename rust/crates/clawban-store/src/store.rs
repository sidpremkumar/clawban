//! The open workspace: hands out snapshots, takes changes, and saves them a moment later on its own thread.

use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

use clawban_domain::time::{Clock, Timestamp};

use crate::lock::LockedRoot;
use crate::migrate::{Context, Schema};
use crate::paths::DataRoot;
use crate::seed::{NoRandomness, Seed};
use crate::workspace::Workspace;
use crate::workspace::file::{self, LoadError, SaveError};

/// How long the boards must be left alone before they're saved.
pub const SAVE_DELAY: Duration = Duration::from_millis(300);
/// Under constant change, a save happens after this many delays anyway.
const MAX_DELAYS: u32 = 10;

/// Why a store can't be opened.
#[derive(Debug, thiserror::Error)]
pub enum OpenError {
    #[error(transparent)]
    Load(#[from] LoadError),
    #[error(transparent)]
    Seed(#[from] NoRandomness),
    #[error("can't start the thread that saves: {0}")]
    Thread(#[source] std::io::Error),
}

/// What was in the data folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Found {
    /// No workspace yet: this one is empty, and nothing is written until it changes.
    Nothing,
    Current,
    /// A file with an older schema, which stays beside the new one as a copy.
    Older(Schema),
}

/// The one owner of a data folder's workspace. Nothing is written to a folder whose file couldn't be read, because
/// then there is no `Store`. Dropping it saves what is left to save; call [`Store::save_now`] first to learn of an
/// error.
#[derive(Debug)]
pub struct Store {
    shared: Arc<Shared>,
    writer: Option<JoinHandle<()>>,
    // Last, so the folder stays locked until everything is written.
    locked: LockedRoot,
}

#[derive(Debug)]
struct Shared {
    root: DataRoot,
    state: Mutex<State>,
    changed: Condvar,
    /// The newest generation on disk. Held while writing: whoever gets it reads the newest workspace, so an older one
    /// never lands on top of a newer one.
    written: Mutex<u64>,
}

#[derive(Debug)]
struct State {
    workspace: Arc<Workspace>,
    /// Goes up with every change.
    generation: u64,
    last_error: Option<String>,
    closing: bool,
}

impl Store {
    /// Opens the workspace in the locked folder.
    pub fn open(locked: LockedRoot, clock: &dyn Clock) -> Result<(Self, Found), OpenError> {
        Self::open_with_delay(locked, clock, SAVE_DELAY)
    }

    fn open_with_delay(
        locked: LockedRoot,
        clock: &dyn Clock,
        delay: Duration,
    ) -> Result<(Self, Found), OpenError> {
        let context = Context::new(Timestamp::from(clock.now()), Seed::random()?);
        let (workspace, found) = match file::load(locked.root(), context)? {
            None => (Workspace::default(), Found::Nothing),
            Some(loaded) => (
                loaded.workspace,
                loaded.migrated_from.map_or(Found::Current, Found::Older),
            ),
        };
        let shared = Arc::new(Shared {
            root: locked.root().clone(),
            state: Mutex::new(State {
                workspace: Arc::new(workspace),
                generation: 0,
                last_error: None,
                closing: false,
            }),
            changed: Condvar::new(),
            written: Mutex::new(0),
        });
        let for_writer = Arc::clone(&shared);
        let writer = std::thread::Builder::new()
            .name("clawban-store".to_owned())
            .spawn(move || for_writer.save_after_changes(delay))
            .map_err(OpenError::Thread)?;
        let store = Self {
            shared,
            writer: Some(writer),
            locked,
        };
        Ok((store, found))
    }

    pub const fn root(&self) -> &DataRoot {
        self.locked.root()
    }

    /// The workspace as it is now. Later changes don't reach it.
    pub fn snapshot(&self) -> Arc<Workspace> {
        Arc::clone(&self.shared.state().workspace)
    }

    /// Changes the workspace and has it saved shortly. Returns what `change` returns. Only the boards that `change` edits
    /// are copied, however many hold a snapshot.
    pub fn update<T>(&self, change: impl FnOnce(&mut Workspace) -> T) -> T {
        let mut state = self.shared.state();
        let result = change(Arc::make_mut(&mut state.workspace));
        state.generation += 1;
        drop(state);
        self.shared.changed.notify_all();
        result
    }

    /// Makes `workspace` the workspace, and has it saved shortly. What changed since the snapshot it was made from is
    /// lost, so only one place may do this.
    pub fn replace(&self, workspace: Arc<Workspace>) {
        let mut state = self.shared.state();
        state.workspace = workspace;
        state.generation += 1;
        drop(state);
        self.shared.changed.notify_all();
    }

    /// Saves what isn't saved yet and waits for it: for quitting.
    pub fn save_now(&self) -> Result<(), SaveError> {
        self.shared.write()
    }

    /// Why the last save failed, until one succeeds. The next change tries again.
    pub fn last_error(&self) -> Option<String> {
        self.shared.state().last_error.clone()
    }
}

impl Drop for Store {
    fn drop(&mut self) {
        self.shared.state().closing = true;
        self.shared.changed.notify_all();
        if let Some(writer) = self.writer.take() {
            let _ = writer.join();
        }
    }
}

impl Shared {
    /// A change that panicked leaves the workspace as far as it got, as it would without a lock.
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The writer thread: waits for a change, then for quiet, then saves.
    fn save_after_changes(&self, delay: Duration) {
        let mut seen = 0;
        loop {
            let mut state = self
                .changed
                .wait_while(self.state(), |s| s.generation == seen && !s.closing)
                .unwrap_or_else(PoisonError::into_inner);
            for _ in 0..MAX_DELAYS {
                seen = state.generation;
                state = self
                    .changed
                    .wait_timeout_while(state, delay, |s| s.generation == seen && !s.closing)
                    .unwrap_or_else(PoisonError::into_inner)
                    .0;
                if state.closing || state.generation == seen {
                    break;
                }
            }
            seen = state.generation;
            let closing = state.closing;
            drop(state);
            // Kept for `last_error`.
            let _ = self.write();
            if closing {
                return;
            }
        }
    }

    /// Writes the newest workspace, unless it is on disk already.
    fn write(&self) -> Result<(), SaveError> {
        let mut written = self.written.lock().unwrap_or_else(PoisonError::into_inner);
        let state = self.state();
        let (workspace, generation) = (Arc::clone(&state.workspace), state.generation);
        drop(state);
        if generation == *written {
            return Ok(());
        }
        let result = file::save(&self.root, &workspace);
        let mut state = self.state();
        match &result {
            Ok(()) => {
                *written = generation;
                state.last_error = None;
            }
            Err(error) => state.last_error = Some(error.to_string()),
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use clawban_domain::board::{Board, BoardSection};
    use clawban_domain::card::Card;
    use clawban_domain::ids::{BoardId, CardId, ColumnId, SectionId};
    use clawban_domain::time::SystemClock;

    use super::*;
    use crate::testing::NOW;
    use crate::workspace::Shared;

    /// Longer than any test runs: only a save that doesn't wait can beat it.
    const NEVER: Duration = Duration::from_secs(3600);

    fn root(dir: &tempfile::TempDir) -> DataRoot {
        DataRoot::new(dir.path().join("data")).unwrap()
    }

    fn open(root: &DataRoot, delay: Duration) -> (Store, Found) {
        let locked = LockedRoot::acquire(root.clone()).unwrap();
        Store::open_with_delay(locked, &SystemClock, delay).unwrap()
    }

    fn add(store: &Store, n: u8) {
        store.update(|w| {
            let id = BoardId::from_bytes([n; 16]);
            w.boards
                .push(Board::new(id, format!("Board {n}"), vec![], NOW));
        });
    }

    fn on_disk(root: &DataRoot) -> usize {
        let Ok(bytes) = std::fs::read(root.workspace()) else {
            return 0;
        };
        let file: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        file["boards"].as_array().unwrap().len()
    }

    #[test]
    fn a_change_is_saved_by_itself_after_the_delay() {
        let dir = tempfile::tempdir().unwrap();
        let root = root(&dir);
        let (store, found) = open(&root, Duration::from_millis(1));
        assert_eq!(found, Found::Nothing);
        assert!(!root.workspace().exists(), "opening writes nothing");
        add(&store, 1);
        // Gives up after ten seconds, on a machine that is far too busy.
        let saved = (0..1000).any(|_| {
            std::thread::sleep(Duration::from_millis(10));
            on_disk(&root) == 1
        });
        assert!(saved);
    }

    #[test]
    fn save_now_does_not_wait_and_dropping_saves_the_rest() {
        let dir = tempfile::tempdir().unwrap();
        let root = root(&dir);
        let (store, _) = open(&root, NEVER);
        add(&store, 1);
        assert_eq!(on_disk(&root), 0);
        store.save_now().unwrap();
        assert_eq!(on_disk(&root), 1);
        add(&store, 2);
        drop(store);
        assert_eq!(on_disk(&root), 2);
        let (store, found) = open(&root, NEVER);
        assert_eq!(found, Found::Current);
        assert_eq!(store.snapshot().boards.len(), 2);
    }

    #[test]
    fn a_snapshot_stays_as_it_was() {
        let dir = tempfile::tempdir().unwrap();
        let (store, _) = open(&root(&dir), NEVER);
        add(&store, 1);
        let before = store.snapshot();
        add(&store, 2);
        assert_eq!((before.boards.len(), store.snapshot().boards.len()), (1, 2));
    }

    /// Many boards, a held snapshot, and one card edited: the other boards stay the very same.
    #[test]
    fn an_update_copies_only_the_board_it_touches() {
        let dir = tempfile::tempdir().unwrap();
        let (store, _) = open(&root(&dir), NEVER);
        let board = |n: u8| BoardId::from_bytes([n; 16]);
        let card = |on: u8, n: u8| {
            let mut id = [on; 16];
            id[0] = n;
            CardId::from_bytes(id)
        };
        let column = ColumnId::from_bytes([0; 16]);
        store.update(|w| {
            for on in 0..50 {
                w.boards.push(Board::new(board(on), "Board", vec![], NOW));
                w.missions.insert(board(on), vec![].into());
                w.linear_sync.insert(board(on), Shared::default());
                for n in 0..40 {
                    w.cards
                        .push(Card::new(card(on, n), board(on), column, "Card", NOW));
                }
            }
        });
        let held = store.snapshot();
        let whole = Arc::as_ptr(&held);
        store.update(|w| w.cards.edit(card(9, 3), |c| c.title = "New".into()));
        let now = store.snapshot();
        assert_ne!(whole, Arc::as_ptr(&now));
        assert_eq!(held.cards.get(card(9, 3)).unwrap().title, "Card");
        assert_eq!(now.cards.get(card(9, 3)).unwrap().title, "New");
        for on in 0..50 {
            let id = board(on);
            let address = |w: &Workspace| std::ptr::from_ref(w.boards.get(id).unwrap());
            assert_eq!(address(&held), address(&now));
            assert!(held.missions[&id].is_same(&now.missions[&id]));
            assert!(held.linear_sync[&id].is_same(&now.linear_sync[&id]));
            let cards = |w: &Workspace| w.cards.on(id).as_ptr();
            assert_eq!(cards(&held) == cards(&now), on != 9, "board {on}");
        }
    }

    #[test]
    fn the_newest_change_wins_whoever_saves() {
        let dir = tempfile::tempdir().unwrap();
        let root = root(&dir);
        let (store, _) = open(&root, Duration::ZERO);
        std::thread::scope(|threads| {
            for _ in 0..4 {
                threads.spawn(|| {
                    for _ in 0..10 {
                        store.update(|w| {
                            w.sections.push(BoardSection {
                                id: SectionId::from_bytes([0; 16]),
                                name: w.sections.len().to_string(),
                                sort_order: 0.0,
                            });
                        });
                        store.save_now().unwrap();
                    }
                });
            }
        });
        drop(store);
        let (store, _) = open(&root, NEVER);
        assert_eq!(store.snapshot().sections.len(), 40);
    }

    #[test]
    fn a_failed_save_is_told_and_tried_again() {
        let dir = tempfile::tempdir().unwrap();
        let root = root(&dir);
        let (store, _) = open(&root, NEVER);
        // A full folder can't be replaced by a file.
        std::fs::create_dir_all(root.workspace().join("inside")).unwrap();
        add(&store, 1);
        store.save_now().unwrap_err();
        assert!(store.last_error().unwrap().contains("workspace.json"));
        std::fs::remove_dir_all(root.workspace()).unwrap();
        store.save_now().unwrap();
        assert_eq!(store.last_error(), None);
        assert_eq!(on_disk(&root), 1);
    }

    #[test]
    fn a_folder_whose_file_cannot_be_read_is_never_written() {
        let dir = tempfile::tempdir().unwrap();
        let root = root(&dir);
        root.create().unwrap();
        std::fs::write(root.workspace(), "broken").unwrap();
        let locked = LockedRoot::acquire(root.clone()).unwrap();
        let error = Store::open(locked, &SystemClock).unwrap_err();
        assert!(matches!(
            error,
            OpenError::Load(LoadError::Unreadable { .. })
        ));
        assert_eq!(std::fs::read(root.workspace()).unwrap(), b"broken");
    }
}
