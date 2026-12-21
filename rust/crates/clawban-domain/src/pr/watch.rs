//! Pull requests a coordinator asked Clawban to watch.

use serde::{Deserialize, Serialize};

use super::{PrChecks, PrDetails, PrMergeable, PrReview, PrState};
use crate::ids::{CardId, ThreadId};
use crate::time::Timestamp;

/// A pull request a board's coordinator asked Clawban to watch until it merges or closes.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrWatch {
    /// `https://github.com/owner/repo/pull/N`.
    pub url: String,
    pub number: u64,
    /// The coordinator thread that asked, and that hears about it.
    #[serde(rename = "threadID")]
    pub thread_id: ThreadId,
    pub since: Timestamp,
    /// What the watcher promised, in its words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
    /// What the watcher was last told. `None`: nothing is known yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_reported: Option<PrWatchSnapshot>,
    /// The card on this board whose pull request it is.
    #[serde(rename = "cardID", default, skip_serializing_if = "Option::is_none")]
    pub card_id: Option<CardId>,
}

/// The parts of a pull request a watcher hears about.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrWatchSnapshot {
    pub state: PrState,
    pub is_draft: bool,
    pub review: PrReview,
    pub checks: PrChecks,
    pub conflicting: bool,
    pub in_merge_queue: bool,
}

impl From<&PrDetails> for PrWatchSnapshot {
    fn from(d: &PrDetails) -> Self {
        Self {
            state: d.state,
            is_draft: d.is_draft,
            review: d.review,
            checks: d.checks,
            conflicting: d.mergeable == PrMergeable::Conflicting,
            in_merge_queue: d.in_merge_queue,
        }
    }
}

impl PrWatchSnapshot {
    /// Open, not a draft, approved (or no review needed), checks passing (or none), no conflicts and not queued:
    /// someone can press merge.
    pub fn is_ready_to_merge(&self) -> bool {
        self.state == PrState::Open
            && !self.is_draft
            && matches!(self.review, PrReview::Approved | PrReview::None)
            && matches!(self.checks, PrChecks::Passing | PrChecks::None)
            && !self.conflicting
            && !self.in_merge_queue
    }
}
