//! The coordinators of a board: its captain, the mission mate of each mission, and the minion. Distinct roles,
//! distinct types.
//!
//! - The [`Captain`] coordinates a board and is the one the user talks to.
//! - A [`MissionMate`] owns one mission and reports to the captain.
//! - The [`Minion`] runs the board day to day, reviews, and reaches the user through the Inbox.

pub mod nudge;
pub mod obligations;
pub mod report;
pub mod updates;

use serde::{Deserialize, Serialize};

use crate::agent_runtime::{RexAgentRef, RuntimeKind};
use crate::ids::{MessageId, MissionId, ThreadId};
use crate::time::Timestamp;

/// The thread (or Rex pane) a coordinator runs in.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CoordinatorThread {
    #[serde(rename = "threadID")]
    pub thread_id: ThreadId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
    pub started_at: Timestamp,
    /// The [`updates::CURRENT_VERSION`] this thread has been told about. `None` for a thread adopted rather than
    /// started by Clawban: it gets every change so far.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instructions_version: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runtime: Option<RuntimeKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rex: Option<RexAgentRef>,
}

impl CoordinatorThread {
    /// A thread nothing more is known about.
    pub fn new(thread_id: impl Into<ThreadId>, started_at: Timestamp) -> Self {
        Self {
            thread_id: thread_id.into(),
            link: None,
            started_at,
            instructions_version: None,
            runtime: None,
            rex: None,
        }
    }

    /// The runtime it runs in: the one recorded, else Rex when it has a Rex pane.
    pub fn effective_runtime(&self) -> RuntimeKind {
        self.runtime.unwrap_or(if self.rex.is_some() {
            RuntimeKind::Rex
        } else {
            RuntimeKind::T3
        })
    }
}

/// The one thread that coordinates a board and talks with the user.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Captain {
    pub thread: CoordinatorThread,
}

/// The second thread that runs a board day to day and gets its events, so the captain only talks with the user.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Minion {
    pub thread: CoordinatorThread,
}

/// The thread that owns one mission.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct MissionMate {
    #[serde(flatten)]
    pub thread: CoordinatorThread,
    /// The mission is over and Clawban has settled (T3) or stopped (Rex) the thread.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub settled: bool,
}

impl Captain {
    /// A captain in this thread.
    pub fn new(thread_id: impl Into<ThreadId>, started_at: Timestamp) -> Self {
        Self {
            thread: CoordinatorThread::new(thread_id, started_at),
        }
    }
}

impl Minion {
    /// A minion in this thread.
    pub fn new(thread_id: impl Into<ThreadId>, started_at: Timestamp) -> Self {
        Self {
            thread: CoordinatorThread::new(thread_id, started_at),
        }
    }
}

impl MissionMate {
    /// A mission mate in this thread.
    pub fn new(thread_id: impl Into<ThreadId>, started_at: Timestamp) -> Self {
        Self {
            thread: CoordinatorThread::new(thread_id, started_at),
            settled: false,
        }
    }

    /// Whether `id` names this mate: its thread, or its Rex agent or block.
    pub fn answers_to(&self, id: &ThreadId) -> bool {
        let rex = self.thread.rex.as_ref();
        self.thread.thread_id == *id
            || rex.is_some_and(|r| {
                r.agent_id.as_str() == id.as_str() || r.block_id.as_str() == id.as_str()
            })
    }
}

/// Which live session wrote a coordinator's latest handoff digest, and where it put it.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HandoffDigest {
    #[serde(rename = "sessionID")]
    pub session_id: ThreadId,
    pub written_at: Timestamp,
    #[serde(rename = "pathOrCanvasID")]
    pub path_or_canvas_id: String,
}

/// A note on a board's message board: a mission mate posting to the captain, or the captain or the user writing to
/// a mission mate.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CrewMessage {
    pub id: MessageId,
    pub from: CrewMember,
    /// The mission it's about.
    #[serde(rename = "missionID", default, skip_serializing_if = "Option::is_none")]
    pub mission_id: Option<MissionId>,
    /// `None` when it isn't addressed to anyone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<CrewMember>,
    pub text: String,
    pub created_at: Timestamp,
}

impl CrewMessage {
    /// Most messages a board keeps.
    pub const KEEP: usize = 200;
    /// Longest text a message keeps, in characters.
    pub const TEXT_LIMIT: usize = 4000;
}

/// Who wrote or got a [`CrewMessage`]. Saved in words: `board captain`, `mission mate: <title>` or `user`.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(from = "String", into = "String")]
pub enum CrewMember {
    Captain,
    /// The mate of the mission with this title.
    MissionMate(String),
    User,
    /// Anyone else, as written.
    Other(String),
}

impl From<String> for CrewMember {
    fn from(text: String) -> Self {
        match text.as_str() {
            "board captain" => Self::Captain,
            "user" => Self::User,
            _ => match text.strip_prefix("mission mate: ") {
                Some(title) => Self::MissionMate(title.to_owned()),
                None => Self::Other(text),
            },
        }
    }
}

impl From<CrewMember> for String {
    fn from(member: CrewMember) -> Self {
        match member {
            CrewMember::Captain => "board captain".to_owned(),
            CrewMember::MissionMate(title) => format!("mission mate: {title}"),
            CrewMember::User => "user".to_owned(),
            CrewMember::Other(text) => text,
        }
    }
}

/// The user's standing instructions for a captain: the ones for every board, then the board's own. `None` when there
/// are none.
pub fn standing_instructions(
    for_every_board: Option<&str>,
    for_this_board: Option<&str>,
) -> Option<String> {
    let clean = |text: Option<&str>| {
        text.map(str::trim)
            .filter(|t| !t.is_empty())
            .map(str::to_owned)
    };
    match (clean(for_every_board), clean(for_this_board)) {
        (Some(all), Some(own)) => {
            Some(format!("For every board:\n{all}\n\nFor this board:\n{own}"))
        }
        (one, other) => one.or(other),
    }
}

/// [`standing_instructions`] as a section of a captain's prompt; empty when there are none.
pub fn standing_instructions_section(
    for_every_board: Option<&str>,
    for_this_board: Option<&str>,
) -> String {
    standing_instructions(for_every_board, for_this_board).map_or_else(String::new, |text| {
        format!(
            "\n\n## The user's standing instructions\nFollow these on every card and event, on top of the rules above. \
             They can change: `clawban_board_status` always returns the current ones.\n\n{text}"
        )
    })
}

#[cfg(test)]
mod tests;
