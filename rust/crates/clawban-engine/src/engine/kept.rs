//! A settings file held open: read at any time, written on another thread.

use std::sync::{Arc, Mutex};

use clawban_domain::time::Timestamp;
use clawban_store::paths::DataRoot;
use clawban_store::settings::{Saved, SettingsError, Stored};

use super::locked;

pub(super) struct Kept<T> {
    now: Mutex<Arc<T>>,
    /// The file and what is in it. Held while writing, so the newest value is always written last.
    file: Mutex<(Saved<T>, Arc<T>)>,
}

impl<T: Stored + Clone + PartialEq> Kept<T> {
    pub(super) fn load(root: &DataRoot, now: Timestamp) -> Result<Self, SettingsError> {
        let saved: Saved<T> = Saved::load(root, now)?;
        let value = Arc::new(saved.value.clone());
        Ok(Self {
            now: Mutex::new(Arc::clone(&value)),
            file: Mutex::new((saved, value)),
        })
    }

    pub(super) fn get(&self) -> Arc<T> {
        Arc::clone(&locked(&self.now))
    }

    pub(super) fn set(&self, value: T) {
        let mut now = locked(&self.now);
        if **now != value {
            *now = Arc::new(value);
        }
    }

    /// Writes the value, unless it is in the file already.
    pub(super) fn save(&self) -> Result<(), SettingsError> {
        let mut file = locked(&self.file);
        let value = self.get();
        if file.1 == value {
            return Ok(());
        }
        file.0.value = T::clone(&value);
        file.0.save()?;
        file.1 = value;
        Ok(())
    }
}
