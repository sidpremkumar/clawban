//! The shapes GitHub's GraphQL answers share. Words Clawban doesn't know read as "none" or "unknown", so a new one
//! doesn't lose the whole answer.

use clawban_domain::pr::{PrChecks, PrMergeable, PrReview};
use clawban_domain::time::Timestamp;
use serde::Deserialize;
use serde::de::IgnoredAny;

/// What is left of the hourly GraphQL budget.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RateLimit {
    pub remaining: u32,
    pub reset_at: Timestamp,
}

/// A `T`, or anything else, which is skipped.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub(super) enum Lenient<T> {
    Read(T),
    Other(IgnoredAny),
}

impl<T> Lenient<T> {
    pub fn read(self) -> Option<T> {
        match self {
            Self::Read(value) => Some(value),
            Self::Other(_) => None,
        }
    }
}

/// A connection's nodes. GitHub may leave gaps for what the viewer can't see.
#[derive(Debug, Deserialize)]
pub(super) struct Nodes<T> {
    nodes: Option<Vec<Option<T>>>,
}

impl<T> Nodes<T> {
    pub fn into_vec(self) -> Vec<T> {
        self.nodes.into_iter().flatten().flatten().collect()
    }

    pub fn first(&self) -> Option<&T> {
        self.nodes.iter().flatten().flatten().next()
    }
}

/// The nodes of a connection that may be missing.
pub(super) fn nodes<T>(connection: Option<Nodes<T>>) -> Vec<T> {
    connection.map(Nodes::into_vec).unwrap_or_default()
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub(super) enum Decision {
    Approved,
    ChangesRequested,
    ReviewRequired,
    #[serde(other)]
    Unknown,
}

pub(super) fn review(decision: Option<Decision>) -> PrReview {
    match decision {
        Some(Decision::Approved) => PrReview::Approved,
        Some(Decision::ChangesRequested) => PrReview::ChangesRequested,
        Some(Decision::ReviewRequired) => PrReview::ReviewRequired,
        Some(Decision::Unknown) | None => PrReview::None,
    }
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub(super) enum StatusState {
    Success,
    Failure,
    Error,
    Pending,
    Expected,
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub(super) enum MergeableState {
    Mergeable,
    Conflicting,
    #[serde(other)]
    Unknown,
}

pub(super) fn mergeable(state: Option<MergeableState>) -> PrMergeable {
    match state {
        Some(MergeableState::Mergeable) => PrMergeable::Mergeable,
        Some(MergeableState::Conflicting) => PrMergeable::Conflicting,
        Some(MergeableState::Unknown) | None => PrMergeable::Unknown,
    }
}

/// The last commit with its checks. `C` is what is read about each check.
#[derive(Debug, Deserialize)]
pub(super) struct CommitNode<C> {
    commit: Commit<C>,
}

#[derive(Debug, Deserialize)]
struct Commit<C> {
    #[serde(rename = "statusCheckRollup")]
    rollup: Option<Rollup<C>>,
}

#[derive(Debug, Deserialize)]
pub(super) struct Rollup<C> {
    state: Option<StatusState>,
    contexts: Option<Nodes<C>>,
}

/// The checks of the last commit: folded into one state, and each of them when they were asked for.
pub(super) fn checks<C>(commits: Option<Nodes<CommitNode<C>>>) -> (PrChecks, Vec<C>) {
    let Some(rollup) = nodes(commits).pop().and_then(|c| c.commit.rollup) else {
        return (PrChecks::None, Vec::new());
    };
    let folded = match rollup.state {
        Some(StatusState::Success) => PrChecks::Passing,
        Some(StatusState::Failure | StatusState::Error) => PrChecks::Failing,
        Some(StatusState::Pending | StatusState::Expected) => PrChecks::Pending,
        Some(StatusState::Unknown) | None => PrChecks::None,
    };
    (folded, nodes(rollup.contexts))
}
