//! What Clawban keeps on disk: the workspace, settings and secrets, their location, locking, atomic writes,
//! migrations and the import from the Swift app.
//!
//! May import `clawban-domain` only. Must not import integrations, the engine or Rune.

pub mod atomic;
pub mod import_v1;
pub mod lock;
pub mod migrate;
pub mod paths;
pub mod secrets;
pub mod settings;
pub mod workspace;
