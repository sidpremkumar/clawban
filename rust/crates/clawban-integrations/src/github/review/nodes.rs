//! A pull request as the review queries return it.

use std::collections::BTreeMap;

use clawban_domain::pr::PrState;
use clawban_domain::time::Timestamp;
use serde::Deserialize;
use serde::de::IgnoredAny;

use super::{
    Check, CheckOutcome, MergeState, Person, PrDetail, PrSummary, ReviewState, Reviewer,
    ReviewerName, Side, Thread, ThreadComment, TimelineItem, plain_login,
};
use crate::github::labels::LabelNode;
use crate::github::wire::{self, CommitNode, Decision, MergeableState, Nodes, StatusState, nodes};
use clawban_domain::pr::ids::{PrId, RepoId};

#[derive(Deserialize)]
pub struct Viewer {
    pub login: String,
}

/// The fields of `review_summary.graphql` and `review_detail.graphql`; the summary leaves many out.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrNode {
    number: u64,
    title: String,
    url: String,
    state: PrState,
    is_draft: Option<bool>,
    merged: Option<bool>,
    review_decision: Option<Decision>,
    additions: Option<u64>,
    deletions: Option<u64>,
    changed_files: Option<u64>,
    updated_at: Option<Timestamp>,
    author: Option<Person>,
    repository: Option<RepoNode>,
    comments: Option<Comments>,
    labels: Option<Nodes<LabelNode>>,
    viewer_latest_review: Option<LatestReview>,
    viewer_latest_review_request: Option<IgnoredAny>,
    commits: Option<Nodes<CommitNode<CheckNode>>>,
    review_threads: Option<Nodes<ThreadNode>>,

    body: Option<String>,
    #[serde(rename = "bodyHTML")]
    body_html: Option<String>,
    base_ref_name: Option<String>,
    head_ref_name: Option<String>,
    head_ref_oid: Option<String>,
    mergeable: Option<MergeableState>,
    merge_state_status: Option<MergeState>,
    viewer_can_merge_as_admin: Option<bool>,
    review_requests: Option<Nodes<RequestNode>>,
    latest_reviews: Option<Nodes<LatestReview>>,
    reviews: Option<Nodes<CommentNode>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RepoNode {
    name_with_owner: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Comments {
    total_count: Option<u64>,
    #[serde(flatten)]
    listed: Nodes<CommentNode>,
}

/// A comment, a review, or a comment in a thread.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CommentNode {
    #[serde(default)]
    id: String,
    state: Option<ReviewState>,
    body: Option<String>,
    #[serde(rename = "bodyHTML")]
    body_html: Option<String>,
    created_at: Option<Timestamp>,
    submitted_at: Option<Timestamp>,
    url: Option<String>,
    author: Option<Person>,
}

#[derive(Deserialize)]
struct LatestReview {
    state: ReviewState,
    author: Option<Person>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RequestNode {
    requested_reviewer: Option<RequestedReviewer>,
}

#[derive(Deserialize)]
#[serde(tag = "__typename")]
enum RequestedReviewer {
    User(Person),
    Team {
        name: String,
    },
    /// An app, or whatever GitHub adds next.
    #[serde(other)]
    Other,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ThreadNode {
    #[serde(default)]
    id: String,
    #[serde(default)]
    path: String,
    line: Option<u32>,
    original_line: Option<u32>,
    start_line: Option<u32>,
    diff_side: Option<Side>,
    is_resolved: Option<bool>,
    is_outdated: Option<bool>,
    comments: Option<Nodes<CommentNode>>,
}

#[derive(Deserialize)]
#[serde(tag = "__typename", rename_all_fields = "camelCase")]
enum CheckNode {
    CheckRun {
        name: String,
        status: Option<String>,
        conclusion: Option<String>,
        details_url: Option<String>,
        started_at: Option<Timestamp>,
        completed_at: Option<Timestamp>,
        is_required: Option<bool>,
    },
    StatusContext {
        context: String,
        state: Option<StatusState>,
        target_url: Option<String>,
        description: Option<String>,
        is_required: Option<bool>,
    },
    #[serde(other)]
    Other,
}

impl PrNode {
    /// `None` when it doesn't say which repository it is in.
    pub fn summary(self) -> Option<PrSummary> {
        let id = match &self.repository {
            Some(repo) => PrId {
                repo: RepoId::parse(&repo.name_with_owner)?,
                number: self.number,
            },
            None => PrId::parse(&self.url)?,
        };
        Some(self.split(id).0)
    }

    pub fn detail(mut self, id: PrId, viewer: String) -> PrDetail {
        let asked = nodes(self.review_requests.take())
            .into_iter()
            .filter_map(|node| match node.requested_reviewer? {
                RequestedReviewer::User(person) => Some(ReviewerName::Person(person)),
                RequestedReviewer::Team { name } => Some(ReviewerName::Team(name)),
                RequestedReviewer::Other => None,
            });
        let mut reviewers: Vec<Reviewer> =
            asked.map(|who| Reviewer { who, review: None }).collect();
        for review in nodes(self.latest_reviews.take()) {
            let Some(person) = review
                .author
                .filter(|_| review.state != ReviewState::Pending)
            else {
                continue;
            };
            // Someone who reviewed and was asked again counts as asked.
            let is_listed = reviewers
                .iter()
                .any(|r| matches!(&r.who, ReviewerName::Person(p) if p.login == person.login));
            if !is_listed {
                reviewers.push(Reviewer {
                    who: ReviewerName::Person(person),
                    review: Some(review.state),
                });
            }
        }
        let reviews = nodes(self.reviews.take());
        let (body, body_html) = (self.body.take(), self.body_html.take());
        let (base, head) = (self.base_ref_name.take(), self.head_ref_name.take());
        let head_sha = self.head_ref_oid.take();
        let mergeable = wire::mergeable(self.mergeable);
        let merge_state = self.merge_state_status.unwrap_or_default();
        let can_merge_as_admin = self.viewer_can_merge_as_admin.unwrap_or_default();
        let (summary, parts) = self.split(id);
        PrDetail {
            summary,
            body: body.unwrap_or_default(),
            body_html: body_html.unwrap_or_default(),
            base: base.unwrap_or_default(),
            head: head.unwrap_or_default(),
            head_sha: head_sha.unwrap_or_default(),
            mergeable,
            merge_state,
            can_merge_as_admin,
            reviewers,
            timeline: timeline(parts.comments, reviews),
            threads: parts.threads.into_iter().map(ThreadNode::thread).collect(),
            checks: parts
                .checks
                .into_iter()
                .filter_map(CheckNode::check)
                .collect(),
            viewer,
        }
    }

    fn split(self, id: PrId) -> (PrSummary, Parts) {
        let (comment_count, comments) = match self.comments {
            Some(comments) => (comments.total_count, comments.listed.into_vec()),
            None => (None, Vec::new()),
        };
        let threads = nodes(self.review_threads);
        let (folded, checks) = wire::checks(self.commits);
        let is_reviewed = self
            .viewer_latest_review
            .is_some_and(|review| review.state != ReviewState::Pending);
        let summary = PrSummary {
            id,
            title: self.title,
            author: self.author,
            state: if self.merged == Some(true) {
                PrState::Merged
            } else {
                self.state
            },
            is_draft: self.is_draft.unwrap_or_default(),
            review: wire::review(self.review_decision),
            checks: folded,
            additions: self.additions.unwrap_or_default(),
            deletions: self.deletions.unwrap_or_default(),
            changed_files: self.changed_files.unwrap_or_default(),
            comments: comment_count.unwrap_or_default(),
            updated_at: self.updated_at,
            labels: nodes(self.labels)
                .into_iter()
                .map(LabelNode::label)
                .collect(),
            is_reviewed_by_viewer: is_reviewed && self.viewer_latest_review_request.is_none(),
            open_threads: open_threads(&threads),
        };
        let parts = Parts {
            comments,
            threads,
            checks,
        };
        (summary, parts)
    }
}

/// What a summary only counts.
struct Parts {
    comments: Vec<CommentNode>,
    threads: Vec<ThreadNode>,
    checks: Vec<CheckNode>,
}

fn open_threads(threads: &[ThreadNode]) -> BTreeMap<String, usize> {
    let mut out = BTreeMap::new();
    for thread in threads.iter().filter(|t| t.is_resolved != Some(true)) {
        let opener = thread
            .comments
            .as_ref()
            .and_then(Nodes::first)
            .and_then(|comment| comment.author.as_ref());
        if let Some(opener) = opener {
            *out.entry(plain_login(&opener.login)).or_default() += 1;
        }
    }
    out
}

fn timeline(comments: Vec<CommentNode>, reviews: Vec<CommentNode>) -> Vec<TimelineItem> {
    let item = |node: CommentNode, review| TimelineItem {
        id: node.id,
        review,
        author: node.author,
        body: node.body.unwrap_or_default(),
        body_html: node.body_html.unwrap_or_default(),
        at: node.submitted_at.or(node.created_at),
        url: node.url,
    };
    let mut out: Vec<_> = comments.into_iter().map(|node| item(node, None)).collect();
    for node in reviews {
        let state = node.state.unwrap_or_default();
        // One that only holds line comments says nothing here; its threads show on the files.
        let is_silent = state == ReviewState::Commented
            && node.body.as_ref().is_none_or(|b| b.trim().is_empty());
        if !is_silent && state != ReviewState::Pending {
            out.push(item(node, Some(state)));
        }
    }
    out.sort_by_key(|item| item.at);
    out
}

impl ThreadNode {
    fn thread(self) -> Thread {
        Thread {
            id: self.id,
            path: self.path,
            line: self.line.or(self.original_line),
            start_line: self.start_line,
            side: self.diff_side.unwrap_or_default(),
            is_resolved: self.is_resolved.unwrap_or_default(),
            is_outdated: self.is_outdated.unwrap_or_default(),
            comments: nodes(self.comments)
                .into_iter()
                .map(|node| ThreadComment {
                    id: node.id,
                    author: node.author,
                    body: node.body.unwrap_or_default(),
                    at: node.created_at,
                    url: node.url,
                })
                .collect(),
        }
    }
}

impl CheckNode {
    fn check(self) -> Option<Check> {
        match self {
            Self::CheckRun {
                name,
                status,
                conclusion,
                details_url,
                started_at,
                completed_at,
                is_required,
            } => Some(Check {
                name,
                note: None,
                outcome: match (status.as_deref(), conclusion.as_deref()) {
                    (Some("COMPLETED"), Some("SUCCESS")) => CheckOutcome::Passed,
                    (Some("COMPLETED"), Some("SKIPPED" | "NEUTRAL")) => CheckOutcome::Skipped,
                    (Some("COMPLETED"), _) => CheckOutcome::Failed,
                    _ => CheckOutcome::Pending,
                },
                url: details_url,
                is_required: is_required.unwrap_or_default(),
                took: started_at
                    .zip(completed_at)
                    .filter(|(start, end)| end >= start)
                    .map(|(start, end)| end.since(start)),
            }),
            Self::StatusContext {
                context,
                state,
                target_url,
                description,
                is_required,
            } => Some(Check {
                name: context,
                note: description,
                outcome: match state {
                    Some(StatusState::Success) => CheckOutcome::Passed,
                    Some(StatusState::Pending | StatusState::Expected) => CheckOutcome::Pending,
                    _ => CheckOutcome::Failed,
                },
                url: target_url,
                is_required: is_required.unwrap_or_default(),
                took: None,
            }),
            Self::Other => None,
        }
    }
}
