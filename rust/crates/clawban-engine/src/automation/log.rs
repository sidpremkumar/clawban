//! What happened, one line each, in the data folder's `logs/`, to find out later why a card is where it is.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use clawban_domain::time::{Clock, Timestamp};
use clawban_integrations::rex::private_files;
use clawban_store::paths::DataRoot;

use crate::engine::Engine;
use crate::events::{Errand, Event};

/// A log moves to `<name>.1` when it would grow over this.
const MOST_BYTES: u64 = 4 * 1024 * 1024;

/// One of the logs.
pub struct Log {
    file: PathBuf,
    clock: Arc<dyn Clock>,
}

impl Log {
    pub fn new(engine: &Engine, name: &str) -> Self {
        Self::at(engine.root(), engine.ports().clock.clone(), name)
    }

    pub(crate) fn at(root: &DataRoot, clock: Arc<dyn Clock>, name: &str) -> Self {
        Self {
            file: root.path().join("logs").join(name),
            clock,
        }
    }

    /// Adds a line. A log that can't be written never stops the work it is about.
    pub fn note(&self, line: &str) {
        self.note_at(self.clock.now().into(), line);
    }

    fn note_at(&self, at: Timestamp, line: &str) {
        let line = format!("{at} {}\n", line.replace(['\n', '\r'], " "));
        let _ = private_files::append(&self.file, line.as_bytes(), MOST_BYTES);
    }
}

/// `moves.log`: every move of a card, and what kept one from moving by itself.
pub struct MovesLog {
    log: Log,
    waiting: Arc<Mutex<Vec<(Timestamp, String)>>>,
}

impl MovesLog {
    /// Takes down every line from now on.
    pub fn new(engine: &Engine) -> Self {
        let waiting = Arc::<Mutex<Vec<_>>>::default();
        let heard = Arc::downgrade(&waiting);
        let clock = engine.ports().clock.clone();
        engine.listen(move |event| {
            let Some(waiting) = heard.upgrade() else {
                return false;
            };
            if let Event::Errand(Errand::LogMove(line)) = event {
                let mut waiting = waiting.lock().unwrap_or_else(PoisonError::into_inner);
                waiting.push((clock.now().into(), line.clone()));
            }
            true
        });
        Self {
            log: Log::new(engine, "moves.log"),
            waiting,
        }
    }

    /// Writes what was taken down. Not done at once, since whoever moves a card shouldn't wait for the disk.
    pub fn write(&self) {
        let mut waiting = self.waiting.lock().unwrap_or_else(PoisonError::into_inner);
        let lines = std::mem::take(&mut *waiting);
        drop(waiting);
        for (at, line) in lines {
            self.log.note_at(at, &line);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Rig;

    #[test]
    fn every_move_gets_a_line_in_the_data_folders_own_log() {
        let rig = Rig::new();
        let moves = MovesLog::new(&rig.engine);
        rig.engine.tell(Errand::LogMove(
            "Core: Fix\nit To Do → Done by you".to_owned(),
        ));
        moves.write();
        moves.write();
        let file = rig.root().path().join("logs/moves.log");
        let lines = std::fs::read_to_string(file).unwrap();
        let at = rig.engine.now();
        assert_eq!(lines, format!("{at} Core: Fix it To Do → Done by you\n"));
    }
}
