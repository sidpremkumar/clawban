//! Finding the pull requests opened from agents' branches.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::time::Duration;

use clawban_domain::pr::{PrState, PullRequestRef};
use serde::Deserialize;

use super::client::{Client, GhError, Var, repo_vars};
use super::wire::{Nodes, RateLimit};
use crate::git::is_valid_ref;
use clawban_domain::pr::ids::RepoId;

/// Most branches to ask about in one call.
pub const BATCH_SIZE: usize = 20;
const TIMEOUT: Duration = Duration::from_secs(15);

/// The latest five pull requests of each branch, whatever their state, the last to change first. Those from a fork
/// are left out: anybody can have a branch with the same name there. A branch GitHub wasn't asked about isn't in the answer: its name isn't valid, or the budget ran low half way. Fails when nothing
/// could be read, and at once while the client is paused.
pub fn discover(
    client: &Client,
    repo: &RepoId,
    branches: &[String],
) -> Result<HashMap<String, Vec<PullRequestRef>>, GhError> {
    let mut seen = HashSet::new();
    let branches: Vec<&str> = branches
        .iter()
        .map(String::as_str)
        .filter(|b| is_valid_ref(b) && seen.insert(*b))
        .collect();
    let mut found = HashMap::new();
    let mut error = None;
    for batch in branches.chunks(BATCH_SIZE) {
        if let Some(why) = client.paused() {
            error = Some(why);
            break;
        }
        match ask(client, repo, batch) {
            Ok(some) => found.extend(some),
            Err(why) => error = Some(why),
        }
    }
    match error {
        Some(why) if found.is_empty() => Err(why),
        _ => Ok(found),
    }
}

fn ask(
    client: &Client,
    repo: &RepoId,
    branches: &[&str],
) -> Result<HashMap<String, Vec<PullRequestRef>>, GhError> {
    let names: Vec<String> = (0..branches.len()).map(|i| format!("b{i}")).collect();
    let mut vars = repo_vars(repo).to_vec();
    vars.extend(names.iter().zip(branches).map(|(n, b)| Var::Text(n, b)));
    let answer = client.graphql::<Data>(&query(branches.len()), &vars, TIMEOUT)?;
    client.note_budget(answer.data.rate_limit);
    let missing = answer.missing();
    let mut fields = answer.data.repository.ok_or(missing)?;
    Ok(branches
        .iter()
        .enumerate()
        .filter_map(|(i, branch)| {
            let nodes = fields.remove(&format!("p{i}"))??;
            let own = nodes.into_vec().into_iter().filter(Node::is_from_own_repo);
            let prs = own.map(|node| PullRequestRef {
                number: node.number,
                url: node.url,
                state: node.state,
                repository: Some(repo.to_string()),
            });
            Some(((*branch).to_owned(), prs.collect()))
        })
        .collect())
}

/// The query for this many branches. Their names are variables, never part of the text.
pub(super) fn query(branches: usize) -> String {
    let mut variables = "$owner:String!,$name:String!".to_owned();
    let mut fields = String::new();
    for i in 0..branches {
        // Writing to a String can't fail.
        let _ = write!(variables, ",$b{i}:String!");
        let _ = write!(
            fields,
            " p{i}:pullRequests(headRefName:$b{i},first:5,orderBy:{{field:UPDATED_AT,direction:DESC}})\
             {{nodes{{number url state isCrossRepository}}}}"
        );
    }
    format!(
        "query({variables}){{rateLimit{{remaining resetAt}} repository(owner:$owner,name:$name){{{}}}}}",
        fields.trim_start()
    )
}

#[derive(Deserialize)]
struct Data {
    #[serde(rename = "rateLimit")]
    rate_limit: Option<RateLimit>,
    repository: Option<HashMap<String, Option<Nodes<Node>>>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Node {
    number: u64,
    url: String,
    state: Option<PrState>,
    is_cross_repository: Option<bool>,
}

impl Node {
    /// `false` when GitHub doesn't say.
    fn is_from_own_repo(&self) -> bool {
        self.is_cross_repository == Some(false)
    }
}
