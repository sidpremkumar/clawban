//! The two closing checks a mission runs once every stage has merged. They are checks, not pull requests.

use serde::{Deserialize, Serialize};

use super::strings::refusals::CheckError;
use super::text;
use crate::time::Timestamp;

const MAX_FINDINGS: usize = 12;
const LINE_LIMIT: usize = 400;

named_enum! {
    /// A closing check.
    pub enum CheckKind {
        Performance = "performance",
        Bugs = "bugs",
    }
}

named_enum! {
    /// How far a closing check has got.
    pub enum CheckState {
        /// Not asked for yet.
        Pending = "pending",
        Running = "running",
        Passed = "passed",
        Failed = "failed",
    }
}

named_enum! {
    /// Who reviews a plan or runs a check: the board's minion, else a coordinator.
    pub enum RunBy {
        Minion = "minion",
        /// The mission mate, or the captain when the mission has none.
        Coordinator = "mate",
    }
}

/// One closing check, and what it found.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct MissionCheck {
    pub kind: CheckKind,
    #[serde(default = "pending")]
    pub state: CheckState,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub findings: Vec<String>,
    /// Who runs it, then who reported it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<RunBy>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<Timestamp>,
}

const fn pending() -> CheckState {
    CheckState::Pending
}

impl MissionCheck {
    /// A check nobody has been asked to run.
    pub const fn new(kind: CheckKind) -> Self {
        Self {
            kind,
            state: CheckState::Pending,
            summary: String::new(),
            findings: Vec::new(),
            by: None,
            at: None,
        }
    }

    /// Both checks, not asked for yet.
    pub fn both() -> Vec<Self> {
        CheckKind::ALL.iter().copied().map(Self::new).collect()
    }

    /// It has a result.
    pub const fn has_reported(&self) -> bool {
        matches!(self.state, CheckState::Passed | CheckState::Failed)
    }
}

/// A check's result as its runner sent it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckDraft {
    pub by: RunBy,
    pub check: String,
    pub result: String,
    pub summary: String,
    pub findings: Vec<String>,
}

impl CheckDraft {
    /// The result to record, if the draft holds up.
    pub(super) fn accept(&self, now: Timestamp) -> Result<MissionCheck, CheckError> {
        let kind = CheckKind::parse(self.check.trim()).ok_or(CheckError::UnknownCheck)?;
        let state = match self.result.trim() {
            "pass" => CheckState::Passed,
            "fail" => CheckState::Failed,
            _ => return Err(CheckError::UnknownResult),
        };
        let summary = self.summary.trim();
        if summary.is_empty() {
            return Err(CheckError::NoSummary);
        }
        Ok(MissionCheck {
            kind,
            state,
            summary: text::first(summary, LINE_LIMIT),
            findings: text::entries(&self.findings, MAX_FINDINGS, LINE_LIMIT),
            by: Some(self.by),
            at: Some(now),
        })
    }
}
