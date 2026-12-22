//! What a message can link to: the Linear issues and pull requests of a board's cards, and those of the teams and
//! repositories the board uses.

use std::collections::{BTreeMap, BTreeSet};

use super::urls::{PullRequestUrl, linear_issue};

/// A pull request on a card.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LinkedPullRequest {
    pub number: u32,
    /// Empty when only the repository and the number are known.
    pub url: String,
    /// `owner/repo`, when the card says so itself.
    pub repository: Option<String>,
}

impl LinkedPullRequest {
    fn repository(&self) -> Option<String> {
        self.repository
            .clone()
            .filter(|name| !name.is_empty())
            .or_else(|| PullRequestUrl::parse(&self.url).map(|url| url.repository()))
    }
}

/// What the index needs of a card.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LinkedCard {
    /// The card's own link, for an issue whose address isn't Linear's.
    pub link: String,
    /// The issue's identifier and address.
    pub issue: Option<(String, String)>,
    pub pull_requests: Vec<LinkedPullRequest>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LinkIndex {
    /// The board the chat belongs to.
    pub board: Option<String>,
    /// Identifier, in capitals, to its address.
    issues: BTreeMap<String, String>,
    /// Linear team to its workspace.
    workspaces: BTreeMap<String, String>,
    /// Number to the pull requests with it.
    by_number: BTreeMap<u32, BTreeSet<String>>,
    /// `repo` and `owner/repo`, in small letters, to the repositories it could be.
    repositories: BTreeMap<String, BTreeSet<String>>,
    /// The board's repository, if it has just one.
    only_repository: Option<String>,
}

fn pull_url(repository: &str, number: u32) -> String {
    format!("https://github.com/{repository}/pull/{number}")
}

fn only(set: &BTreeSet<String>) -> Option<&String> {
    set.first().filter(|_| set.len() == 1)
}

impl LinkIndex {
    /// `workspaces` are Linear teams known from elsewhere, each with its workspace.
    pub fn new(cards: &[LinkedCard], workspaces: BTreeMap<String, String>) -> Self {
        let mut index = Self {
            workspaces,
            ..Self::default()
        };
        let mut all = BTreeSet::new();
        for card in cards {
            if let Some((id, url)) = card.issue.as_ref().filter(|(id, _)| !id.is_empty()) {
                index.add_issue(&id.to_uppercase(), url, &card.link);
            }
            for pr in &card.pull_requests {
                let repository = pr.repository();
                let url = match &repository {
                    Some(name) if pr.url.is_empty() => pull_url(name, pr.number),
                    _ => pr.url.clone(),
                };
                if !url.is_empty() {
                    index.by_number.entry(pr.number).or_default().insert(url);
                }
                if let Some(name) = repository {
                    let lower = name.to_lowercase();
                    let short = lower.rsplit('/').next().unwrap_or(&lower).to_owned();
                    for key in [short, lower] {
                        index
                            .repositories
                            .entry(key)
                            .or_default()
                            .insert(name.clone());
                    }
                    all.insert(name);
                }
            }
        }
        index.only_repository = only(&all).cloned();
        index
    }

    pub fn on_board(mut self, board: impl Into<String>) -> Self {
        self.board = Some(board.into());
        self
    }

    fn add_issue(&mut self, id: &str, url: &str, card: &str) {
        let target = match (id.split_once('-'), linear_issue(url)) {
            (Some((team, _)), Some((workspace, _))) => {
                self.workspaces.insert(team.to_owned(), workspace);
                url
            }
            _ => card,
        };
        self.issues.insert(id.to_owned(), target.to_owned());
    }

    pub fn is_empty(&self) -> bool {
        self.issues.is_empty() && self.workspaces.is_empty() && self.by_number.is_empty()
    }

    /// An issue's address. An identifier of a team nobody here uses (`UTF-8`, `GPT-5`) has none.
    pub fn issue(&self, id: &str) -> Option<String> {
        let key = id.to_uppercase();
        if let Some(known) = self.issues.get(&key) {
            return Some(known.clone());
        }
        // One no card has only counts as Linear writes it, so "page-2" stays text even with a team called PAGE.
        let (team, _) = key.split_once('-').filter(|_| key == id)?;
        let workspace = self.workspaces.get(team)?;
        Some(format!("https://linear.app/{workspace}/issue/{key}"))
    }

    /// `#n`: the one pull request on a card with that number, else that number in the board's only repository.
    pub fn pull_request(&self, number: u32) -> Option<String> {
        match self.by_number.get(&number) {
            Some(known) => only(known).cloned(),
            None => Some(pull_url(self.only_repository.as_ref()?, number)),
        }
    }

    /// `repo#n` in a repository the board uses. `owner/repo#n` says it all, so it needs no card.
    pub fn pull_request_in(&self, repository: &str, number: u32) -> Option<String> {
        match self.repositories.get(&repository.to_lowercase()) {
            Some(known) => only(known).map(|name| pull_url(name, number)),
            None => {
                (repository.contains('/') && !self.is_empty()).then(|| pull_url(repository, number))
            }
        }
    }
}
