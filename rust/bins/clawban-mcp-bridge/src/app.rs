//! Talks to the running app over HTTP on this Mac, and waits for one that is starting.

use std::time::Duration;

use serde_json::Value;

use crate::config::{Address, App as Found, ConfigError, Finder};

const HEALTH: Duration = Duration::from_secs(2);
/// A tool may wait on an agent or a CLI for this long.
pub const CALL: Duration = Duration::from_secs(280);
pub const LIST: Duration = Duration::from_secs(15);
/// More than any answer takes: a canvas's picture is the largest.
const MOST_ANSWER: u64 = 64 * 1024 * 1024;

const fn millis<const N: usize>(all: [u64; N]) -> [Duration; N] {
    let mut out = [Duration::ZERO; N];
    let mut i = 0;
    while i < N {
        out[i] = Duration::from_millis(all[i]);
        i += 1;
    }
    out
}

/// Waits for a token of a pane that is just starting: at the first contact, and at each call.
const TOKEN_WAITS: [Duration; 6] = millis([150, 200, 250, 300, 400, 500]);
const CALL_WAITS: [Duration; 5] = millis([150, 200, 300, 400, 500]);
/// 12 s for the app to come up.
const LAUNCH_LOOKS: usize = 30;
const LAUNCH_LOOK: Duration = Duration::from_millis(400);

/// Opens the shipped app.
pub trait Launcher {
    fn launch(&self) -> Result<(), LaunchError>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("Couldn't launch Clawban. Open the Clawban app, then try again.")]
pub struct LaunchError;

/// Launches nothing: the user opens the app.
#[derive(Clone, Copy, Debug)]
pub struct AskTheUser;

impl Launcher for AskTheUser {
    fn launch(&self) -> Result<(), LaunchError> {
        Err(LaunchError)
    }
}

/// Lets time pass.
pub trait Pause {
    fn pause(&self, time: Duration);
}

#[derive(Clone, Copy, Debug)]
pub struct RealPause;

impl Pause for RealPause {
    fn pause(&self, time: Duration) {
        std::thread::sleep(time);
    }
}

/// Why there is no answer. The agent reads it.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum AppError {
    #[error(transparent)]
    Config(#[from] ConfigError),
    #[error(transparent)]
    Launch(#[from] LaunchError),
    #[error("Clawban isn't running: nothing answers for {0}. Open Clawban, then try again.")]
    NotRunning(String),
    #[error(
        "Clawban was launched but its local server didn't come up within 12 s. Open Clawban and check Settings → MCP."
    )]
    TooSlow,
    #[error("Clawban returned HTTP {0}: {1}")]
    Http(u16, String),
    #[error("Couldn't reach Clawban on port {port}: {why}")]
    NoContact { port: u16, why: String },
    #[error(
        "Lost Clawban on port {port} before it answered: {why}. What was asked may have been done, so check before trying again."
    )]
    Lost { port: u16, why: String },
}

const UNAUTHORIZED: u16 = 401;
const UNAVAILABLE: u16 = 503;

fn rejected() -> AppError {
    let why = "Scoped Clawban token was rejected; refusing fallback to mcp.json.";
    AppError::Http(UNAUTHORIZED, why.to_owned())
}

/// One request to the app.
#[derive(Clone, Copy, Debug)]
pub enum Request<'a> {
    Get(&'a str, Duration),
    Post(&'a str, &'a Value, Duration),
}

fn send(address: &Address, request: Request<'_>) -> Result<Value, AppError> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        // It is on this Mac, whatever proxy the environment names, and it never sends one elsewhere.
        .proxy(None)
        .max_redirects(0)
        .http_status_as_error(false)
        .build()
        .into();
    let port = address.port;
    let url = |path: &str| format!("http://127.0.0.1:{port}{path}");
    let bearer = format!("Bearer {}", address.token);
    let answer = match request {
        Request::Get(path, time) => {
            let request = agent.get(url(path)).header("Authorization", bearer);
            request.config().timeout_global(Some(time)).build().call()
        }
        Request::Post(path, body, time) => {
            let request = agent.post(url(path)).header("Authorization", bearer);
            let request = request.config().timeout_global(Some(time)).build();
            request.send_json(body)
        }
    };
    let failed = |why: ureq::Error| {
        let never_sent = match &why {
            ureq::Error::Io(e) => e.kind() == std::io::ErrorKind::ConnectionRefused,
            other => matches!(other, ureq::Error::ConnectionFailed),
        };
        let why = why.to_string();
        // Asking for something once more does no harm. Doing something once more may.
        if never_sent || matches!(request, Request::Get(..)) {
            AppError::NoContact { port, why }
        } else {
            AppError::Lost { port, why }
        }
    };
    let mut answer = answer.map_err(failed)?;
    let status = answer.status().as_u16();
    let body = answer
        .body_mut()
        .with_config()
        .limit(MOST_ANSWER)
        .read_to_vec();
    let body = body.map_err(failed)?;
    let said: Option<Value> = serde_json::from_slice(&body).ok();
    match said {
        Some(said) if status == 200 => Ok(said),
        said => {
            let error = said
                .as_ref()
                .and_then(|s| s["error"].as_str().map(str::to_owned));
            let text = error.unwrap_or_else(|| String::from_utf8_lossy(&body).into_owned());
            Err(AppError::Http(status, text))
        }
    }
}

/// How the app at an address is.
enum Health {
    Fine,
    /// The token's pane is just starting.
    NotYet,
    Rejected,
    NoAnswer,
}

fn health(address: &Address) -> Health {
    match send(address, Request::Get("/health", HEALTH)) {
        Ok(_) => Health::Fine,
        Err(AppError::Http(UNAVAILABLE, _)) => Health::NotYet,
        Err(AppError::Http(UNAUTHORIZED, _)) => Health::Rejected,
        Err(_) => Health::NoAnswer,
    }
}

/// The app, found when it is first needed and again when it went away.
pub struct App<'a> {
    finder: Finder,
    launcher: &'a dyn Launcher,
    pause: &'a dyn Pause,
    known: Option<Address>,
}

impl<'a> App<'a> {
    pub fn new(finder: Finder, launcher: &'a dyn Launcher, pause: &'a dyn Pause) -> Self {
        Self {
            finder,
            launcher,
            pause,
            known: None,
        }
    }

    /// The app as the file has it now, if it answers. A caller with a token of its own hears why it doesn't.
    fn look(&self) -> Result<Option<Address>, AppError> {
        let Found::At(address) = self.finder.find()? else {
            return Ok(None);
        };
        match health(&address) {
            Health::Fine => Ok(Some(address)),
            Health::NotYet if self.finder.is_scoped() => self.wait_for_token(address).map(Some),
            Health::Rejected if self.finder.is_scoped() => Err(rejected()),
            Health::NotYet | Health::Rejected | Health::NoAnswer => Ok(None),
        }
    }

    fn wait_for_token(&self, address: Address) -> Result<Address, AppError> {
        for wait in TOKEN_WAITS {
            self.pause.pause(wait);
            match health(&address) {
                Health::Fine => return Ok(address),
                Health::NotYet => {}
                Health::Rejected => return Err(rejected()),
                Health::NoAnswer => {
                    return Err(AppError::NoContact {
                        port: address.port,
                        why: "it went away while the agent's token was being made".to_owned(),
                    });
                }
            }
        }
        let why = "Scoped agent token stayed pending after bounded retry.";
        Err(AppError::Http(UNAVAILABLE, why.to_owned()))
    }

    fn connect(&self) -> Result<Address, AppError> {
        if let Some(address) = self.look()? {
            return Ok(address);
        }
        if !self.finder.may_launch() {
            let file = self.finder.file().display().to_string();
            return Err(AppError::NotRunning(file));
        }
        self.launcher.launch()?;
        for _ in 0..LAUNCH_LOOKS {
            self.pause.pause(LAUNCH_LOOK);
            if let Some(address) = self.look()? {
                return Ok(address);
            }
        }
        Err(AppError::TooSlow)
    }

    fn try_once(&self, address: &Address, request: Request<'_>) -> Result<Value, AppError> {
        let mut answer = send(address, request);
        if self.finder.is_scoped() {
            for wait in CALL_WAITS {
                if !matches!(answer, Err(AppError::Http(UNAVAILABLE, _))) {
                    break;
                }
                self.pause.pause(wait);
                answer = send(address, request);
            }
        }
        answer
    }

    /// Asks the app. One that restarted since the last time is found again.
    pub fn ask(&mut self, request: Request<'_>) -> Result<Value, AppError> {
        if let Some(address) = self.known.take() {
            let answer = self.try_once(&address, request);
            let is_stale = match &answer {
                Err(AppError::NoContact { .. }) => true,
                Err(AppError::Http(UNAUTHORIZED, _)) => !self.finder.is_scoped(),
                Err(AppError::Lost { .. }) => return answer,
                _ => false,
            };
            if !is_stale {
                self.known = Some(address);
                return answer;
            }
        }
        let address = self.connect()?;
        let answer = self.try_once(&address, request);
        self.known = Some(address);
        answer
    }
}

#[cfg(test)]
#[path = "app_tests.rs"]
mod tests;
