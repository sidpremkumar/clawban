//! Engines that touch nothing but the folder they are given, for the tests and demos of the crates above this one, which
//! can't name the store. The ports are fakes, the clock is theirs, and the ids come from fixed seeds.

use std::path::Path;

use clawban_domain::ids::CanvasId;
use clawban_domain::time::Timestamp;
use clawban_store::files::{FileError, Files};
use clawban_store::import_v1::{self, ImportError};
use clawban_store::lock::LockedRoot;
use clawban_store::paths::DataRoot;
use clawban_store::seed::Seed;
use clawban_store::store::Store;
use clawban_store::workspace::Origin;

use crate::engine::{Engine, StartError};
use crate::ports::fakes::Fakes;

/// 2026-12-10 12:00 UTC, a while after everything on the demo's boards.
pub const NOW: Timestamp = Timestamp::from_unix(1_796_904_000);

const STORE: &[u8] = include_bytes!("../../clawban-store/tests/fixtures/demo-store.json");

/// The pages of the canvases on those boards.
const PAGES: [(&str, &str); 3] = [
    ("demo-board-handoff", include_str!("demo/handoff.html")),
    ("demo-offline-plan", include_str!("demo/offline-plan.html")),
    ("d66c81e739", include_str!("demo/export-plan.html")),
];

/// Why there is no demo.
#[derive(Debug, thiserror::Error)]
pub enum DemoError {
    #[error("can't use the demo's folder: {0}")]
    Folder(#[from] std::io::Error),
    #[error(transparent)]
    Root(#[from] clawban_store::paths::RootError),
    #[error(transparent)]
    Lock(#[from] clawban_store::lock::LockError),
    #[error("can't make the demo's boards: {0}")]
    Import(#[from] ImportError),
    #[error("can't write the demo's canvases: {0}")]
    Canvas(#[from] FileError),
    #[error(transparent)]
    Store(#[from] clawban_store::store::OpenError),
    #[error(transparent)]
    Engine(#[from] StartError),
}

fn lock(folder: &Path) -> Result<LockedRoot, DemoError> {
    // macOS keeps temporary folders behind a link.
    let root = DataRoot::new(folder.canonicalize()?)?;
    Ok(LockedRoot::acquire(root)?)
}

fn start(locked: LockedRoot, fakes: &Fakes) -> Result<Engine, DemoError> {
    let (store, _) = Store::open(locked, &*fakes.clock)?;
    Ok(Engine::with_seed(
        store,
        fakes.ports(),
        Seed::fixed([7; 16]),
    )?)
}

/// Puts the demo's boards in a folder that has none yet.
pub fn fill(locked: &LockedRoot) -> Result<(), DemoError> {
    let source = locked.root().path().join("demo-store.json");
    std::fs::write(&source, STORE)?;
    let imported = import_v1::import(locked, &source, NOW, Seed::fixed([1; 16]), Origin::Own);
    std::fs::remove_file(&source)?;
    imported?;
    let files = Files::new(locked.root().clone());
    for (id, page) in PAGES {
        files.write_canvas(&CanvasId::from(id), page)?;
    }
    Ok(())
}

/// An engine on the demo's boards, in a folder that has none yet.
pub fn open(folder: &Path, fakes: &Fakes) -> Result<Engine, DemoError> {
    let locked = lock(folder)?;
    fill(&locked)?;
    start(locked, fakes)
}

/// An engine on what the folder has: no boards, when it is new.
pub fn empty(folder: &Path, fakes: &Fakes) -> Result<Engine, DemoError> {
    start(lock(folder)?, fakes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_demo_stays_in_the_folder_it_is_given() {
        let dir = tempfile::tempdir().unwrap();
        let engine = open(dir.path(), &Fakes::at(NOW)).unwrap();
        assert!(!engine.view().boards().is_empty());
        assert_eq!(engine.root().path(), dir.path().canonicalize().unwrap());
        assert!(!dir.path().join("demo-store.json").exists());
    }

    #[test]
    fn every_canvas_has_its_page() {
        let dir = tempfile::tempdir().unwrap();
        let engine = open(dir.path(), &Fakes::at(NOW)).unwrap();
        let view = engine.view();
        let boards = view.boards();
        let canvases = boards.iter().flat_map(|board| &board.canvases);
        let ids: Vec<_> = canvases.map(|canvas| canvas.id.clone()).collect();
        assert_eq!(ids.len(), PAGES.len());
        for id in ids {
            assert!(engine.files().canvas_page(&id).unwrap().contains("<h2"));
        }
    }

    #[test]
    fn an_empty_one_has_no_boards() {
        let dir = tempfile::tempdir().unwrap();
        let engine = empty(dir.path(), &Fakes::at(NOW)).unwrap();
        assert!(engine.view().boards().is_empty());
    }

    #[test]
    fn the_shipped_apps_folder_is_refused() {
        let home = tempfile::tempdir().unwrap();
        let shipped = home.path().join("Library/Application Support/Clawban");
        std::fs::create_dir_all(&shipped).unwrap();
        assert!(matches!(
            open(&shipped, &Fakes::at(NOW)),
            Err(DemoError::Root(_))
        ));
        assert_eq!(std::fs::read_dir(&shipped).unwrap().count(), 0);
    }
}
