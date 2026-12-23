//! Hex (<https://anoma.ly/hex/>): local voice dictation and no-bot meeting transcription.
//!
//! Probes the trusted `hex` CLI, drives in-app dictation (`hex dictation start` / `stop --print` / `cancel`), and
//! manages `hex mcp` registration in Claude Code, Codex and Antigravity.

pub mod mcp;
pub mod status;
#[cfg(test)]
mod tests;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use serde::Deserialize;

use crate::process::{Invocation, Output, ProcessError, ProcessRunner, Tool};
use crate::rex::runtime::Programs;

pub const DOCS_URL: &str = "https://anoma.ly/hex/";
pub const INSTALL_COMMAND: &str = "brew install --cask anomalyco/tap/hex";
pub const LINK_COMMAND: &str = "ln -s /Applications/Hex.app/Contents/MacOS/hex ~/.local/bin/hex";

const PROBE_TIMEOUT: Duration = Duration::from_secs(5);
const DICTATION_START_TIMEOUT: Duration = Duration::from_secs(5);
const DICTATION_STOP_TIMEOUT: Duration = Duration::from_secs(30);

/// Why a Hex command did not succeed.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum HexError {
    #[error("Hex CLI wasn't found in trusted directories or /Applications/Hex.app.")]
    NotInstalled,
    #[error("Hex isn't running. Open Hex.app first.")]
    NotRunning,
    #[error("Hex needs setup before it can dictate: {0}")]
    NotReady(String),
    #[error("No speech detected.")]
    NoSpeech,
    #[error("Hex is busy: {0}")]
    Busy(String),
    #[error(transparent)]
    Process(#[from] ProcessError),
    #[error("{0}")]
    CommandFailed(String),
    #[error("Hex answered with unreadable output: {0}")]
    InvalidReply(String),
}

/// What `hex status --json` reports about the running app.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HexStatus {
    pub app_version: Option<String>,
    pub listener_running: bool,
    pub listener_status: String,
    pub capture_state: String,
    pub meetings_enabled: bool,
    pub permissions_ready: bool,
    pub model_id: Option<String>,
    pub model_name: Option<String>,
    pub model_installed: bool,
}

impl HexStatus {
    /// Whether Hex is ready to record dictation right now.
    pub fn is_ready(&self) -> bool {
        self.permissions_ready && self.model_installed && self.listener_running
    }

    /// The model label to show in Settings or the Integrations list.
    pub fn model_label(&self) -> Option<&str> {
        self.model_name
            .as_deref()
            .filter(|name| !name.trim().is_empty())
            .or_else(|| self.model_id.as_deref().filter(|id| !id.trim().is_empty()))
    }
}

/// Everything Clawban found out about Hex on this Mac.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HexProbe {
    /// The canonical path to the trusted `hex` binary, if installed.
    pub binary: Option<PathBuf>,
    /// Version reported by `hex status --json` or `hex --version`.
    pub version: Option<String>,
    /// Live app status from `hex status --json`.
    pub status: Result<HexStatus, HexError>,
}

/// Runs `hex` commands through an injected [`ProcessRunner`].
#[derive(Clone)]
pub struct HexClient {
    runner: Arc<dyn ProcessRunner>,
    programs: Arc<dyn Programs>,
}

impl HexClient {
    pub fn new(runner: Arc<dyn ProcessRunner>, programs: Arc<dyn Programs>) -> Self {
        Self { runner, programs }
    }

    /// Where the trusted `hex` binary lives on this Mac.
    pub fn binary(&self) -> Option<PathBuf> {
        self.programs.locate(Tool::Hex)
    }

    /// Probes installation, version, and running status.
    pub fn probe(&self) -> HexProbe {
        let Some(binary) = self.binary() else {
            return HexProbe {
                binary: None,
                version: None,
                status: Err(HexError::NotInstalled),
            };
        };
        let status = self.status();
        let version = status
            .as_ref()
            .ok()
            .and_then(|s| s.app_version.clone())
            .or_else(|| self.version().ok());
        HexProbe {
            binary: Some(binary),
            version,
            status,
        }
    }

    /// Queries the running Hex app via `hex status --json`.
    pub fn status(&self) -> Result<HexStatus, HexError> {
        let run = Invocation::new(Tool::Hex, ["status", "--json"]).timeout(PROBE_TIMEOUT);
        let output = self.run(&run)?;
        parse_status(&output)
    }

    /// Reads the installed CLI version via `hex --version`.
    pub fn version(&self) -> Result<String, HexError> {
        let run = Invocation::new(Tool::Hex, ["--version"]).timeout(PROBE_TIMEOUT);
        let output = self.run(&run)?;
        if !output.is_success() {
            return Err(HexError::CommandFailed(command_message(&output)));
        }
        parse_version(&output.stdout_text())
            .ok_or_else(|| HexError::InvalidReply("empty version output".to_owned()))
    }

    /// Starts dictation recording in Hex without pasting yet.
    pub fn start_dictation(&self) -> Result<(), HexError> {
        let run = Invocation::new(Tool::Hex, ["dictation", "start", "--json"])
            .timeout(DICTATION_START_TIMEOUT);
        let output = self.run(&run)?;
        parse_done(&output)
    }

    /// Stops dictation recording and returns the transcript instead of pasting it.
    pub fn stop_dictation_and_transcribe(&self) -> Result<String, HexError> {
        let run = Invocation::new(Tool::Hex, ["dictation", "stop", "--print", "--json"])
            .timeout(DICTATION_STOP_TIMEOUT);
        let output = self.run(&run)?;
        parse_transcript(&output)
    }

    /// Cancels an active dictation recording, discarding its audio.
    pub fn cancel_dictation(&self) -> Result<(), HexError> {
        let run = Invocation::new(Tool::Hex, ["dictation", "cancel", "--json"])
            .timeout(DICTATION_START_TIMEOUT);
        let output = self.run(&run)?;
        parse_done(&output)
    }

    fn run(&self, invocation: &Invocation) -> Result<Output, HexError> {
        self.runner.run(invocation).map_err(|error| match error {
            ProcessError::NotInstalled(Tool::Hex) => HexError::NotInstalled,
            other => HexError::Process(other),
        })
    }
}

/// Extracts a clean version string from `hex --version` output (e.g. `"hex 3.9.1"` -> `"3.9.1"`).
pub fn parse_version(stdout: &str) -> Option<String> {
    let line = stdout
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())?;
    let trimmed = line
        .strip_prefix("hex ")
        .or_else(|| line.strip_prefix("Hex "))
        .unwrap_or(line)
        .trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

#[derive(Deserialize)]
struct WireReply {
    status: String,
    #[serde(default)]
    code: Option<String>,
    #[serde(default)]
    message: Option<String>,
    #[serde(default)]
    text: Option<String>,
    #[serde(default)]
    app_version: Option<String>,
    #[serde(default)]
    listener: Option<WireListener>,
    #[serde(default)]
    capture: Option<WireCapture>,
    #[serde(default)]
    features: Option<WireFeatures>,
    #[serde(default)]
    permissions: Option<WirePermissions>,
    #[serde(default)]
    model: Option<WireModel>,
}

#[derive(Deserialize)]
struct WireListener {
    #[serde(default)]
    running: bool,
    #[serde(default)]
    status: String,
}

#[derive(Deserialize)]
struct WireCapture {
    #[serde(default)]
    state: String,
}

#[derive(Deserialize)]
struct WireFeatures {
    #[serde(default)]
    meetings: bool,
}

#[derive(Deserialize)]
struct WirePermissions {
    #[serde(default)]
    ready: bool,
}

#[derive(Deserialize)]
struct WireModel {
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    installed: bool,
}

fn parse_reply(output: &Output) -> Result<WireReply, HexError> {
    let raw = output.stdout_text();
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(error_from_exit(output));
    }
    serde_json::from_str::<WireReply>(trimmed).map_err(|why| {
        if !output.is_success() {
            error_from_exit(output)
        } else {
            HexError::InvalidReply(why.to_string())
        }
    })
}

fn error_from_code(code: Option<&str>, message: Option<&str>, status: Option<i32>) -> HexError {
    let msg = message
        .map(str::trim)
        .filter(|m| !m.is_empty())
        .unwrap_or("Hex command failed.");
    match (code, status) {
        (Some("not-running"), _) | (None, Some(3)) => HexError::NotRunning,
        (Some("no-speech" | "discarded"), _) | (None, Some(4)) => HexError::NoSpeech,
        (Some("not-ready"), _) => HexError::NotReady(msg.to_owned()),
        (Some("busy"), _) => HexError::Busy(msg.to_owned()),
        _ => HexError::CommandFailed(msg.to_owned()),
    }
}

fn error_from_exit(output: &Output) -> HexError {
    match output.status {
        Some(3) => HexError::NotRunning,
        Some(4) => HexError::NoSpeech,
        _ => HexError::CommandFailed(command_message(output)),
    }
}

fn command_message(output: &Output) -> String {
    let stderr = output.stderr_text();
    let stdout = output.stdout_text();
    let text = if !stderr.trim().is_empty() {
        stderr.trim()
    } else if !stdout.trim().is_empty() {
        stdout.trim()
    } else {
        "Hex exited without a message."
    };
    text.to_owned()
}

pub fn parse_status(output: &Output) -> Result<HexStatus, HexError> {
    let reply = parse_reply(output)?;
    if reply.status == "error" {
        return Err(error_from_code(
            reply.code.as_deref(),
            reply.message.as_deref(),
            output.status,
        ));
    }
    if reply.status != "status" {
        return Err(HexError::InvalidReply(format!(
            "expected status reply, got `{}`",
            reply.status
        )));
    }
    let listener = reply.listener.unwrap_or(WireListener {
        running: false,
        status: String::new(),
    });
    let capture = reply.capture.unwrap_or(WireCapture {
        state: "unknown".to_owned(),
    });
    let features = reply.features.unwrap_or(WireFeatures { meetings: false });
    let permissions = reply
        .permissions
        .unwrap_or(WirePermissions { ready: false });
    let model = reply.model.unwrap_or(WireModel {
        id: None,
        name: None,
        installed: false,
    });
    Ok(HexStatus {
        app_version: reply.app_version,
        listener_running: listener.running,
        listener_status: listener.status,
        capture_state: capture.state,
        meetings_enabled: features.meetings,
        permissions_ready: permissions.ready,
        model_id: model.id,
        model_name: model.name,
        model_installed: model.installed,
    })
}

pub fn parse_done(output: &Output) -> Result<(), HexError> {
    let reply = parse_reply(output)?;
    if reply.status == "error" {
        return Err(error_from_code(
            reply.code.as_deref(),
            reply.message.as_deref(),
            output.status,
        ));
    }
    if reply.status == "done" {
        return Ok(());
    }
    Err(HexError::InvalidReply(format!(
        "expected done reply, got `{}`",
        reply.status
    )))
}

pub fn parse_transcript(output: &Output) -> Result<String, HexError> {
    let reply = parse_reply(output)?;
    if reply.status == "error" {
        return Err(error_from_code(
            reply.code.as_deref(),
            reply.message.as_deref(),
            output.status,
        ));
    }
    if reply.status != "transcript" {
        return Err(HexError::InvalidReply(format!(
            "expected transcript reply, got `{}`",
            reply.status
        )));
    }
    let text = reply.text.unwrap_or_default();
    if text.trim().is_empty() {
        return Err(HexError::NoSpeech);
    }
    Ok(text)
}
