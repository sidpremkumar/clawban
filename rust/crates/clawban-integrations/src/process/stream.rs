//! Reading a process's lines as it prints them, for one that runs until it's told to stop.

use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread;
use std::time::Duration;

use rustix::io::Errno;
use rustix::process::Pid;

use super::spawn::{EndsGroup, has_exited};
use super::{Invocation, ProcessError, Tool};
use crate::poller::CancelToken;

/// How often to look whether it was cancelled, or ended while something it started holds its stream.
const LOOK: Duration = Duration::from_millis(50);
/// Chunks that may wait to be handled before the process has to.
const BACKLOG: usize = 16;

/// How a stream came to its end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StreamEnd {
    /// The process's exit status. `None` when a signal ended it.
    pub status: Option<i32>,
    /// It printed something.
    pub printed: bool,
}

/// Starts processes and hands over their stdout line by line.
pub trait ProcessStreamer: Send + Sync {
    /// Gives `on_line` each line `invocation` prints, without its newline, until the process ends or `cancel` ends it.
    /// However it comes to an end, everything the process started ends with it.
    /// What it printed after its last newline counts as a line once the stream ends. A line over `longest_line` bytes is
    /// dropped whole. The invocation's stdin, timeout and output limit don't apply, and its stderr is ignored.
    fn stream(
        &self,
        invocation: &Invocation,
        longest_line: usize,
        cancel: &CancelToken,
        on_line: &mut dyn FnMut(&[u8]),
    ) -> Result<StreamEnd, ProcessError>;
}

/// Cuts what a process prints into lines.
pub(super) struct Lines<'a> {
    longest: usize,
    on_line: &'a mut dyn FnMut(&[u8]),
    line: Vec<u8>,
    is_too_long: bool,
}

impl<'a> Lines<'a> {
    pub(super) fn new(longest: usize, on_line: &'a mut dyn FnMut(&[u8])) -> Self {
        Self {
            longest,
            on_line,
            line: Vec::new(),
            is_too_long: false,
        }
    }

    pub(super) fn push(&mut self, chunk: &[u8]) {
        for piece in chunk.split_inclusive(|byte| *byte == b'\n') {
            let (text, ends) = match piece {
                [text @ .., b'\n'] => (text, true),
                text => (text, false),
            };
            if self.line.len() + text.len() > self.longest {
                self.is_too_long = true;
                self.line = Vec::new();
            }
            if !self.is_too_long {
                self.line.extend_from_slice(text);
            }
            if ends {
                if !self.is_too_long && !self.line.is_empty() {
                    (self.on_line)(&self.line);
                }
                self.is_too_long = false;
                self.line.clear();
            }
        }
    }

    /// Hands over what came after the last newline.
    pub(super) fn finish(self) {
        if !self.is_too_long && !self.line.is_empty() {
            (self.on_line)(&self.line);
        }
    }
}

/// Runs `command` until it ends or `cancel` ends it.
pub(super) fn run(
    command: Command,
    tool: Tool,
    lines: Lines<'_>,
    cancel: &CancelToken,
    kill_grace: Duration,
) -> Result<StreamEnd, ProcessError> {
    run_looking(command, tool, lines, cancel, kill_grace, has_exited)
}

/// [`run`], told by `look` whether the process has exited.
pub(super) fn run_looking(
    mut command: Command,
    tool: Tool,
    lines: Lines<'_>,
    cancel: &CancelToken,
    kill_grace: Duration,
    look: impl Fn(Pid) -> Result<bool, Errno>,
) -> Result<StreamEnd, ProcessError> {
    let cannot_start = |error: std::io::Error| ProcessError::Start {
        tool,
        reason: error.to_string(),
    };
    command.stdin(Stdio::null()).stderr(Stdio::null());
    if cancel.is_cancelled() {
        return Ok(StreamEnd {
            status: None,
            printed: false,
        });
    }
    let mut child = command.spawn().map_err(cannot_start)?;
    let chunks = read(child.stdout.take());
    let leader = Pid::from_child(&child);
    let followed = {
        let _ends = EndsGroup::new(&mut child, kill_grace);
        follow(&chunks, lines, cancel, kill_grace, || look(leader))
    };
    let printed = followed.map_err(|error| cannot_start(error.into()))?;
    // Reaped by now, so this only recalls how it ended.
    let status = child.wait().map_err(cannot_start)?;
    Ok(StreamEnd {
        status: status.code(),
        printed,
    })
}

/// Hands over the lines until the process is over or cancelled, and says whether there was any output. `has_exited` must
/// not reap the process: its group is still to be ended.
fn follow(
    chunks: &Receiver<Vec<u8>>,
    mut lines: Lines<'_>,
    cancel: &CancelToken,
    grace: Duration,
    has_exited: impl Fn() -> Result<bool, Errno>,
) -> Result<bool, Errno> {
    let mut printed = false;
    let mut exited = false;
    let mut closed = false;
    while !closed && !cancel.is_cancelled() {
        match chunks.recv_timeout(LOOK) {
            Ok(chunk) => {
                printed = true;
                lines.push(&chunk);
            }
            Err(RecvTimeoutError::Disconnected) => closed = true,
            // Something it started may still hold the stream open; its own end is what counts.
            Err(RecvTimeoutError::Timeout) if exited => break,
            // Looks once more after its end: its last words may still be on their way from the reading thread.
            Err(RecvTimeoutError::Timeout) => exited = has_exited()?,
        }
    }
    lines.finish();
    // One that closed its stream gets as long to leave as one that was asked to.
    if closed && !exited && !cancel.is_cancelled() {
        leaves_within(grace, has_exited)?;
    }
    Ok(printed)
}

/// Reads the stream on a thread of its own, which ends with the stream or once nobody takes the chunks.
fn read(pipe: Option<impl Read + Send + 'static>) -> Receiver<Vec<u8>> {
    let (send, chunks) = mpsc::sync_channel(BACKLOG);
    if let Some(mut pipe) = pipe {
        thread::spawn(move || {
            let mut buffer = vec![0; 16 * 1024];
            loop {
                match pipe.read(&mut buffer) {
                    Ok(0) => return,
                    Ok(read) if send.send(buffer[..read].to_vec()).is_err() => return,
                    Ok(_) => {}
                    Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
                    Err(_) => return,
                }
            }
        });
    }
    chunks
}

/// Waits for the process to exit, for as long as `patience`.
fn leaves_within(
    patience: Duration,
    has_exited: impl Fn() -> Result<bool, Errno>,
) -> Result<(), Errno> {
    let step = Duration::from_millis(10);
    let mut waited = Duration::ZERO;
    while !has_exited()? && waited < patience {
        thread::sleep(step);
        waited += step;
    }
    Ok(())
}
