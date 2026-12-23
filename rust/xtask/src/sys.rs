//! Process, environment and clock primitives for `clawban-xtask`.
//!
//! This is the single source file in `xtask/` listed in `rust/AGENTS.md`'s banned-call allow-list.

use std::ffi::OsStr;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

#[expect(
    clippy::disallowed_methods,
    reason = "xtask CLI reads env vars at its single system boundary"
)]
pub fn env_var(key: &str) -> Option<String> {
    std::env::var(key).ok()
}

#[expect(
    clippy::disallowed_methods,
    reason = "xtask CLI reads wall-clock UTC time for JWTs, cert expiry and TestFlight polling"
)]
pub fn now_unix_secs() -> i64 {
    match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(d) => i64::try_from(d.as_secs()).unwrap_or(i64::MAX),
        Err(e) => -i64::try_from(e.duration().as_secs()).unwrap_or(0),
    }
}

#[expect(
    clippy::disallowed_methods,
    reason = "xtask CLI invokes git, gh, security, openssl, codesign, xcrun and cargo"
)]
pub fn command(program: impl AsRef<OsStr>) -> Command {
    Command::new(program)
}

pub fn run_capture<S: AsRef<OsStr>>(
    program: &str,
    args: &[S],
    cwd: Option<&Path>,
    stdin_bytes: Option<&[u8]>,
) -> Result<Output, String> {
    let mut cmd = command(program);
    cmd.args(args).stdout(Stdio::piped()).stderr(Stdio::piped());
    if let Some(dir) = cwd {
        cmd.current_dir(dir);
    }
    if stdin_bytes.is_some() {
        cmd.stdin(Stdio::piped());
    } else {
        cmd.stdin(Stdio::null());
    }
    let mut child = cmd.spawn().map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            format!("{program} not found")
        } else {
            format!("failed to start {program}: {e}")
        }
    })?;
    if let Some(bytes) = stdin_bytes
        && let Some(mut stdin) = child.stdin.take()
    {
        let _ = stdin.write_all(bytes);
    }
    child
        .wait_with_output()
        .map_err(|e| format!("failed waiting for {program}: {e}"))
}
