//! Pull requests: state, checks, reviews, labels and review commands.

pub mod action;
pub mod events;
pub mod ids;
pub mod labels;
pub mod link;
pub mod list;
pub mod status;
pub mod watch;

use serde::{Deserialize, Serialize};

use crate::time::Timestamp;
use labels::Label;

/// Whether a pull request is open, as GitHub counts it (a draft is open).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PrState {
    #[serde(alias = "OPEN")]
    Open,
    #[serde(alias = "MERGED")]
    Merged,
    #[serde(alias = "CLOSED")]
    Closed,
}

impl PrState {
    /// The word GitHub uses, in lowercase.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Merged => "merged",
            Self::Closed => "closed",
        }
    }
}

/// A pull request an agent opened, as its runtime reported it.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PullRequestRef {
    pub number: u64,
    pub url: String,
    /// `None` until something says; it counts as not done.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<PrState>,
    /// "owner/repo", when the runtime gave it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repository: Option<String>,
}

/// A pull request's check runs and status contexts folded into one state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PrChecks {
    Passing,
    Failing,
    Pending,
    #[default]
    None,
}

/// GitHub's review decision.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PrReview {
    Approved,
    ChangesRequested,
    ReviewRequired,
    #[default]
    None,
}

/// Whether a pull request merges cleanly. GitHub works it out lazily, so a fresh push often reads `Unknown`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PrMergeable {
    Mergeable,
    Conflicting,
    #[default]
    Unknown,
}

/// What GitHub says about a pull request, beyond what the runtime knows.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrDetails {
    pub url: String,
    pub number: u64,
    pub title: String,
    pub state: PrState,
    pub is_draft: bool,
    pub review: PrReview,
    pub checks: PrChecks,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub additions: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deletions: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub head_ref_name: Option<String>,
    #[serde(rename = "headSHA", default, skip_serializing_if = "Option::is_none")]
    pub head_sha: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merged_at: Option<Timestamp>,
    #[serde(default)]
    pub in_merge_queue: bool,
    /// Its place in the queue, from 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub queue_position: Option<u32>,
    /// It merges by itself once checks and reviews pass.
    #[serde(default)]
    pub auto_merge: bool,
    #[serde(default)]
    pub mergeable: PrMergeable,
    /// The description's Proof section.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proof_text: Option<String>,
    /// Its first few, for a row to show.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<Label>,
}

impl PrDetails {
    /// An open pull request nothing more is known about.
    pub fn open(number: u64, url: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            url: url.into(),
            number,
            title: title.into(),
            state: PrState::Open,
            is_draft: false,
            review: PrReview::None,
            checks: PrChecks::None,
            additions: None,
            deletions: None,
            head_ref_name: None,
            head_sha: None,
            merged_at: None,
            in_merge_queue: false,
            queue_position: None,
            auto_merge: false,
            mergeable: PrMergeable::Unknown,
            proof_text: None,
            labels: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests;
