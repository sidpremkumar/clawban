//! Where the pane reads: this Mac's `~/.t3`, or an invented one. Neither is ever written to by a read.

use std::collections::HashMap;
use std::fs;
use std::io;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use clawban_domain::card::agent::AgentStatus;
use clawban_domain::ids::{ProjectId, ThreadId};
use clawban_domain::secrets::Redacted;
use clawban_domain::time::{Clock, SystemClock, Timestamp};
use clawban_integrations::http::{HttpClient, HttpError, Request, Response, UreqClient};
use clawban_integrations::process::SystemRunner;
use clawban_integrations::rex::redact::Redactor;
use clawban_integrations::t3::cli::Cli;
use clawban_integrations::t3::db::sample::{Layout, SAMPLE_NOW, SampleError, SampleHome};
use clawban_integrations::t3::db::threads::ThreadRow;
use clawban_integrations::t3::db::{Database, DbError};
use clawban_integrations::t3::paths::T3Paths;
use clawban_integrations::t3::requests::PendingRequest;
use clawban_integrations::t3::server::{Connection, Server, TokenStore};
use clawban_integrations::t3::transcript::{ThreadItem, TranscriptReader};

/// Why there is nothing to show.
#[derive(Debug, thiserror::Error)]
pub enum Trouble {
    #[error("T3 Code isn't installed")]
    NotInstalled,
    #[error(transparent)]
    Database(#[from] DbError),
    #[error("the sample can't be built: {0}")]
    Sample(#[from] SampleError),
}

/// Which T3 an invented home folder has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sample {
    Working,
    /// The threads are there, but T3 doesn't run.
    ServerDown,
    /// T3 changed its database.
    Drifted,
    NoDatabase,
    NotInstalled,
}

/// The threads, and how T3 is doing.
pub struct Overview {
    /// Last active first.
    pub threads: Vec<ThreadRow>,
    pub projects: HashMap<ProjectId, String>,
    pub server: Connection,
    pub now: Timestamp,
}

/// One thread, as read when it was opened.
pub struct Opened {
    pub items: Vec<ThreadItem>,
    pub latest_run: Option<AgentStatus>,
    /// Oldest first.
    pub requests: Vec<PendingRequest>,
}

/// A T3 to read.
pub struct Source {
    server: Server,
    /// Deleted with this value.
    _folder: Option<SampleHome>,
}

impl Source {
    /// This Mac's T3.
    pub fn live() -> Self {
        let paths = T3Paths::of_user(SystemRunner::new().home());
        Self::new(paths, Arc::new(UreqClient::new()), Arc::new(SystemClock))
    }

    pub fn sample(sample: Sample) -> Result<Self, Trouble> {
        let layout = match sample {
            Sample::Drifted => Layout::Drifted,
            _ => Layout::Current,
        };
        let folder = SampleHome::build(layout)?;
        let paths = match sample {
            Sample::NoDatabase | Sample::NotInstalled => {
                T3Paths::new(folder.paths().caches().join("another-home"))
            }
            _ => folder.paths(),
        };
        prepare(sample, &paths).map_err(SampleError::from)?;
        let source = Self::new(paths, Arc::new(SampleHttp), Arc::new(SampleClock));
        Ok(Self {
            _folder: Some(folder),
            ..source
        })
    }

    fn new(paths: T3Paths, http: Arc<dyn HttpClient>, clock: Arc<dyn Clock>) -> Self {
        let server = Server {
            database: Arc::new(Database::new(paths.database(), Arc::clone(&clock))),
            paths,
            http,
            tokens: Arc::new(NoToken),
            cli: Cli::new(Arc::new(SystemRunner::new())),
            clock,
            pause: Arc::new(std::thread::sleep),
        };
        Self {
            server,
            _folder: None,
        }
    }

    pub fn cli(&self) -> &Cli {
        &self.server.cli
    }

    pub fn database(&self) -> &Database {
        &self.server.database
    }

    /// Checks the database's layout, then lists its threads.
    pub fn overview(&self) -> Result<Overview, Trouble> {
        let database = self.database();
        database.schema_check().map_err(|error| match error {
            DbError::Missing(_) if !self.server.paths.launcher().exists() => Trouble::NotInstalled,
            error => error.into(),
        })?;
        let projects = database.projects()?;
        Ok(Overview {
            threads: database.threads()?,
            projects: projects.into_iter().map(|p| (p.id, p.title)).collect(),
            server: self.server.check(),
            now: self.server.clock.now().into(),
        })
    }

    pub fn open(&self, thread: &ThreadId) -> Result<Opened, DbError> {
        // It has none of the user's keys to look for, only what the well-known kinds of token look like.
        let redactor = Arc::<Redactor>::default();
        let requests = self.database().waiting_requests(thread, &redactor)?;
        let mut reader = TranscriptReader::new(thread.clone(), redactor);
        let batch = reader.read(self.database(), &self.server.paths.attachments())?;
        Ok(Opened {
            items: batch.items,
            latest_run: batch.latest_run,
            requests,
        })
    }
}

/// Adds the files around the sample's database that tell its scenes apart.
fn prepare(sample: Sample, paths: &T3Paths) -> io::Result<()> {
    let write = |path: std::path::PathBuf, text: &str| {
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        fs::write(path, text)
    };
    match sample {
        Sample::Working => write(paths.server_runtime(), r#"{"port":3773}"#),
        Sample::NoDatabase => write(paths.launcher(), ""),
        Sample::ServerDown | Sample::Drifted | Sample::NotInstalled => Ok(()),
    }
}

/// The Workbench has no token of its own and never reads the app's. What it sends isn't one, so T3 turns it down: enough
/// to learn that it runs.
struct NoToken;

impl TokenStore for NoToken {
    fn load(&self) -> Option<Redacted<String>> {
        Some(Redacted::new("none".to_owned()))
    }

    fn save(&self, _: &Redacted<String>) -> Result<(), String> {
        Err("the Workbench keeps no token".to_owned())
    }
}

/// The sample's T3 server. It knows no token.
struct SampleHttp;

impl HttpClient for SampleHttp {
    fn send(&self, _: &Request) -> Result<Response, HttpError> {
        Ok(Response {
            status: 200,
            headers: Vec::new(),
            body: br#"{"authenticated":false}"#.to_vec(),
        })
    }
}

/// Always the same moment, so a picture of a scene stays the same.
struct SampleClock;

impl Clock for SampleClock {
    fn now(&self) -> SystemTime {
        let millis = SAMPLE_NOW.unix_millis().try_into().unwrap_or_default();
        UNIX_EPOCH + Duration::from_millis(millis)
    }

    fn instant(&self) -> Instant {
        SystemClock.instant()
    }
}
