//! Starting one process and seeing it to its end: both streams are read as they fill, and a process that runs too long
//! or prints too much is ended with SIGTERM, then SIGKILL, together with everything it started.

use std::ffi::OsString;
use std::io::{Read, Write};
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use rustix::io::{Errno, retry_on_intr};
use rustix::process::{
    Pid, Signal, WaitId, WaitIdOptions, kill_process_group, test_kill_process_group, waitid,
};

use super::{Invocation, Output, ProcessError};

/// How long to read on after a normal exit, when something the process started still holds its streams.
const DRAIN_AFTER_EXIT: Duration = Duration::from_secs(2);
/// The same after it was ended: its streams say little by then.
const DRAIN_AFTER_KILL: Duration = Duration::from_millis(50);

/// Why the wait for a process stopped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stop {
    Exited,
    TooLarge,
}

/// `program`, which has to be a path [`super::tool`] approved, ready to start. It leads a process group of its own, for
/// [`end_group`].
#[expect(
    clippy::disallowed_methods,
    reason = "the one place that starts processes"
)]
pub(super) fn command(
    program: &Path,
    invocation: &Invocation,
    env: &[(&'static str, OsString)],
) -> Command {
    let mut command = Command::new(program);
    command
        .args(&invocation.args)
        .env_clear()
        .envs(env.iter().map(|(name, value)| (name, value)))
        .envs(invocation.env.iter().map(|(name, value)| (name, value)))
        .stdin(match invocation.stdin {
            Some(_) => Stdio::piped(),
            None => Stdio::null(),
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0);
    if let Some(folder) = &invocation.folder {
        command.current_dir(folder);
    }
    command
}

/// Runs a program to its end.
pub(super) fn run(
    program: &Path,
    invocation: &Invocation,
    env: &[(&'static str, OsString)],
    kill_grace: Duration,
) -> Result<Output, ProcessError> {
    run_waiting(program, invocation, env, kill_grace, wait_for_exit)
}

/// Blocks until `pid` has exited. Leaves it to be reaped, so its id can't be reused while it may still be signalled.
pub(super) fn wait_for_exit(pid: Pid) -> Result<(), Errno> {
    let options = WaitIdOptions::EXITED | WaitIdOptions::NOWAIT;
    waitid(WaitId::Pid(pid), options).map(|_| ())
}

/// Whether `pid` has exited. Leaves it to be reaped, as [`wait_for_exit`] does.
pub(super) fn has_exited(pid: Pid) -> Result<bool, Errno> {
    let options = WaitIdOptions::EXITED | WaitIdOptions::NOWAIT | WaitIdOptions::NOHANG;
    retry_on_intr(|| waitid(WaitId::Pid(pid), options)).map(|status| status.is_some())
}

/// [`run`], told by `wait` when the process has exited.
pub(super) fn run_waiting(
    program: &Path,
    invocation: &Invocation,
    env: &[(&'static str, OsString)],
    kill_grace: Duration,
    wait: impl Fn(Pid) -> Result<(), Errno> + Send + 'static,
) -> Result<Output, ProcessError> {
    let tool = invocation.tool;
    let cannot_start = |error: std::io::Error| ProcessError::Start {
        tool,
        reason: error.to_string(),
    };
    let mut command = command(program, invocation, env);
    let mut child = command.spawn().map_err(cannot_start)?;

    let (stop, stopped) = mpsc::channel();
    // Nothing is sent here: it disconnects once both readers are done.
    let (reading, all_read) = mpsc::channel();
    let limit = invocation.output_limit;
    let stdout = collect(child.stdout.take(), limit, stop.clone(), reading.clone());
    let stderr = collect(child.stderr.take(), limit, stop.clone(), reading);
    if let (Some(mut pipe), Some(bytes)) = (child.stdin.take(), invocation.stdin.clone()) {
        // A process that exits without reading it all closes the pipe, which is its own business.
        thread::spawn(move || pipe.write_all(&bytes).is_ok());
    }
    let pid = Pid::from_child(&child);
    // `stop` itself stays here: were every sender gone after a failed wait, the timeout would be cut short.
    let exited = stop.clone();
    thread::spawn(move || {
        loop {
            match wait(pid) {
                Ok(()) => {
                    let _ = exited.send(Stop::Exited);
                    return;
                }
                Err(Errno::INTR) => {}
                // Whether it exited is unknown, so the timeout decides.
                Err(_) => return,
            }
        }
    });

    let first = stopped.recv_timeout(invocation.timeout);
    if first != Ok(Stop::Exited) {
        end_group(pid, kill_grace);
    }
    let status = child.wait().map_err(cannot_start)?;
    let drain = match first {
        Ok(Stop::Exited) => DRAIN_AFTER_EXIT,
        _ => DRAIN_AFTER_KILL,
    };
    let _ = all_read.recv_timeout(drain);
    let output = Output {
        status: status.code(),
        stdout: take(&stdout),
        stderr: take(&stderr),
    };
    if first == Ok(Stop::TooLarge) || stopped.try_iter().any(|s| s == Stop::TooLarge) {
        return Err(ProcessError::OutputTooLarge { tool, limit });
    }
    if first.is_err() {
        return Err(ProcessError::TimedOut {
            tool,
            after: invocation.timeout,
            partial: Box::new(output),
        });
    }
    Ok(output)
}

/// Ends the process group `leader` leads: SIGTERM, then SIGKILL to whatever is left of it after `grace`. `leader` must not
/// have been reaped yet, so the id is still its own.
pub(super) fn end_group(leader: Pid, grace: Duration) {
    let step = Duration::from_millis(10);
    let mut waited = Duration::ZERO;
    let _ = kill_process_group(leader, Signal::TERM);
    // Fails once nothing in the group is running; on macOS an exited process that isn't reaped doesn't count.
    while waited < grace && test_kill_process_group(leader).is_ok() {
        thread::sleep(step);
        waited += step;
    }
    let _ = kill_process_group(leader, Signal::KILL);
}

/// Ends the group a process leads with [`end_group`] and reaps the process, once this goes out of scope: on an early
/// return and a panic too. The process must not have been reaped before.
pub(super) struct EndsGroup<'a> {
    leader: &'a mut Child,
    grace: Duration,
}

impl<'a> EndsGroup<'a> {
    pub(super) fn new(leader: &'a mut Child, grace: Duration) -> Self {
        Self { leader, grace }
    }
}

impl Drop for EndsGroup<'_> {
    fn drop(&mut self) {
        end_group(Pid::from_child(self.leader), self.grace);
        // `Child` keeps the status, and a failed wait fails again for whoever asks for it.
        let _ = self.leader.wait();
    }
}

type Collected = Arc<Mutex<Vec<u8>>>;

/// Reads `pipe` to its end on a thread of its own, or until it holds more than `limit`. The thread outlives the call
/// when something the process started keeps the pipe open.
fn collect(
    pipe: Option<impl Read + Send + 'static>,
    limit: usize,
    stop: Sender<Stop>,
    reading: Sender<()>,
) -> Collected {
    let collected = Collected::default();
    let Some(mut pipe) = pipe else {
        return collected;
    };
    let into = Arc::clone(&collected);
    thread::spawn(move || {
        let _reading = reading;
        let mut buffer = vec![0; 64 * 1024];
        loop {
            let read = match pipe.read(&mut buffer) {
                Ok(0) => return,
                Ok(read) => read,
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => return,
            };
            let mut into = into.lock().unwrap_or_else(PoisonError::into_inner);
            if into.len() + read > limit {
                let _ = stop.send(Stop::TooLarge);
                return;
            }
            into.extend_from_slice(&buffer[..read]);
        }
    });
    collected
}

fn take(collected: &Collected) -> Vec<u8> {
    std::mem::take(&mut *collected.lock().unwrap_or_else(PoisonError::into_inner))
}
