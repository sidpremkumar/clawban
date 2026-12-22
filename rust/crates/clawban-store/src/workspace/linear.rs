//! What each board and Linear agreed on after their last sync. Which side changed since is told from it, field by
//! field.

use std::collections::BTreeMap;

use clawban_domain::card::Priority;
use clawban_domain::ids::{BoardId, LinearIssueId, LinearStateId};
use serde::{Deserialize, Serialize};

use super::shared::Shared;

/// The synced fields of an issue, as both sides had them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgreedIssue {
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub priority: Priority,
    /// "yyyy-MM-dd".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due: Option<String>,
    /// `None` when it wasn't known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<LinearStateId>,
}

/// One board's issues.
pub type AgreedIssues = BTreeMap<LinearIssueId, AgreedIssue>;

/// Every synced board's issues. A board that isn't here has nothing to compare with yet.
pub type LinearSnapshots = BTreeMap<BoardId, Shared<AgreedIssues>>;
