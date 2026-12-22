//! What Clawban keeps on disk: the workspace, settings and secrets, their location, locking, atomic writes,
//! migrations and the import from the Swift app.
//!
//! May import `clawban-domain` only. Must not import integrations, the engine or Rune.
//!
//! Start with a [`paths::DataRoot`], lock it ([`lock::LockedRoot`]), and open a [`store::Store`] on it. A folder
//! without a workspace yet can be filled from the Swift app's data first ([`import_v1::import`]). In the Swift app's own folder that is a
//! [`takeover`].

pub mod atomic;
pub mod files;
pub mod import_v1;
pub mod lock;
pub mod migrate;
pub mod paths;
pub mod report;
pub mod secrets;
pub mod seed;
pub mod settings;
pub mod store;
pub mod takeover;
pub mod workspace;

mod decode;
#[cfg(test)]
mod testing;
