//! What T3's server sends on `/ws`. Fields Clawban has no use for are left out, and a kind of message this version
//! doesn't know is `Other` rather than an error.

use clawban_domain::card::agent::AgentStatus;
use clawban_domain::ids::{ProjectId, ThreadId, TranscriptItemId};
use clawban_domain::time::Timestamp;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer};
use serde_json::Value;

use crate::t3::json;
use crate::t3::legacy;

/// One frame of the RPC protocol.
#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "_tag")]
pub(super) enum ServerFrame {
    /// Part of a stream.
    Chunk(Chunk),
    /// The end of a request.
    #[serde(rename_all = "camelCase")]
    Exit { request_id: String, exit: Exit },
    /// The server broke down over a frame.
    Defect {
        #[serde(default)]
        defect: Value,
    },
    /// `Pong`, or one that doesn't matter here.
    #[serde(other)]
    Other,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Chunk {
    pub(super) request_id: String,
    values: Vec<Value>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "_tag")]
pub(super) enum Exit {
    Success,
    Failure {
        #[serde(default)]
        cause: Value,
    },
}

impl ServerFrame {
    /// The frames in one message: an object, or a list of them. One that can't be read is left out.
    pub(super) fn parse(text: &str) -> Vec<Self> {
        let frames = match serde_json::from_str(text) {
            Ok(Value::Array(frames)) => frames,
            Ok(frame) => vec![frame],
            Err(_) => return Vec::new(),
        };
        let read = |frame| serde_json::from_value(frame).ok();
        frames.into_iter().filter_map(read).collect()
    }

    /// How `request` ended, if this frame says so. The error is T3's reason.
    pub(super) fn reply(&self, request: &str) -> Option<Result<(), String>> {
        match self {
            Self::Defect { defect } => {
                let why = description(defect);
                Some(Err(why
                    .unwrap_or("T3 couldn't run the command.")
                    .to_owned()))
            }
            Self::Exit { request_id, exit } if request_id == request => Some(match exit {
                Exit::Success => Ok(()),
                Exit::Failure { cause } => Err(reason(cause)
                    .unwrap_or("T3 refused the command.")
                    .to_owned()),
            }),
            _ => None,
        }
    }
}

/// The first reason in the cause of a failure, which is one part or a list of them.
fn reason(cause: &Value) -> Option<&str> {
    let parts = cause
        .as_array()
        .map_or(std::slice::from_ref(cause), Vec::as_slice);
    parts.iter().filter_map(json::object).find_map(|part| {
        let error = part.object("error").and_then(|error| error.text("message"));
        error.or_else(|| description(part.value("defect")?))
    })
}

fn description(defect: &Value) -> Option<&str> {
    defect
        .as_str()
        .or_else(|| json::object(defect)?.text("message"))
}

impl Chunk {
    /// Its values as `M`, wrapped by `wrap`.
    pub(super) fn map<M: DeserializeOwned + Unreadable, T>(self, wrap: fn(M) -> T) -> Vec<T> {
        let read = |value| serde_json::from_value(value).unwrap_or_else(|_| M::unreadable());
        self.values.into_iter().map(read).map(wrap).collect()
    }
}

/// A message type with a value for one that can't be read.
pub(super) trait Unreadable {
    fn unreadable() -> Self;
}

/// A project in T3's sidebar.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectShell {
    pub id: ProjectId,
    pub title: String,
    pub workspace_root: String,
}

/// A thread in T3's sidebar.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThreadShell {
    pub id: ThreadId,
    pub project_id: ProjectId,
    #[serde(deserialize_with = "title")]
    pub title: String,
    #[serde(deserialize_with = "status")]
    pub status: AgentStatus,
    #[serde(default)]
    pub branch: Option<String>,
    #[serde(default)]
    pub worktree_path: Option<String>,
    pub updated_at: Timestamp,
    #[serde(default)]
    pub settled_at: Option<Timestamp>,
    #[serde(default)]
    pub last_visited_at: Option<Timestamp>,
}

fn title<'de, D: Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    let raw = String::deserialize(deserializer)?;
    Ok(legacy::title(&raw).into_owned())
}

fn status<'de, D: Deserializer<'de>>(deserializer: D) -> Result<AgentStatus, D::Error> {
    Ok(json::status(&String::deserialize(deserializer)?))
}

/// Everything in T3's sidebar.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShellSnapshot {
    pub projects: Vec<ProjectShell>,
    pub threads: Vec<ThreadShell>,
}

/// A change to T3's sidebar. Sequences only grow.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all_fields = "camelCase")]
pub enum ShellMessage {
    #[serde(rename = "snapshot")]
    Snapshot { snapshot: ShellSnapshot },
    /// Everything from before the subscription has been sent.
    #[serde(rename = "synchronized")]
    Synchronized,
    #[serde(rename = "project.updated")]
    ProjectUpdated {
        sequence: u64,
        project: ProjectShell,
    },
    #[serde(rename = "project.removed")]
    ProjectRemoved {
        sequence: u64,
        project_id: ProjectId,
    },
    #[serde(rename = "thread.updated")]
    ThreadUpdated { sequence: u64, thread: ThreadShell },
    #[serde(rename = "thread.removed")]
    ThreadRemoved { sequence: u64, thread_id: ThreadId },
    /// Something changed that this version can't read. Read the database again.
    #[serde(other)]
    Other,
}

impl Unreadable for ShellMessage {
    fn unreadable() -> Self {
        Self::Other
    }
}

/// A change to one thread. The transcript itself comes from the database; these say when to read it.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all_fields = "camelCase")]
pub enum ThreadMessage {
    #[serde(rename = "snapshot")]
    Snapshot,
    /// Everything from before the subscription has been sent.
    #[serde(rename = "synchronized")]
    Synchronized,
    /// Something happened in the thread.
    #[serde(rename = "event")]
    Event { sequence: u64 },
    /// An item's text grew by `chunk`, which goes at `offset`.
    #[serde(rename = "text-delta")]
    TextDelta {
        id: TranscriptItemId,
        offset: u64,
        chunk: String,
    },
    /// Something changed that this version can't read. Read the database again.
    #[serde(other)]
    Other,
}

impl Unreadable for ThreadMessage {
    fn unreadable() -> Self {
        Self::Other
    }
}
