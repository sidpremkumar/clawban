//! T3's server, for what its CLI can't do: settling and renaming threads, answering the requests a thread waits on, and
//! steering or stopping its turn.
//!
//! It takes a token that T3's CLI issues once ([`Server::connect`]). The caller keeps it, through [`TokenStore`]; it is
//! never logged or shown.

use std::fs;
use std::sync::Arc;
use std::time::Duration;

use clawban_domain::ids::{ThreadId, TranscriptItemId};
use clawban_domain::secrets::Redacted;
use clawban_domain::time::Clock;
use serde::Serialize;
use url::Url;

use super::cli::{Cli, CliError};
use super::command::{Answers, Command, RequestId, RunId};
use super::db::queue::{Push, Queue};
use super::db::{Database, DbError};
use super::json::Document;
use super::models::ModelSelection;
use super::paths::T3Paths;
use super::requests::Responder;
use super::ws::{self, Endpoint, FindEndpoint, WsError};
use crate::http::{HttpClient, Request};

const CHECK_TIMEOUT: Duration = Duration::from_secs(5);
/// How long to wait between looks at the queue.
const QUEUE_PAUSE: Duration = Duration::from_millis(250);
/// How often to look for a message that was just sent: three seconds in all.
const LOOKS_FOR_MESSAGE: usize = 12;
/// How often to look whether a stopped turn has ended: ten seconds in all.
const LOOKS_FOR_STOP: usize = 40;

/// Keeps the token for T3's server where only the user can read it.
pub trait TokenStore: Send + Sync {
    /// `None` until Clawban has been connected to T3.
    fn load(&self) -> Option<Redacted<String>>;
    /// The error says why it couldn't be kept.
    fn save(&self, token: &Redacted<String>) -> Result<(), String>;
}

/// Why T3's server didn't do something.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ServerError {
    #[error("Clawban isn't connected to T3. Connect it in Settings → T3 Code.")]
    NotConnected,
    #[error(transparent)]
    Socket(#[from] WsError),
    #[error("Couldn't save the T3 token: {0}")]
    TokenNotSaved(String),
    #[error(transparent)]
    Cli(#[from] CliError),
    #[error(transparent)]
    Database(#[from] DbError),
    #[error("T3 thread {0} is still running. Settle it once the agent has finished.")]
    StillRunning(ThreadId),
    #[error("That message isn't queued any more: the agent has already picked it up.")]
    NotQueued,
    #[error("The agent's turn hasn't stopped yet; the message stays first in the queue.")]
    NotStopped,
    /// The message didn't reach T3 at all, so it can be sent again.
    #[error(transparent)]
    NotSent(CliError),
    #[error("Couldn't make an id for the request.")]
    NoRandomness,
}

impl ServerError {
    /// T3 has closed the agent session a request belongs to ("Provider session … was not found.").
    pub fn is_session_gone(&self) -> bool {
        let text = self.to_string().to_lowercase();
        text.contains("provider session") && text.contains("not found")
    }

    /// The same error without `secret`, should T3 have echoed it.
    fn without(self, secret: Option<&Redacted<String>>) -> Self {
        let secret = secret.map(Redacted::expose).filter(|s| !s.is_empty());
        match (self, secret) {
            (Self::Socket(WsError::Refused(text)), Some(secret)) => {
                WsError::Refused(text.replace(secret, "•••")).into()
            }
            (Self::Socket(WsError::Dropped(text)), Some(secret)) => {
                WsError::Dropped(text.replace(secret, "•••")).into()
            }
            (error, _) => error,
        }
    }
}

/// Whether Clawban can change threads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Connection {
    /// There is no token yet.
    NotConnected,
    NotRunning,
    Connected,
    /// T3 revoked the token, or it expired.
    TokenRejected,
    /// The token can't change threads.
    ReadOnly,
    UnexpectedAnswer,
}

impl Connection {
    /// What Settings says.
    pub const fn label(self) -> &'static str {
        match self {
            Self::NotConnected => "Not connected",
            Self::NotRunning => "T3 isn't running",
            Self::Connected => "Connected",
            Self::TokenRejected => "Token rejected (revoked or expired)",
            Self::ReadOnly => "Token can't operate threads",
            Self::UnexpectedAnswer => "Unexpected answer from T3",
        }
    }

    /// What `GET /api/auth/session` said. It answers 200 even without a token.
    fn from_session(body: &[u8]) -> Self {
        let Some(session) = Document::parse(&String::from_utf8_lossy(body)) else {
            return Self::UnexpectedAnswer;
        };
        let session = session.root();
        if session.flag("authenticated") != Some(true) {
            return Self::TokenRejected;
        }
        let scopes = session.texts("scopes").unwrap_or_default();
        if scopes.contains(&"orchestration:operate") {
            Self::Connected
        } else {
            Self::ReadOnly
        }
    }
}

/// The port in T3's `server-runtime.json`. The host there doesn't matter: Clawban only talks to this Mac.
fn port(runtime: &str) -> Option<u16> {
    let runtime = Document::parse(runtime)?;
    let runtime = runtime.root();
    match runtime.count("port") {
        Some(port) => port.try_into().ok(),
        None => Url::parse(runtime.text("origin")?).ok()?.port(),
    }
}

/// Whether T3's server answers. It needs no token.
pub fn answers(paths: &T3Paths, http: &dyn HttpClient) -> bool {
    let runtime = fs::read_to_string(paths.server_runtime()).ok();
    let Some(port) = runtime.as_deref().and_then(port) else {
        return false;
    };
    let url = format!("http://127.0.0.1:{port}/api/auth/session");
    Url::parse(&url).is_ok_and(|url| {
        let request = Request::get(url).timeout(CHECK_TIMEOUT);
        http.send(&request).is_ok()
    })
}

/// Waits between two looks at T3's queue.
pub type Pause = Arc<dyn Fn(Duration) + Send + Sync>;

/// T3's server. Every call waits for the network, so make it off the UI thread.
#[derive(Clone)]
pub struct Server {
    pub paths: T3Paths,
    pub http: Arc<dyn HttpClient>,
    pub tokens: Arc<dyn TokenStore>,
    pub database: Arc<Database>,
    pub cli: Cli,
    pub clock: Arc<dyn Clock>,
    /// `std::thread::sleep`, except in tests.
    pub pause: Pause,
}

/// The payload of `secrets.answerRequest`.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SecretAnswer<'a> {
    thread_id: &'a ThreadId,
    turn_item_id: &'a TranscriptItemId,
    answer: SecretChoice<'a>,
}

#[derive(Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
enum SecretChoice<'a> {
    Save { secret: &'a str },
    Decline,
}

/// A command with the id T3 knows it by.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Dispatch<'a> {
    command_id: String,
    #[serde(flatten)]
    command: &'a Command,
}

/// A new version 4 UUID.
fn new_id() -> Result<String, ServerError> {
    let mut bytes = [0; 16];
    getrandom::fill(&mut bytes).map_err(|_| ServerError::NoRandomness)?;
    let id = clawban_domain::ids::MessageId::random_from(bytes);
    Ok(id.to_string().to_lowercase())
}

impl Server {
    fn endpoint(&self) -> Result<Endpoint, ServerError> {
        let token = self.tokens.load().ok_or(ServerError::NotConnected)?;
        let runtime = fs::read_to_string(self.paths.server_runtime()).ok();
        let port = runtime.as_deref().and_then(port);
        Ok(Endpoint {
            port: port.ok_or(WsError::NotRunning)?,
            token,
        })
    }

    /// Finds the server for [`ws::run`]. A missing token reads as a refused one.
    pub fn find_endpoint(&self) -> FindEndpoint {
        let server = self.clone();
        Arc::new(move || {
            server.endpoint().map_err(|error| match error {
                ServerError::Socket(error) => error,
                _ => WsError::TokenRefused,
            })
        })
    }

    /// Whether the token still works.
    pub fn check(&self) -> Connection {
        let endpoint = match self.endpoint() {
            Ok(endpoint) => endpoint,
            Err(ServerError::NotConnected) => return Connection::NotConnected,
            Err(_) => return Connection::NotRunning,
        };
        let url = format!("http://127.0.0.1:{}/api/auth/session", endpoint.port);
        let Ok(url) = Url::parse(&url) else {
            return Connection::NotRunning;
        };
        let request = Request::get(url)
            .header(
                "Authorization",
                format!("Bearer {}", endpoint.token.expose()),
            )
            .timeout(CHECK_TIMEOUT);
        match self.http.send(&request) {
            Ok(answer) => Connection::from_session(&answer.body),
            Err(_) => Connection::NotRunning,
        }
    }

    /// Has T3 issue a token and keeps it.
    pub fn connect(&self) -> Result<(), ServerError> {
        let token = self.cli.issue_token()?;
        self.tokens.save(&token).map_err(ServerError::TokenNotSaved)
    }

    fn connect_if_needed(&self) -> Result<(), ServerError> {
        match self.tokens.load() {
            Some(_) => Ok(()),
            None => self.connect(),
        }
    }

    /// Tells T3 to do `command`.
    pub fn dispatch(&self, command: &Command) -> Result<(), ServerError> {
        let dispatch = Dispatch {
            command_id: new_id()?,
            command,
        };
        self.call("orchestration.dispatchCommand", &dispatch)
    }

    fn call(&self, method: &str, payload: &impl Serialize) -> Result<(), ServerError> {
        Ok(ws::call(&self.endpoint()?, &*self.clock, method, payload)?)
    }

    /// Files the thread away as done, or takes it back out. Refuses to settle a thread that is running, as T3's database
    /// has it now; when the database can't say, T3 decides.
    pub fn set_settled(&self, thread: &ThreadId, settled: bool) -> Result<(), ServerError> {
        let now = self.database.thread_snapshot(thread).ok().flatten();
        if settled && now.is_some_and(|now| now.status.is_active()) {
            return Err(ServerError::StillRunning(thread.clone()));
        }
        self.dispatch(&Command::settle(thread.clone(), settled))
    }

    pub fn set_title(&self, thread: &ThreadId, title: &str) -> Result<(), ServerError> {
        self.dispatch(&Command::SetTitle {
            thread: thread.clone(),
            title: title.to_owned(),
        })
    }

    /// Changes the thread's model from one of `current_provider`.
    pub fn set_model(
        &self,
        thread: &ThreadId,
        selection: ModelSelection,
        current_provider: Option<&str>,
    ) -> Result<(), ServerError> {
        self.dispatch(&Command::set_model(
            thread.clone(),
            selection,
            current_provider,
        ))
    }

    /// Ends the thread's agent sessions, so its next message starts one with today's tools and skills. How many there
    /// were.
    pub fn restart_session(&self, thread: &ThreadId) -> Result<usize, ServerError> {
        let sessions = self.database.live_sessions(thread)?;
        let count = sessions.len();
        for session in sessions {
            self.dispatch(&Command::detach_session(thread.clone(), session))?;
        }
        Ok(count)
    }

    /// Sends a message into the running turn, or starts one with it.
    pub fn send_now(&self, thread: &ThreadId, text: &str) -> Result<(), ServerError> {
        let command = Command::send_now(thread.clone(), new_id()?, text.to_owned());
        self.dispatch(&command)
    }

    /// Stops the running turn and keeps what is queued from starting. Does nothing when none runs.
    pub fn stop(&self, thread: &ThreadId) -> Result<(), ServerError> {
        match self.database.queue(thread)?.active {
            Some(run) => self.dispatch(&Command::stop(thread.clone(), run)),
            None => Ok(()),
        }
    }

    /// Gets the queued message `run` to the agent now.
    pub fn push(&self, how: Push, thread: &ThreadId, run: &RunId) -> Result<(), ServerError> {
        let queue = self.database.queue(thread)?;
        if !queue.holds(run) {
            return Err(ServerError::NotQueued);
        }
        for command in queue.push(how, thread, run) {
            self.dispatch(&command)?;
        }
        if how == Push::Steer || queue.active.is_none() {
            return Ok(());
        }
        // T3 starts the head of the queue once the stop lands. If it holds the queue instead, start the run here.
        for _ in 0..LOOKS_FOR_STOP {
            (self.pause)(QUEUE_PAUSE);
            let now = self.database.queue(thread)?;
            if !now.holds(run) {
                return Ok(());
            }
            if now.active.is_none() {
                return self.dispatch(&Command::StartQueued {
                    thread: thread.clone(),
                    run: run.clone(),
                });
            }
        }
        Err(ServerError::NotStopped)
    }

    /// Sends `message`; if the thread is busy, stops its turn so the message comes next, before anything queued.
    /// [`ServerError::NotSent`] means it never got there.
    pub fn send_interrupting(&self, thread: &ThreadId, message: &str) -> Result<(), ServerError> {
        let before = self.database.queue(thread)?;
        self.cli
            .send(thread, message)
            .map_err(ServerError::NotSent)?;
        if before == Queue::default() {
            return Ok(());
        }
        for _ in 0..LOOKS_FOR_MESSAGE {
            let queue = self.database.queue(thread)?;
            if let Some(run) = queue.newest_with(message) {
                return self.push(Push::Interrupt, thread, &run.id);
            }
            // The thread went idle and has started it already.
            if queue.active.is_none() {
                return Ok(());
            }
            (self.pause)(QUEUE_PAUSE);
        }
        // Started already, or T3 is slow to record it. Either way it isn't lost.
        Ok(())
    }
}

/// Connects Clawban to T3 first when it isn't yet.
impl Responder for Server {
    fn decide(
        &self,
        thread: &ThreadId,
        request: &RequestId,
        decision: &str,
        feedback: Option<&str>,
    ) -> Result<(), ServerError> {
        self.connect_if_needed()?;
        self.dispatch(&Command::Decide {
            thread: thread.clone(),
            request: request.clone(),
            decision: decision.to_owned(),
            feedback: feedback.map(str::to_owned),
        })
    }

    fn answer(
        &self,
        thread: &ThreadId,
        request: &RequestId,
        answers: &Answers,
    ) -> Result<(), ServerError> {
        self.connect_if_needed()?;
        self.dispatch(&Command::Answer {
            thread: thread.clone(),
            request: request.clone(),
            answers: answers.clone(),
        })
    }

    fn secret(
        &self,
        thread: &ThreadId,
        item: &TranscriptItemId,
        secret: Option<&Redacted<String>>,
    ) -> Result<(), ServerError> {
        self.connect_if_needed()?;
        let answer = SecretAnswer {
            thread_id: thread,
            turn_item_id: item,
            answer: match secret {
                Some(secret) => SecretChoice::Save {
                    secret: secret.expose(),
                },
                None => SecretChoice::Decline,
            },
        };
        self.call("secrets.answerRequest", &answer)
            .map_err(|error| error.without(secret))
    }

    fn message(&self, thread: &ThreadId, text: &str) -> Result<(), ServerError> {
        self.connect_if_needed()?;
        self.send_now(thread, text)
    }
}

#[cfg(test)]
mod tests;
