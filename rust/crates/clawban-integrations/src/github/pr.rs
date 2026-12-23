//! Reading pull requests: by number, by branch, the open ones of a repo, and many at once.

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;
use std::time::Duration;

use clawban_domain::mission::proof;
use clawban_domain::pr::{PrDetails, PrState};
use clawban_domain::time::Timestamp;
use serde::Deserialize;
use serde::de::IgnoredAny;

use super::client::{Client, GhError, Var, repo_vars};
use super::labels::LabelNode;
use super::wire::{self, CommitNode, Decision, Lenient, MergeableState, Nodes, RateLimit};
use clawban_domain::pr::ids::{PrId, RepoId};

/// Most pull requests in one [`Batch`]. It costs one GraphQL point, however many it has.
pub const BATCH_SIZE: usize = 20;
const TIMEOUT: Duration = Duration::from_secs(30);
/// Most pages of a repo's open pull requests to read, 50 on each.
const MAX_PAGES: usize = 20;

/// The fields every query here reads. The description is read for its Proof section only.
pub(super) const FIELDS: &str = include_str!("queries/pr_fields.graphql");
const OPEN_PRS: &str = include_str!("queries/open_prs.graphql");
const PRS_BY_BRANCH: &str = include_str!("queries/prs_by_branch.graphql");

/// Everything GitHub listed, or the first part of a very long list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listed<T> {
    pub items: Vec<T>,
    /// There are more than were read.
    pub is_cut: bool,
}

/// One pull request.
pub fn by_number(client: &Client, pr: &PrId) -> Result<PrDetails, GhError> {
    let url = pr.url();
    let answer = client.graphql::<BatchData>(&Batch::build([url.as_str()]).query, &[], TIMEOUT)?;
    client.note_budget(answer.data.rate_limit);
    let missing = answer.missing();
    let mut repos = answer.data.repos.into_values().flatten();
    repos
        .find_map(|prs| prs.into_values().find_map(Lenient::read))
        .map(PrNode::details)
        .ok_or(missing)
}

/// The latest five pull requests from `branch`, whatever their state, the last to change first. Those from a fork's
/// branch with the same name are left out.
pub fn by_branch(client: &Client, repo: &RepoId, branch: &str) -> Result<Vec<PrDetails>, GhError> {
    let [owner, name] = repo_vars(repo);
    let vars = [owner, name, Var::Text("branch", branch)];
    let answer = client.graphql::<ListData>(&format!("{PRS_BY_BRANCH}{FIELDS}"), &vars, TIMEOUT)?;
    client.note_budget(answer.data.rate_limit);
    let missing = answer.missing();
    let page = answer.data.repository.ok_or(missing)?.pull_requests;
    let prs = page.nodes.into_vec().into_iter();
    let own = prs.filter(|pr| pr.is_cross_repository == Some(false));
    Ok(own.map(PrNode::details).collect())
}

/// A repo's open pull requests, drafts included, newest first.
pub fn open_prs(client: &Client, repo: &RepoId) -> Result<Listed<PrDetails>, GhError> {
    let query = format!("{OPEN_PRS}{FIELDS}");
    let mut items = Vec::new();
    let mut after: Option<String> = None;
    for _ in 0..MAX_PAGES {
        let mut vars = repo_vars(repo).to_vec();
        vars.extend(after.as_deref().map(|cursor| Var::Text("after", cursor)));
        let answer = client.graphql::<ListData>(&query, &vars, TIMEOUT)?;
        client.note_budget(answer.data.rate_limit);
        let missing = answer.missing();
        let page = answer.data.repository.ok_or(missing)?.pull_requests;
        items.extend(details(page.nodes));
        after = page
            .page_info
            .filter(|p| p.has_next_page)
            .and_then(|p| p.end_cursor);
        if after.is_none() {
            break;
        }
    }
    Ok(Listed {
        items,
        is_cut: after.is_some(),
    })
}

/// One query for many pull requests: each is an aliased field under its repository.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Batch {
    pub query: String,
    /// Each link's aliases in the answer: its repository's and its own.
    pub slots: BTreeMap<String, (String, String)>,
    /// What isn't a pull request's link, and isn't asked for.
    pub invalid: Vec<String>,
}

/// What GitHub said about a batch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fetched {
    /// By the link that was asked for.
    pub details: HashMap<String, PrDetails>,
    /// Asked for, but GitHub has no such pull request, or not for this login.
    pub missing: Vec<String>,
}

impl Batch {
    /// Asks for each link once. Names go into the query text, so only links with GitHub's own name characters count.
    pub fn build<'a>(urls: impl IntoIterator<Item = &'a str>) -> Self {
        let mut repos: Vec<(RepoId, String)> = Vec::new();
        let mut slots = BTreeMap::new();
        let mut invalid: Vec<String> = Vec::new();
        for url in urls {
            if slots.contains_key(url) || invalid.iter().any(|i| i == url) {
                continue;
            }
            let Some(pr) = PrId::parse(url) else {
                invalid.push(url.to_owned());
                continue;
            };
            let index = repos
                .iter()
                .position(|(repo, _)| *repo == pr.repo)
                .unwrap_or_else(|| {
                    repos.push((pr.repo, String::new()));
                    repos.len() - 1
                });
            let alias = format!("p{}", slots.len());
            // Writing to a String can't fail.
            let _ = write!(
                repos[index].1,
                " {alias}:pullRequest(number:{}){{...F}}",
                pr.number
            );
            slots.insert(url.to_owned(), (format!("r{index}"), alias));
        }
        let mut query = "query{rateLimit{remaining resetAt}".to_owned();
        for (i, (repo, fields)) in repos.iter().enumerate() {
            let _ = write!(
                query,
                " r{i}:repository(owner:\"{}\",name:\"{}\"){{{}}}",
                repo.owner(),
                repo.name(),
                fields.trim_start()
            );
        }
        query.push('}');
        query.push_str(FIELDS);
        Self {
            query,
            slots,
            invalid,
        }
    }

    /// Asks GitHub. A pull request that is gone is [`Fetched::missing`], not an error.
    pub fn fetch(&self, client: &Client) -> Result<Fetched, GhError> {
        let answer = client.graphql::<BatchData>(&self.query, &[], TIMEOUT)?;
        client.note_budget(answer.data.rate_limit);
        let mut repos = answer.data.repos;
        let mut fetched = Fetched {
            details: HashMap::new(),
            missing: Vec::new(),
        };
        for (url, (repo, pr)) in &self.slots {
            let node = repos
                .get_mut(repo)
                .and_then(Option::as_mut)
                .and_then(|prs| prs.remove(pr))
                .and_then(Lenient::read);
            match node {
                Some(node) => {
                    fetched.details.insert(url.clone(), node.details());
                }
                None => fetched.missing.push(url.clone()),
            }
        }
        Ok(fetched)
    }
}

#[derive(Deserialize)]
struct BatchData {
    #[serde(rename = "rateLimit")]
    rate_limit: Option<RateLimit>,
    /// `None` for a repository that is gone.
    #[serde(flatten)]
    repos: HashMap<String, Option<HashMap<String, Lenient<PrNode>>>>,
}

#[derive(Deserialize)]
struct ListData {
    #[serde(rename = "rateLimit")]
    rate_limit: Option<RateLimit>,
    repository: Option<ListRepo>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ListRepo {
    pull_requests: Page,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Page {
    #[serde(flatten)]
    nodes: Nodes<PrNode>,
    page_info: Option<PageInfo>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PageInfo {
    has_next_page: bool,
    end_cursor: Option<String>,
}

fn details(nodes: Nodes<PrNode>) -> Vec<PrDetails> {
    nodes.into_vec().into_iter().map(PrNode::details).collect()
}

/// The fields of `queries/pr_fields.graphql`, and one only `queries/prs_by_branch.graphql` asks for.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PrNode {
    number: u64,
    url: String,
    title: Option<String>,
    body: Option<String>,
    state: Option<PrState>,
    is_draft: Option<bool>,
    review_decision: Option<Decision>,
    additions: Option<u64>,
    deletions: Option<u64>,
    head_ref_name: Option<String>,
    head_ref_oid: Option<String>,
    merged_at: Option<Timestamp>,
    mergeable: Option<MergeableState>,
    is_in_merge_queue: Option<bool>,
    merge_queue_entry: Option<QueueEntry>,
    auto_merge_request: Option<IgnoredAny>,
    commits: Option<Nodes<CommitNode<IgnoredAny>>>,
    labels: Option<Nodes<LabelNode>>,
    /// Its branch is in a fork, or was in one that is gone.
    is_cross_repository: Option<bool>,
}

#[derive(Deserialize)]
struct QueueEntry {
    position: Option<u32>,
}

impl PrNode {
    fn details(self) -> PrDetails {
        // An entry means queued, whatever the flag says.
        let in_merge_queue =
            self.is_in_merge_queue == Some(true) || self.merge_queue_entry.is_some();
        PrDetails {
            url: self.url,
            number: self.number,
            title: self.title.unwrap_or_default(),
            state: self.state.unwrap_or(PrState::Open),
            is_draft: self.is_draft.unwrap_or_default(),
            review: wire::review(self.review_decision),
            checks: wire::checks(self.commits).0,
            additions: self.additions,
            deletions: self.deletions,
            head_ref_name: self.head_ref_name,
            head_sha: self
                .head_ref_oid
                .map(|sha| sha.trim().to_owned())
                .filter(|sha| !sha.is_empty()),
            merged_at: self.merged_at,
            in_merge_queue,
            queue_position: self.merge_queue_entry.and_then(|entry| entry.position),
            auto_merge: self.auto_merge_request.is_some(),
            mergeable: wire::mergeable(self.mergeable),
            proof_text: proof::section(self.body.as_deref()),
            labels: wire::nodes(self.labels)
                .into_iter()
                .map(LabelNode::label)
                .collect(),
        }
    }
}
