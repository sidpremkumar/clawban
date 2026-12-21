//! Child processes, and the allow-listed environment they start with.

use std::ffi::OsString;

/// The variables a child process may inherit. Everything else, tokens included, stays out.
const INHERITED: &[&str] = &[
    "HOME",
    "LANG",
    "LC_ALL",
    "LOGNAME",
    "PATH",
    "SHELL",
    "SSH_AUTH_SOCK",
    "TMPDIR",
    "USER",
];

/// This process's values for the variables a child may inherit.
#[expect(
    clippy::disallowed_methods,
    reason = "builds the child environment allow-list"
)]
pub fn inherited_env() -> Vec<(&'static str, OsString)> {
    INHERITED
        .iter()
        .filter_map(|name| Some((*name, std::env::var_os(name)?)))
        .collect()
}
