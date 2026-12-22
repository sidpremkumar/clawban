//! Starting one process and seeing it to its end: both streams are read as they fill, and a process that runs too long
//! or prints too much is ended with SIGTERM, then SIGKILL.

use std::ffi::OsString;
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use rustix::process::{Pid, Signal, WaitId, WaitIdOptions, kill_process, waitid};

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

/// `program`, which has to be a path [`super::tool`] approved, ready to start.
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
        .stderr(Stdio::piped());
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
    thread::spawn(move || {
        // Leaves the child to be reaped below, so its pid can't be reused while it may still be signalled.
        let _ = waitid(
            WaitId::Pid(pid),
            WaitIdOptions::EXITED | WaitIdOptions::NOWAIT,
        );
        let _ = stop.send(Stop::Exited);
    });

    let first = stopped.recv_timeout(invocation.timeout);
    if first != Ok(Stop::Exited) {
        let _ = kill_process(pid, Signal::TERM);
        if !exits_within(&stopped, kill_grace) {
            let _ = kill_process(pid, Signal::KILL);
        }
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

fn exits_within(stopped: &Receiver<Stop>, patience: Duration) -> bool {
    loop {
        match stopped.recv_timeout(patience) {
            Ok(Stop::Exited) => return true,
            Ok(Stop::TooLarge) => {}
            Err(_) => return false,
        }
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
