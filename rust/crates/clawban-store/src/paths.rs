//! Where Clawban's data folder is. Dev builds never touch the shipped app's folder (rust/AGENTS.md).

use std::path::PathBuf;

/// The data folder `$CLAWBAN_HOME` names, if it is set and not empty.
#[expect(clippy::disallowed_methods, reason = "the one reader of CLAWBAN_HOME")]
pub fn home_override() -> Option<PathBuf> {
    std::env::var_os("CLAWBAN_HOME")
        .filter(|home| !home.is_empty())
        .map(PathBuf::from)
}
