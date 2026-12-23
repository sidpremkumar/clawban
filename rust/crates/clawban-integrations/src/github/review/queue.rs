//! The review queue: the pull requests some searches find, plus those pinned by hand.

use std::collections::HashMap;
use std::fmt::Write as _;

use clawban_domain::pr::{PrReview, PrState};
use serde::Deserialize;

use super::nodes::{PrNode, Viewer};
use super::{PrSummary, TIMEOUT};
use crate::github::client::{Answer, Client, GhError, Var};
use crate::github::wire::{Lenient, Nodes, RateLimit, nodes};
use clawban_domain::pr::ids::PrId;

const SEARCH: &str = include_str!("../queries/review_search.graphql");
const SUMMARY: &str = include_str!("../queries/review_summary.graphql");

/// What a queue holds now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Queue {
    /// The login asking; empty when no answer gave it.
    pub viewer: String,
    /// Each once, the last to change first.
    pub prs: Vec<PrSummary>,
    /// Why part of it is missing.
    pub error: Option<GhError>,
}

/// Where a pull request sits in the queue.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Section {
    ToReview,
    ChangesRequested,
    Approved,
    Drafts,
    /// Merged or closed.
    Done,
}

impl Section {
    pub fn of(pr: &PrSummary) -> Self {
        match (pr.state, pr.review) {
            (PrState::Merged | PrState::Closed, _) => Self::Done,
            _ if pr.is_draft => Self::Drafts,
            (_, PrReview::ChangesRequested) => Self::ChangesRequested,
            (_, PrReview::Approved) => Self::Approved,
            (_, PrReview::ReviewRequired | PrReview::None) => Self::ToReview,
        }
    }
}

/// Runs each search (GitHub's own syntax) and reads the pinned ones no search found. Fails only when it has nothing to
/// show. It asks even while [`Client::paused`], so what polls it checks that first.
pub fn load(client: &Client, searches: &[String], pinned: &[PrId]) -> Result<Queue, GhError> {
    let mut viewer = String::new();
    let mut error = None;
    let mut found: HashMap<PrId, PrSummary> = HashMap::new();
    let mut take = |found: &mut HashMap<_, _>, result: Result<Found, GhError>| match result {
        Ok(result) => {
            if viewer.is_empty() {
                viewer = result.viewer;
            }
            found.extend(result.prs.into_iter().map(|pr| (pr.id.clone(), pr)));
            error = error.take().or(result.refused);
        }
        Err(why) => {
            error.get_or_insert(why);
        }
    };
    for text in searches.iter().filter(|s| !s.trim().is_empty()) {
        take(&mut found, search(client, text));
    }
    let missing: Vec<&PrId> = pinned.iter().filter(|id| !found.contains_key(id)).collect();
    if !missing.is_empty() {
        take(&mut found, read_pinned(client, &missing));
    }
    match error {
        Some(why) if found.is_empty() => Err(why),
        error => {
            let mut prs: Vec<_> = found.into_values().collect();
            prs.sort_by(|a, b| (b.updated_at, &a.id).cmp(&(a.updated_at, &b.id)));
            Ok(Queue { viewer, prs, error })
        }
    }
}

pub(super) struct Found {
    pub viewer: String,
    pub prs: Vec<PrSummary>,
    /// Why some it should have aren't there.
    pub refused: Option<GhError>,
}

pub(super) fn search(client: &Client, text: &str) -> Result<Found, GhError> {
    #[derive(Deserialize)]
    struct Data {
        #[serde(rename = "rateLimit")]
        rate_limit: Option<RateLimit>,
        viewer: Option<Viewer>,
        search: Option<Nodes<Lenient<PrNode>>>,
    }
    let query = format!("{SEARCH}{SUMMARY}");
    let vars = [Var::Text("q", &only_prs(text))];
    let Answer { data, refused } = client.graphql::<Data>(&query, &vars, TIMEOUT)?;
    client.note_budget(data.rate_limit);
    Ok(Found {
        viewer: data.viewer.map(|v| v.login).unwrap_or_default(),
        prs: nodes(data.search)
            .into_iter()
            .filter_map(Lenient::read)
            .filter_map(PrNode::summary)
            .collect(),
        refused,
    })
}

/// A search without `is:pr` would find issues as well.
fn only_prs(search: &str) -> String {
    let search = search.trim();
    if search.contains("is:pr") || search.contains("type:pr") {
        search.to_owned()
    } else {
        format!("is:pr {search}")
    }
}

fn read_pinned(client: &Client, prs: &[&PrId]) -> Result<Found, GhError> {
    #[derive(Deserialize)]
    struct Data {
        #[serde(rename = "rateLimit")]
        rate_limit: Option<RateLimit>,
        viewer: Option<Viewer>,
        #[serde(flatten)]
        repos: HashMap<String, Option<Repo>>,
    }
    #[derive(Deserialize)]
    struct Repo {
        #[serde(rename = "pullRequest")]
        pull_request: Option<PrNode>,
    }
    let Answer { data, refused } = client.graphql::<Data>(&pinned_query(prs), &[], TIMEOUT)?;
    client.note_budget(data.rate_limit);
    Ok(Found {
        viewer: data.viewer.map(|v| v.login).unwrap_or_default(),
        prs: data
            .repos
            .into_values()
            .filter_map(|repo| repo?.pull_request?.summary())
            .collect(),
        refused,
    })
}

/// All of them in one query, an aliased field each. A [`PrId`]'s names are safe to write into it.
pub(in crate::github) fn pinned_query(prs: &[&PrId]) -> String {
    let mut query = "query{rateLimit{remaining resetAt} viewer{login}".to_owned();
    for (i, pr) in prs.iter().enumerate() {
        // Writing to a String can't fail.
        let _ = write!(
            query,
            " p{i}:repository(owner:\"{}\",name:\"{}\"){{pullRequest(number:{}){{...S}}}}",
            pr.repo.owner(),
            pr.repo.name(),
            pr.number
        );
    }
    query + "}" + SUMMARY
}
