//! Calls to GitHub through the `gh` CLI and the user's own login: Clawban holds no GitHub token.

use std::ffi::OsString;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use clawban_domain::time::{Clock, Span, Timestamp};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use super::schedule;
use super::wire::RateLimit;
use crate::process::{Invocation, Output, ProcessError, ProcessRunner, Tool};
use clawban_domain::pr::ids::RepoId;

/// How long to leave `gh` alone while it isn't installed or signed in.
const RECHECK: Span = Span::minutes(10);
/// Most characters of a failure to keep.
const MESSAGE_LIMIT: usize = 400;

/// Why GitHub gave no answer.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum GhError {
    #[error("The GitHub CLI (gh) isn't installed.")]
    NotInstalled,
    #[error("The GitHub CLI (gh) isn't signed in.")]
    NotLoggedIn,
    #[error("GitHub's rate limit is used up. Clawban asks again after {until}.")]
    RateLimited { until: Timestamp },
    #[error("GitHub has nothing there, or you can't see it.")]
    NotFound,
    #[error("GitHub took too long to answer.")]
    TimedOut,
    /// What `gh` or GitHub said.
    #[error("{0}")]
    Failed(String),
    #[error("GitHub answered with something Clawban can't read.")]
    Unreadable,
}

/// A GraphQL variable. A value is never part of the query text.
#[derive(Clone, Copy, Debug)]
pub(super) enum Var<'a> {
    Text(&'a str, &'a str),
    Number(&'a str, u64),
}

/// The variables naming a repository.
pub(super) fn repo_vars(repo: &RepoId) -> [Var<'_>; 2] {
    [
        Var::Text("owner", repo.owner()),
        Var::Text("name", repo.name()),
    ]
}

/// What a query gave. GitHub can answer one part of it and refuse another.
#[derive(Debug)]
pub(super) struct Answer<T> {
    pub data: T,
    /// Why part of it is missing.
    pub refused: Option<GhError>,
}

impl<T> Answer<T> {
    /// Why something asked for isn't in the data.
    pub fn missing(&self) -> GhError {
        self.refused.clone().unwrap_or(GhError::NotFound)
    }

    /// The data, unless GitHub refused any of it.
    pub fn whole(self) -> Result<T, GhError> {
        match self.refused {
            Some(why) => Err(why),
            None => Ok(self.data),
        }
    }
}

#[derive(Deserialize)]
struct Envelope<T> {
    data: Option<T>,
    #[serde(default)]
    errors: Vec<Refusal>,
}

#[derive(Deserialize)]
struct Refusal {
    #[serde(rename = "type")]
    kind: Option<String>,
    #[serde(default)]
    message: String,
}

#[derive(Clone, Debug)]
struct Pause {
    until: Timestamp,
    why: GhError,
}

/// Runs `gh`. Share one: a rate limit found by any call holds back all polling.
///
/// Every call blocks until `gh` ends, so make it off the UI thread.
pub struct Client {
    runner: Arc<dyn ProcessRunner>,
    clock: Arc<dyn Clock>,
    pause: Mutex<Option<Pause>>,
}

impl Client {
    pub fn new(runner: Arc<dyn ProcessRunner>, clock: Arc<dyn Clock>) -> Self {
        Self {
            runner,
            clock,
            pause: Mutex::default(),
        }
    }

    /// Why polling should wait, while it should: the rate limit is low or used up, or `gh` can't be used. What the
    /// user asked for goes ahead anyway.
    pub fn paused(&self) -> Option<GhError> {
        let now = self.now();
        let mut pause = self.pause();
        pause.take_if(|p| now >= p.until);
        pause.as_ref().map(|p| p.why.clone())
    }

    /// Lets polling go on at once, for a Retry button.
    pub fn resume(&self) {
        *self.pause() = None;
    }

    pub(super) fn now(&self) -> Timestamp {
        self.clock.now().into()
    }

    fn pause(&self) -> MutexGuard<'_, Option<Pause>> {
        self.pause.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Holds polling back until then, unless it already waits longer.
    fn hold(&self, until: Timestamp, why: GhError) {
        let mut pause = self.pause();
        if pause.as_ref().is_none_or(|p| p.until < until) {
            *pause = Some(Pause { until, why });
        }
    }

    /// Holds polling back when a response says little of the hourly budget is left: it is shared with everything else
    /// that uses this login.
    pub(super) fn note_budget(&self, limit: Option<RateLimit>) {
        if let Some(until) = schedule::pause_after(limit, self.now()) {
            self.hold(until, GhError::RateLimited { until });
        }
    }

    /// Runs `gh`, whatever its exit status.
    pub(super) fn output(&self, invocation: Invocation) -> Result<Output, GhError> {
        let invocation = invocation
            .env("NO_COLOR", "1")
            .env("GH_PROMPT_DISABLED", "1");
        self.runner.run(&invocation).map_err(|error| match error {
            ProcessError::NotInstalled(_) => {
                self.hold(self.now() + RECHECK, GhError::NotInstalled);
                GhError::NotInstalled
            }
            ProcessError::TimedOut { .. } => GhError::TimedOut,
            other => GhError::Failed(other.to_string()),
        })
    }

    /// Runs `gh` and returns its stdout, or why it failed.
    pub(super) fn success(&self, invocation: Invocation) -> Result<Vec<u8>, GhError> {
        let output = self.output(invocation)?;
        if output.is_success() {
            self.works();
            return Ok(output.stdout);
        }
        Err(self.refusal(&output))
    }

    /// The same, decoded.
    pub(super) fn json<T: DeserializeOwned>(&self, invocation: Invocation) -> Result<T, GhError> {
        serde_json::from_slice(&self.success(invocation)?).map_err(|_| GhError::Unreadable)
    }

    /// Sends `body` to a path of the REST API, and returns the answer.
    pub(super) fn write(
        &self,
        method: &str,
        path: &str,
        body: &impl Serialize,
        timeout: Duration,
    ) -> Result<Vec<u8>, GhError> {
        let body = serde_json::to_vec(body).map_err(|e| GhError::Failed(e.to_string()))?;
        // The text goes through stdin, so it isn't in the process list.
        let invocation = gh(["api", "-X", method, path, "--input", "-"]).stdin(body);
        self.success(invocation.timeout(timeout))
    }

    /// Runs a GraphQL query or mutation.
    pub(super) fn graphql<T: DeserializeOwned>(
        &self,
        query: &str,
        vars: &[Var<'_>],
        timeout: Duration,
    ) -> Result<Answer<T>, GhError> {
        let mut args = vec![
            "api".to_owned(),
            "graphql".to_owned(),
            "-f".to_owned(),
            format!("query={query}"),
        ];
        for var in vars {
            args.extend(match var {
                Var::Text(name, value) => ["-f".to_owned(), format!("{name}={value}")],
                Var::Number(name, value) => ["-F".to_owned(), format!("{name}={value}")],
            });
        }
        let output = self.output(gh(args).timeout(timeout))?;
        // `gh` fails when any part of a query did, and still prints the rest.
        let envelope: Envelope<T> = match serde_json::from_slice(&output.stdout) {
            Ok(envelope) => envelope,
            Err(_) if output.is_success() => return Err(GhError::Unreadable),
            Err(_) => return Err(self.refusal(&output)),
        };
        let refused = envelope.errors.first().map(|e| self.refused(e));
        match (envelope.data, refused) {
            (Some(data), refused) => {
                self.works();
                Ok(Answer { data, refused })
            }
            (None, Some(refused)) => Err(refused),
            (None, None) if output.is_success() => Err(GhError::Unreadable),
            (None, None) => Err(self.refusal(&output)),
        }
    }

    /// `gh` answered, so it is there and signed in.
    fn works(&self) {
        self.pause()
            .take_if(|p| matches!(p.why, GhError::NotInstalled | GhError::NotLoggedIn));
    }

    fn refused(&self, error: &Refusal) -> GhError {
        match error.kind.as_deref() {
            Some("NOT_FOUND") => GhError::NotFound,
            Some("RATE_LIMITED" | "RATE_LIMIT") => self.rate_limited(),
            _ if says_rate_limited(&error.message) => self.rate_limited(),
            _ => failed(&error.message, "GitHub refused the request."),
        }
    }

    /// What a failed `gh` meant. Only its stderr counts: stdout can hold a pull request's own words.
    pub(super) fn refusal(&self, output: &Output) -> GhError {
        let said = output.stderr_text();
        let has = |needle: &str| said.contains(needle);
        if says_rate_limited(&said) {
            return self.rate_limited();
        }
        // 4 is gh's own status for "sign in first".
        if output.status == Some(4) || has("gh auth login") || has("HTTP 401") {
            self.hold(self.now() + RECHECK, GhError::NotLoggedIn);
            return GhError::NotLoggedIn;
        }
        if has("HTTP 404") || has("Could not resolve to a") {
            return GhError::NotFound;
        }
        failed(&said, &exit_message(output))
    }

    fn rate_limited(&self) -> GhError {
        let until = self.now() + schedule::AFTER_RATE_LIMIT;
        let why = GhError::RateLimited { until };
        self.hold(until, why.clone());
        why
    }
}

/// `gh` with these arguments.
pub(super) fn gh(args: impl IntoIterator<Item = impl Into<OsString>>) -> Invocation {
    Invocation::new(Tool::Gh, args)
}

/// `gh` in a repo's folder, where it finds the repository from the git remotes.
pub(super) fn gh_in(
    folder: &Path,
    args: impl IntoIterator<Item = impl Into<OsString>>,
) -> Invocation {
    gh(args).in_folder(folder)
}

/// "gh exited with status 1."
pub(super) fn exit_message(output: &Output) -> String {
    match output.status {
        Some(status) => format!("gh exited with status {status}."),
        None => "gh was stopped before it finished.".to_owned(),
    }
}

fn failed(said: &str, otherwise: &str) -> GhError {
    let said = said.trim();
    GhError::Failed(if said.is_empty() {
        otherwise.to_owned()
    } else {
        said.chars().take(MESSAGE_LIMIT).collect()
    })
}

/// GitHub's primary or secondary rate limit.
pub(super) fn says_rate_limited(text: &str) -> bool {
    let text = text.to_lowercase();
    ["rate limit", "rate_limited", "http 429"]
        .iter()
        .any(|sign| text.contains(sign))
}
