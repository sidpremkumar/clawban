//! Naming a repository or a pull request.

use std::fmt;

use clawban_domain::pr::link::PrLink;
use url::Url;

/// A repository on GitHub. Its names are safe to put in a query or an API path.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RepoId {
    owner: String,
    name: String,
}

impl RepoId {
    /// `None` when either name has a character GitHub doesn't allow.
    pub fn new(owner: &str, name: &str) -> Option<Self> {
        let is_safe = |s: &str| {
            !matches!(s, "" | "." | "..")
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
        };
        (is_safe(owner) && is_safe(name)).then(|| Self {
            owner: owner.to_owned(),
            name: name.to_owned(),
        })
    }

    /// Reads `owner/repo`.
    pub fn parse(text: &str) -> Option<Self> {
        let (owner, name) = text.trim().split_once('/')?;
        Self::new(owner, name)
    }

    /// Reads a git remote's address: `https://github.com/o/r.git`, `git@github.com:o/r.git` or
    /// `ssh://git@github.com/o/r.git`. `None` for any other host.
    pub fn from_remote(address: &str) -> Option<Self> {
        let address = address.trim();
        let path = match address.strip_prefix("git@github.com:") {
            Some(path) => path.to_owned(),
            None => {
                let url = Url::parse(address).ok()?;
                if !url.host_str()?.eq_ignore_ascii_case("github.com") {
                    return None;
                }
                url.path().trim_matches('/').to_owned()
            }
        };
        Self::parse(path.strip_suffix(".git").unwrap_or(&path))
    }

    pub fn owner(&self) -> &str {
        &self.owner
    }

    pub fn name(&self) -> &str {
        &self.name
    }
}

impl fmt::Display for RepoId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}", self.owner, self.name)
    }
}

/// A pull request on GitHub. Prints as `owner/repo#12`.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PrId {
    pub repo: RepoId,
    pub number: u64,
}

impl PrId {
    /// Reads a pull request's link or `owner/repo#12`. A bare number or repo name doesn't say which one.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        if let Some(link) = PrLink::parse(text) {
            return Some(Self {
                repo: RepoId::new(&link.owner, &link.repo)?,
                number: link.number,
            });
        }
        let (repo, number) = text.split_once('#')?;
        Some(Self {
            repo: RepoId::parse(repo)?,
            number: number.parse().ok()?,
        })
    }

    /// Its page: `https://github.com/owner/repo/pull/12`.
    pub fn url(&self) -> String {
        format!("https://github.com/{}/pull/{}", self.repo, self.number)
    }
}

impl fmt::Display for PrId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}#{}", self.repo, self.number)
    }
}
