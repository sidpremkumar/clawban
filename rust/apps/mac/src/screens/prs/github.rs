//! Reading pull requests from GitHub through `gh`: the open ones of each board's repo, and those agents opened. Only
//! reads, and never on the UI thread.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use clawban_domain::pr::PrDetails;
use clawban_domain::pr::ids::RepoId;
use clawban_domain::pr::labels::Label;
use clawban_domain::time::Timestamp;
use clawban_integrations::git::Git;
use clawban_integrations::github::pr::{BATCH_SIZE, Batch, open_prs};
use clawban_integrations::github::review::queue;
use clawban_integrations::github::{Client, GhError};
use clawban_integrations::process::ProcessRunner;

/// What a list needs read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ask {
    /// The boards' project folders. A folder's repo is where its `origin` points.
    pub folders: Vec<String>,
    /// Links of the pull requests cards have.
    pub linked: Vec<String>,
}

/// The open pull requests of one repo, newest first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RepoPulls {
    pub repo: RepoId,
    pub pulls: Vec<PrDetails>,
    /// By number. Those GitHub lists last are left out, so a pull request without any may have some.
    pub labels: HashMap<u64, Vec<Label>>,
    /// There are more than were read.
    pub is_cut: bool,
}

/// What came back.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reading {
    pub repos: Vec<RepoPulls>,
    /// Cards' pull requests that aren't among the open ones above.
    pub linked: Vec<PrDetails>,
    /// Why some of it is missing.
    pub trouble: Option<Trouble>,
}

/// Why GitHub has nothing to say.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Trouble {
    NoGh,
    SignedOut,
    RateLimited { until: Timestamp },
    Offline,
    Other(String),
}

impl From<GhError> for Trouble {
    fn from(why: GhError) -> Self {
        // `gh` says only in words that it has no connection.
        let is_offline = |said: &str| {
            let said = said.to_lowercase();
            ["error connecting to", "check your internet connection"]
                .iter()
                .any(|sign| said.contains(sign))
        };
        match why {
            GhError::NotInstalled => Self::NoGh,
            GhError::NotLoggedIn => Self::SignedOut,
            GhError::RateLimited { until } => Self::RateLimited { until },
            GhError::TimedOut => Self::Offline,
            GhError::Failed(said) if is_offline(&said) => Self::Offline,
            other => Self::Other(other.to_string()),
        }
    }
}

impl Trouble {
    /// Asking for the next thing would end the same way.
    const fn is_everywhere(&self) -> bool {
        !matches!(self, Self::Other(_))
    }
}

/// Where the list comes from. The demo and tests have their own.
pub trait Pulls: Send + Sync {
    /// Why it isn't worth asking now, unless the user wants it.
    fn paused(&self) -> Option<Trouble> {
        None
    }

    /// Blocks until all of it is read.
    fn read(&self, ask: &Ask) -> Reading;
}

pub struct FromGitHub {
    pub client: Arc<Client>,
    pub runner: Arc<dyn ProcessRunner>,
}

impl Pulls for FromGitHub {
    fn paused(&self) -> Option<Trouble> {
        self.client.paused().map(Trouble::from)
    }

    fn read(&self, ask: &Ask) -> Reading {
        let mut reading = Reading::default();
        for repo in self.repos(&ask.folders) {
            match self.open_in(repo) {
                Ok(repo) => reading.repos.push(repo),
                Err(why) => {
                    if reading.fail(why) {
                        return reading;
                    }
                }
            }
        }
        let open = reading.repos.iter().flat_map(|repo| &repo.pulls);
        let known: HashSet<&str> = open.map(|pr| pr.url.as_str()).collect();
        let asked = ask.linked.iter().map(String::as_str);
        let rest: Vec<&str> = asked.filter(|url| !known.contains(url)).collect();
        for some in rest.chunks(BATCH_SIZE) {
            match Batch::build(some.iter().copied()).fetch(&self.client) {
                Ok(fetched) => reading.linked.extend(fetched.details.into_values()),
                Err(why) => {
                    if reading.fail(why) {
                        break;
                    }
                }
            }
        }
        reading
    }
}

impl FromGitHub {
    /// The repos the folders are clones of, each once.
    fn repos(&self, folders: &[String]) -> Vec<RepoId> {
        let mut repos = Vec::new();
        for folder in folders {
            let git = Git::new(self.runner.as_ref(), folder);
            let repo = git.origin_url().ok();
            let repo = repo.and_then(|address| RepoId::from_remote(&address));
            repos.extend(repo.filter(|repo| !repos.contains(repo)));
        }
        repos
    }

    fn open_in(&self, repo: RepoId) -> Result<RepoPulls, GhError> {
        let listed = open_prs(&self.client, &repo)?;
        let mut labels = HashMap::new();
        if !listed.items.is_empty() {
            let search = format!("is:pr is:open repo:{repo}");
            // The list is worth showing without them.
            if let Ok(found) = queue::load(&self.client, &[search], &[]) {
                let with = found.prs.into_iter().filter(|pr| !pr.labels.is_empty());
                labels.extend(with.map(|pr| (pr.id.number, pr.labels)));
            }
        }
        Ok(RepoPulls {
            repo,
            pulls: listed.items,
            labels,
            is_cut: listed.is_cut,
        })
    }
}

impl Reading {
    /// Notes the first thing that went wrong. `true` when going on is no use.
    fn fail(&mut self, why: GhError) -> bool {
        let why = Trouble::from(why);
        let is_everywhere = why.is_everywhere();
        self.trouble.get_or_insert(why);
        is_everywhere
    }

    /// Puts this in the place of what was read `before`, of which it keeps what couldn't be read again.
    pub fn over(mut self, before: Option<Self>) -> Self {
        let Some(before) = before.filter(|_| self.trouble.is_some()) else {
            return self;
        };
        let is_new = |old: &RepoPulls| self.repos.iter().all(|repo| repo.repo != old.repo);
        let kept: Vec<_> = before.repos.into_iter().filter(is_new).collect();
        self.repos.extend(kept);
        let is_new = |old: &PrDetails| self.linked.iter().all(|pr| pr.url != old.url);
        let kept: Vec<_> = before.linked.into_iter().filter(is_new).collect();
        self.linked.extend(kept);
        self
    }

    /// Everything known about each pull request, by its link.
    pub fn details(&self) -> impl Iterator<Item = &PrDetails> {
        let open = self.repos.iter().flat_map(|repo| &repo.pulls);
        open.chain(&self.linked)
    }
}
