//! GitHub labels: the ones a repo has, the ones a pull request has, and which agent pull requests get a board's.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use clawban_domain::agent_runtime::RuntimeKind;
use clawban_domain::board::Board;
use clawban_domain::card::Card;
use clawban_domain::color::HexColor;
use clawban_domain::pr::labels::normalize;
use clawban_domain::pr::status::{ShownState, WithDetails, shown_state};
use clawban_domain::pr::{PrDetails, PullRequestRef};
use serde::Deserialize;

use super::client::{Client, GhError, exit_message, gh, gh_in, says_rate_limited};
use super::ids::{PrId, RepoId};
use super::wire::Lenient;
use crate::process::{Invocation, Output};

const READ_TIMEOUT: Duration = Duration::from_secs(20);
const EDIT_TIMEOUT: Duration = Duration::from_secs(30);

/// A label a repo has.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Label {
    pub name: String,
    /// `None` when GitHub gave none that can be read.
    pub color: Option<HexColor>,
    pub description: String,
}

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

fn quoted(names: &[String]) -> String {
    let names: Vec<_> = names.iter().map(|name| format!("\"{name}\"")).collect();
    names.join(", ")
}

/// What the board says about labels a repo doesn't have. `from_card` are those only the card asks for.
pub fn missing_message(names: &[String], url: &str, from_card: &[String]) -> String {
    let repo = PrId::parse(url).map(|pr| format!(" in {}", pr.repo));
    let mut out = format!(
        "GitHub has no label {}{}. Create it on GitHub (Clawban doesn't create labels), then use Label existing PRs.",
        quoted(names),
        repo.unwrap_or_default()
    );
    if !from_card.is_empty() {
        let names = quoted(from_card);
        out += &format!(" {names} comes from a card's own PR labels, not the board's.");
    }
    out
}

// Picking labels. GitHub ignores the case of a name, so these do too.

fn is_same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

/// The labels with `query` in their name or description; all of them for an empty one.
pub fn search<'a>(labels: &'a [Label], query: &str) -> Vec<&'a Label> {
    let query = query.trim().to_lowercase();
    let has = |text: &str| text.to_lowercase().contains(&query);
    labels
        .iter()
        .filter(|l| has(&l.name) || has(&l.description))
        .collect()
}

/// The picked names the repo has no label for.
pub fn unknown<'a>(picked: &'a [String], labels: &[Label]) -> Vec<&'a str> {
    picked
        .iter()
        .filter(|name| !labels.iter().any(|l| is_same(&l.name, name)))
        .map(String::as_str)
        .collect()
}

pub fn is_picked(name: &str, picked: &[String]) -> bool {
    picked.iter().any(|p| is_same(p, name))
}

/// `names` with `name` at the end when `on`, else without it.
pub fn with(names: &[String], name: &str, on: bool) -> Vec<String> {
    let rest = names.iter().filter(|n| !is_same(n, name)).cloned();
    rest.chain(on.then(|| name.to_owned())).collect()
}

/// `picked` after a click on `name`.
pub fn toggled(picked: &[String], name: &str) -> Vec<String> {
    with(picked, name, !is_picked(name, picked))
}

/// Text on this colour reads better in black than in white.
pub fn takes_dark_text(color: HexColor) -> bool {
    let [r, g, b] = color.rgb.map(f64::from);
    (0.299 * r + 0.587 * g + 0.114 * b) / 255.0 > 0.6
}

// Agents' pull requests.

/// Whether Board Settings offers labels for agents' pull requests: agents can open them for this board, or it has
/// labels already, which someone may want to change.
pub fn shows_settings(has_agent_workspace: bool, labels: &[String], cards: &[Card]) -> bool {
    has_agent_workspace
        || !labels.is_empty()
        || cards
            .iter()
            .any(|c| c.agent.is_some() || c.t3.is_some() || c.rex.is_some())
}

/// Open or a draft. One whose state nobody knows isn't touched.
pub fn is_labelable(pr: WithDetails<'_>) -> bool {
    matches!(shown_state(pr), ShownState::Open | ShownState::Draft)
}

/// The card's pull requests to label now: open, and not labelled before, so a label the user took off stays off. None
/// when neither the card nor its board asks for labels. `among` narrows them to these links.
pub fn prs_to_label<'a>(
    card: &'a Card,
    board: &Board,
    among: Option<&HashSet<String>>,
    details: impl Fn(&str) -> Option<PrDetails>,
) -> Vec<&'a PullRequestRef> {
    if card.agent_pr_labels(board).is_empty() {
        return Vec::new();
    }
    let prs = card.agent.iter().flat_map(|agent| &agent.pull_requests);
    prs.filter(|pr| among.is_none_or(|urls| urls.contains(&pr.url)))
        .filter(|pr| !card.labelled_prs.contains(&pr.url))
        .filter(|pr| is_labelable((pr, details(&pr.url).as_ref())))
        .collect()
}

// Which repos a board's cards use.

/// A project folder labels can be listed from.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ProjectRepo {
    pub folder: PathBuf,
    pub title: String,
    /// T3's project, or the folder for Rex.
    pub project_id: String,
}

/// The projects a board's cards use, one for each folder: the board's last one first, when a card still uses it, then
/// the most recently used.
pub fn card_repos(cards: &[Card], last_project: Option<&str>) -> Vec<ProjectRepo> {
    let mut used: Vec<_> = cards
        .iter()
        .filter_map(|card| {
            let used_at = card
                .agent
                .as_ref()
                .map_or(card.created_at, |a| a.started_at);
            Some((project(card)?, used_at))
        })
        .collect();
    used.sort_by_key(|(repo, used_at)| {
        (
            Some(repo.project_id.as_str()) != last_project,
            std::cmp::Reverse(*used_at),
        )
    });
    let mut seen = HashSet::new();
    used.into_iter()
        .map(|(repo, _)| repo)
        .filter(|repo| seen.insert(repo.folder.clone()))
        .collect()
}

fn project(card: &Card) -> Option<ProjectRepo> {
    let t3 = card.t3.as_ref().map(|t3| ProjectRepo {
        folder: plain(&t3.workspace_root),
        title: t3.project_title.clone(),
        project_id: t3.project_id.to_string(),
    });
    let rex = card.rex.as_ref().map(|rex| ProjectRepo {
        folder: plain(&rex.repo_path),
        title: rex.repo_title.clone(),
        project_id: rex.repo_path.clone(),
    });
    if card.effective_runtime() == Some(RuntimeKind::Rex) {
        rex.or(t3)
    } else {
        t3.or(rex)
    }
}

/// The cards' folders that aren't the board's: a label has to exist in each of their repos.
pub fn other_folders<'a>(
    board: Option<&str>,
    cards: impl IntoIterator<Item = &'a str>,
) -> Vec<PathBuf> {
    let mut seen: HashSet<PathBuf> = board.map(plain).into_iter().collect();
    cards
        .into_iter()
        .map(plain)
        .filter(|folder| seen.insert(folder.clone()))
        .collect()
}

/// The path without a slash at its end or `.` parts, so one folder is spelled one way.
fn plain(path: &str) -> PathBuf {
    Path::new(path).components().collect()
}
