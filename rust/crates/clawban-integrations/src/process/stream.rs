//! Reading a process's lines as it prints them, for one that runs until it's told to stop.

use std::io::Read;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread;
use std::time::Duration;

use rustix::process::Pid;

use super::spawn::end_group;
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
    mut command: Command,
    tool: Tool,
    mut lines: Lines<'_>,
    cancel: &CancelToken,
    kill_grace: Duration,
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
    let mut printed = false;
    let mut left = None;
    loop {
        if cancel.is_cancelled() {
            break;
        }
        match chunks.recv_timeout(LOOK) {
            Ok(chunk) => {
                printed = true;
                lines.push(&chunk);
            }
            Err(RecvTimeoutError::Disconnected) => break,
            // Something it started may still hold the stream open; its own end is what counts.
            Err(RecvTimeoutError::Timeout) if left.is_some() => break,
            // Looks once more after its end: its last words may still be on their way from the reading thread.
            Err(RecvTimeoutError::Timeout) => left = child.try_wait().map_err(cannot_start)?,
        }
    }
    lines.finish();
    let status = match left {
        Some(status) => status,
        None => end(&mut child, cancel, kill_grace).map_err(cannot_start)?,
    };
    Ok(StreamEnd {
        status: status.code(),
        printed,
    })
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

/// Sees `child`, not reaped yet, to its end. One that closed its stream gets as long to leave as one that was asked to.
fn end(child: &mut Child, cancel: &CancelToken, grace: Duration) -> std::io::Result<ExitStatus> {
    if !cancel.is_cancelled()
        && let Some(status) = leaves_within(child, grace)?
    {
        return Ok(status);
    }
    end_group(Pid::from_child(child), grace);
    child.wait()
}

fn leaves_within(child: &mut Child, patience: Duration) -> std::io::Result<Option<ExitStatus>> {
    let step = Duration::from_millis(10);
    let mut waited = Duration::ZERO;
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(Some(status));
        }
        if waited >= patience {
            return Ok(None);
        }
        thread::sleep(step);
        waited += step;
    }
}
