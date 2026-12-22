//! Reading one pull request for review.

use serde::Deserialize;

use super::nodes::{PrNode, Viewer};
use super::{ChangedFile, Person, PrDetail, TIMEOUT};
use crate::github::client::{Client, GhError, Var, gh, repo_vars};
use crate::github::pr::Listed;
use crate::github::wire::{Nodes, RateLimit};
use clawban_domain::pr::ids::{PrId, RepoId};

const DETAIL: &str = include_str!("../queries/review_detail.graphql");
const ASSIGNABLE_USERS: &str = include_str!("../queries/assignable_users.graphql");
const FILES_PER_PAGE: usize = 100;
const MAX_FILE_PAGES: usize = 5;

/// A pull request with its conversation, threads and checks.
pub fn detail(client: &Client, pr: &PrId) -> Result<PrDetail, GhError> {
    #[derive(Deserialize)]
    struct Data {
        #[serde(rename = "rateLimit")]
        rate_limit: Option<RateLimit>,
        viewer: Option<Viewer>,
        repository: Option<Repo>,
    }
    #[derive(Deserialize)]
    struct Repo {
        #[serde(rename = "pullRequest")]
        pull_request: Option<PrNode>,
    }
    let [owner, name] = repo_vars(&pr.repo);
    let vars = [owner, name, Var::Number("number", pr.number)];
    let answer = client.graphql::<Data>(DETAIL, &vars, TIMEOUT)?;
    client.note_budget(answer.data.rate_limit);
    let missing = answer.missing();
    let viewer = answer.data.viewer.map(|v| v.login).unwrap_or_default();
    let node = answer.data.repository.and_then(|repo| repo.pull_request);
    Ok(node.ok_or(missing)?.detail(pr.clone(), viewer))
}

/// The files it changes, with their patches: 500 at most. GraphQL doesn't have the patches, so this is REST.
pub fn files(client: &Client, pr: &PrId) -> Result<Listed<ChangedFile>, GhError> {
    let mut items = Vec::new();
    for page in 1..=MAX_FILE_PAGES {
        let path = format!(
            "repos/{}/pulls/{}/files?per_page={FILES_PER_PAGE}&page={page}",
            pr.repo, pr.number
        );
        let batch: Vec<ChangedFile> = client.json(gh(["api", &path]).timeout(TIMEOUT))?;
        let is_last = batch.len() < FILES_PER_PAGE;
        items.extend(batch);
        if is_last {
            return Ok(Listed {
                items,
                is_cut: false,
            });
        }
    }
    Ok(Listed {
        items,
        is_cut: true,
    })
}

/// Who can be asked to review in this repo, 100 at most.
pub fn assignable_users(client: &Client, repo: &RepoId) -> Result<Vec<Person>, GhError> {
    #[derive(Deserialize)]
    struct Data {
        #[serde(rename = "rateLimit")]
        rate_limit: Option<RateLimit>,
        repository: Option<Repo>,
    }
    #[derive(Deserialize)]
    struct Repo {
        #[serde(rename = "assignableUsers")]
        users: Nodes<Person>,
    }
    let answer = client.graphql::<Data>(ASSIGNABLE_USERS, &repo_vars(repo), TIMEOUT)?;
    client.note_budget(answer.data.rate_limit);
    let missing = answer.missing();
    Ok(answer.data.repository.ok_or(missing)?.users.into_vec())
}
