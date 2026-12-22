//! Whether this copy may act on the outside world.
//!
//! Boards imported from the shipped app name threads that app still watches. Two monitors over the same threads would
//! double every move, message and settle, so this copy stays quiet while the shipped one runs.

use std::ffi::OsStr;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use clawban_integrations::process::{Invocation, ProcessRunner, Tool};
use rustix::fs::{FlockOperation, Mode, OFlags, flock};
use rustix::io::Errno;
use rustix::process::{Pid, test_kill_process};

/// The shipped app's bundle id.
const BUNDLE_ID: &[u8] = b"com.sidpremkumar.clawban";

/// Where the open workspace came from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Origin {
    /// Made here.
    #[default]
    Own,
    /// Copied from the shipped app's data folder.
    ImportedFromReal,
}

/// Why nothing may be sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum LiveRefused {
    #[error(
        "These boards were imported from the shipped Clawban, and it has its data open. Quit it first, or both would \
         act on the same agents."
    )]
    DataInUse,
    #[error(
        "These boards were imported from the shipped Clawban, and it is running. Quit it first, or both would act on \
         the same agents."
    )]
    AppRunning,
}

/// Looks for the shipped app. Both answers are "yes" when it can't be told.
pub trait ShippedApp: Send + Sync {
    /// Another process holds the lock on its data folder. Asked before every act, so it has to be quick.
    fn holds_its_lock(&self) -> bool;
    /// A process with its bundle id runs.
    fn is_running(&self) -> bool;
}

/// Asks where the open workspace came from.
pub type AskOrigin = Arc<dyn Fn() -> Origin + Send + Sync>;

/// Leave to act on the outside world. It is asked again before each act: the shipped app can be opened, or its boards
/// imported, at any time.
#[derive(Clone)]
pub struct Permit {
    origin: AskOrigin,
    shipped: Arc<dyn ShippedApp>,
}

impl Permit {
    pub fn ask(origin: AskOrigin, shipped: Arc<dyn ShippedApp>) -> Result<Self, LiveRefused> {
        let permit = Self { origin, shipped };
        permit.check()?;
        permit.check_processes()?;
        Ok(permit)
    }

    fn is_shared(&self) -> bool {
        (self.origin)() == Origin::ImportedFromReal
    }

    /// Whether it still holds.
    pub fn check(&self) -> Result<(), LiveRefused> {
        if self.is_shared() && self.shipped.holds_its_lock() {
            return Err(LiveRefused::DataInUse);
        }
        Ok(())
    }

    /// The same by the running processes, which takes longer to find out.
    pub fn check_processes(&self) -> Result<(), LiveRefused> {
        if self.is_shared() && self.shipped.is_running() {
            return Err(LiveRefused::AppRunning);
        }
        Ok(())
    }
}

/// The shipped app on this machine.
pub struct InstalledApp {
    lock: PathBuf,
    runner: Arc<dyn ProcessRunner>,
}

impl InstalledApp {
    /// `support` is the user's `Library/Application Support`.
    pub fn new(support: &Path, runner: Arc<dyn ProcessRunner>) -> Self {
        Self {
            lock: support.join("Clawban").join("store.lock"),
            runner,
        }
    }
}

impl ShippedApp for InstalledApp {
    fn holds_its_lock(&self) -> bool {
        is_locked(&self.lock).unwrap_or(true)
    }

    fn is_running(&self) -> bool {
        // The programs of every process whose name starts with Clawban.
        let find = Invocation::new(
            Tool::Lsof,
            ["-w", "-c", "Clawban", "-a", "-d", "txt", "-Fn"],
        );
        match self.runner.run(&find) {
            // It fails without a word when there is no such process.
            Ok(output) if !output.is_success() => !output.stderr_text().trim().is_empty(),
            Ok(output) => {
                let text = output.stdout_text();
                let files = text.lines().filter_map(|line| line.strip_prefix('n'));
                files.filter_map(app_of).any(|app| is_shipped(&app))
            }
            Err(_) => true,
        }
    }
}

/// Whether another process has the file locked. The owner leaves its process id in the file. The lock itself is tried
/// only when that process is alive or there is no id, and let go at once: held a moment at the wrong time, it would
/// keep the app from starting.
fn is_locked(file: &Path) -> io::Result<bool> {
    let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::NONBLOCK;
    let mut file = match rustix::fs::open(file, flags, Mode::empty()) {
        Ok(file) => fs::File::from(file),
        Err(Errno::NOENT) => return Ok(false),
        Err(error) => return Err(error.into()),
    };
    let mut note = String::new();
    file.read_to_string(&mut note)?;
    let owner = note.trim().parse().ok().and_then(Pid::from_raw);
    if owner.is_some_and(|pid| test_kill_process(pid) == Err(Errno::SRCH)) {
        return Ok(false);
    }
    match flock(&file, FlockOperation::NonBlockingLockShared) {
        Ok(()) => {
            flock(&file, FlockOperation::Unlock)?;
            Ok(false)
        }
        Err(Errno::WOULDBLOCK) => Ok(true),
        Err(error) => Err(error.into()),
    }
}

/// The app a program is the main executable of.
fn app_of(program: &str) -> Option<PathBuf> {
    let folder = Path::new(program).parent()?;
    let contents = folder.parent()?;
    let is_main = folder.file_name() == Some(OsStr::new("MacOS"))
        && contents.file_name() == Some(OsStr::new("Contents"));
    is_main.then(|| contents.parent().map(Path::to_owned))?
}

/// The bundle id stands in `Info.plist` as plain text, whether the list is written as XML or packed.
fn is_shipped(app: &Path) -> bool {
    let Ok(info) = fs::read(app.join("Contents/Info.plist")) else {
        return true;
    };
    info.windows(BUNDLE_ID.len() + 1).any(|found| {
        // Not the start of a longer id.
        found.starts_with(BUNDLE_ID) && !matches!(found[BUNDLE_ID.len()], b'.' | b'-' | b'a'..=b'z')
    })
}
