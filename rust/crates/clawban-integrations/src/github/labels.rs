//! GitHub labels: the ones a repo has, and the ones a pull request has.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

use clawban_domain::color::HexColor;
use clawban_domain::pr::labels::{Label, normalize, quoted};
use serde::Deserialize;

use super::client::{Client, GhError, exit_message, gh, gh_in, says_rate_limited};
use super::wire::Lenient;
use crate::process::{Invocation, Output};
use clawban_domain::pr::ids::{PrId, RepoId};

const READ_TIMEOUT: Duration = Duration::from_secs(20);
const EDIT_TIMEOUT: Duration = Duration::from_secs(30);

/// Why labels couldn't be read or changed.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum LabelError {
    #[error("The project folder {} doesn't exist.", .0.display())]
    NoFolder(PathBuf),
    /// The repo has no labels with these names. Trying again won't help.
    #[error("GitHub has no label {}.", quoted(.0))]
    Missing(Vec<String>),
    #[error(transparent)]
    Gh(#[from] GhError),
}

/// Whose labels to list.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum LabelSource {
    /// A project's folder; `gh` finds the repo from its git remotes.
    Folder(PathBuf),
    Repo(RepoId),
}

/// Every label a repo has, by name.
pub fn list(client: &Client, source: &LabelSource) -> Result<Vec<Label>, LabelError> {
    const FIELDS: [&str; 4] = ["--json", "name,color,description", "--limit", "500"];
    let invocation = match source {
        LabelSource::Folder(folder) => {
            if !folder.is_dir() {
                return Err(LabelError::NoFolder(folder.clone()));
            }
            gh_in(folder, ["label", "list"].into_iter().chain(FIELDS))
        }
        LabelSource::Repo(repo) => {
            let repo = repo.to_string();
            gh(["label", "list", "-R", &repo].into_iter().chain(FIELDS))
        }
    };
    let found: Vec<Lenient<LabelNode>> = client.json(invocation.timeout(READ_TIMEOUT))?;
    let mut labels: Vec<Label> = found
        .into_iter()
        .filter_map(Lenient::read)
        .filter(|node| !node.name.is_empty())
        .map(LabelNode::label)
        .collect();
    labels.sort_by_key(|label| label.name.to_lowercase());
    Ok(labels)
}

#[derive(Deserialize)]
pub(super) struct LabelNode {
    name: String,
    color: Option<String>,
    description: Option<String>,
}

impl LabelNode {
    pub fn label(self) -> Label {
        Label {
            name: self.name,
            color: self.color.as_deref().and_then(HexColor::parse),
            description: self.description.unwrap_or_default(),
        }
    }
}

/// Lists each repo's labels once, for as long as it is kept.
#[derive(Default)]
pub struct LabelLists {
    lists: HashMap<LabelSource, Vec<Label>>,
}

impl LabelLists {
    /// The labels, read unless they already were. `force` reads them again. A failure isn't kept.
    pub fn get(
        &mut self,
        client: &Client,
        source: &LabelSource,
        force: bool,
    ) -> Result<&[Label], LabelError> {
        if force || !self.lists.contains_key(source) {
            let labels = list(client, source)?;
            self.lists.insert(source.clone(), labels);
        }
        Ok(self.lists.get(source).map_or(&[], Vec::as_slice))
    }
}

/// The names of the labels on a pull request.
pub fn on_pr(client: &Client, pr: &PrId) -> Result<Vec<String>, LabelError> {
    #[derive(Deserialize)]
    struct Pr {
        labels: Vec<LabelNode>,
    }
    let args = ["pr", "view", &pr.url(), "--json", "labels"];
    let pr: Pr = client.json(gh(args).timeout(READ_TIMEOUT))?;
    Ok(pr.labels.into_iter().map(|label| label.name).collect())
}

/// Puts labels on a pull request. One that has them already keeps them.
pub fn add(client: &Client, pr: &PrId, names: &[String]) -> Result<(), LabelError> {
    edit(client, pr, "--add-label", names)
}

/// Takes labels off a pull request.
pub fn remove(client: &Client, pr: &PrId, names: &[String]) -> Result<(), LabelError> {
    edit(client, pr, "--remove-label", names)
}

fn edit(client: &Client, pr: &PrId, change: &str, names: &[String]) -> Result<(), LabelError> {
    let invocation: Invocation = gh(["pr", "edit", &pr.url(), change, &names.join(",")]);
    let output = client.output(invocation.timeout(EDIT_TIMEOUT))?;
    if output.is_success() {
        return Ok(());
    }
    Err(refusal(client, &output))
}

fn refusal(client: &Client, output: &Output) -> LabelError {
    let said = output.stderr_text();
    let missing = missing_in(&said);
    if !missing.is_empty() && !says_rate_limited(&without_quotes(&said)) {
        return LabelError::Missing(missing);
    }
    LabelError::Gh(match client.refusal(output) {
        // The rest of what gh prints is advice.
        GhError::Failed(said) => GhError::Failed(match said.lines().next() {
            Some(line) => line.trim().chars().take(200).collect(),
            None => exit_message(output),
        }),
        other => other,
    })
}

/// Label names may hold any words, "rate limit" too.
fn without_quotes(text: &str) -> String {
    text.split('\'').step_by(2).collect()
}

/// The labels `gh` couldn't find. `gh pr edit` stops at the first (`could not add label: 'foo' not found`); other
/// commands name them all (`labels not found: foo, bar`).
pub(super) fn missing_in(error: &str) -> Vec<String> {
    let mut names = Vec::new();
    for line in error
        .lines()
        .filter(|l| l.to_ascii_lowercase().contains("label"))
    {
        for (at, _) in line.match_indices("' not found") {
            names.extend(line[..at].rsplit_once('\'').map(|(_, name)| name));
        }
        let lower = line.to_ascii_lowercase();
        for start in ["label not found: ", "labels not found: "] {
            if let Some(at) = lower.find(start) {
                let listed = line[at + start.len()..].split(',');
                names.extend(listed.map(|name| name.trim().trim_matches(['\'', '"'])));
            }
        }
    }
    normalize(names)
}
