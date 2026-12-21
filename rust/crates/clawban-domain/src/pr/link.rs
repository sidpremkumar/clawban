//! Naming a pull request, a branch or a Linear issue by link or shorthand.

use std::fmt;

use url::Url;

use super::PullRequestRef;
use crate::card::Card;

/// The pull request a GitHub link points at.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PrLink {
    pub owner: String,
    pub repo: String,
    pub number: u64,
}

fn path_parts(url: &Url) -> Vec<&str> {
    url.path_segments()
        .into_iter()
        .flatten()
        .filter(|p| !p.is_empty())
        .collect()
}

fn ascii_number(digits: &str) -> Option<u64> {
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

impl PrLink {
    /// Reads `https://github.com/<owner>/<repo>/pull/<n>`, whatever follows the number.
    pub fn parse(url: &str) -> Option<Self> {
        let url = Url::parse(url).ok()?;
        if !matches!(url.host_str(), Some("github.com" | "www.github.com")) {
            return None;
        }
        match path_parts(&url).as_slice() {
            [owner, repo, "pull", number, ..] => Some(Self {
                owner: (*owner).to_owned(),
                repo: (*repo).to_owned(),
                number: ascii_number(number)?,
            }),
            _ => None,
        }
    }

    /// The link when `text` is nothing but an `https://github.com` pull request link, as pasted.
    pub fn pasted(text: &str) -> Option<Self> {
        let text = text.trim();
        text.to_lowercase()
            .starts_with("https://github.com/")
            .then(|| Self::parse(text))
            .flatten()
    }

    /// A card title for it: "#26918 curlimages/curl 8.24.0".
    pub fn card_title(&self, title: &str) -> String {
        format!("#{} {}/{} {title}", self.number, self.owner, self.repo)
            .trim()
            .to_owned()
    }
}

/// "owner/repo" of a pull request: what the runtime said, else from its link.
pub fn repository(pr: &PullRequestRef) -> Option<String> {
    if let Some(known) = pr.repository.as_ref().filter(|r| !r.is_empty()) {
        return Some(known.clone());
    }
    let url = Url::parse(&pr.url).ok()?;
    match path_parts(&url).as_slice() {
        [owner, repo, ..] => Some(format!("{owner}/{repo}")),
        _ => None,
    }
}

/// Something on GitHub a coordinator can name instead of a card, to find the card whose agent opened it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum GitHubRef {
    /// `https://github.com/o/r/pull/12`, `o/r#12` or `r#12`.
    PullRequest {
        /// "owner/repo", or just "repo" from the shorthand.
        repo: String,
        number: u64,
    },
    /// `https://github.com/o/r/tree/feature`.
    Branch { repo: String, name: String },
}

impl GitHubRef {
    /// Reads `raw`; `None` when it isn't one of these shapes. A bare number is too loose to count.
    pub fn parse(raw: &str) -> Option<Self> {
        let text = raw.trim();
        if let Some(short) = Self::parse_shorthand(text) {
            return Some(short);
        }
        let url = if text.contains("://") {
            Url::parse(text)
        } else {
            Url::parse(&format!("https://{text}"))
        }
        .ok()?;
        if !url.host_str()?.contains("github") {
            return None;
        }
        match path_parts(&url).as_slice() {
            [owner, repo, "pull" | "pulls", number, ..] => Some(Self::PullRequest {
                repo: format!("{owner}/{repo}"),
                number: ascii_number(number)?,
            }),
            // Branch names may contain slashes: everything after `tree/`.
            [owner, repo, "tree", name @ ..] if !name.is_empty() => Some(Self::Branch {
                repo: format!("{owner}/{repo}"),
                name: name.join("/"),
            }),
            _ => None,
        }
    }

    fn parse_shorthand(text: &str) -> Option<Self> {
        let (repo, number) = text.split_once('#')?;
        let number = ascii_number(number)?;
        let bad = repo.is_empty() || repo.contains(|c: char| c.is_whitespace() || c == ':');
        if bad || repo.matches('/').count() > 1 {
            return None;
        }
        Some(Self::PullRequest {
            repo: repo.to_owned(),
            number,
        })
    }

    /// Whether `card`'s agent opened this pull request or works on this branch.
    pub fn matches(&self, card: &Card) -> bool {
        let Some(agent) = &card.agent else {
            return false;
        };
        match self {
            Self::PullRequest { repo, number } => agent.pull_requests.iter().any(|pr| {
                let want = repo.to_lowercase();
                pr.number == *number
                    && repository(pr).is_some_and(|have| {
                        let have = have.to_lowercase();
                        have == want
                            || (!want.contains('/') && have.rsplit('/').next() == Some(&want))
                    })
            }),
            // The card keeps the branch without its repo; a name is specific enough within one board.
            Self::Branch { name, .. } => agent.branch.as_ref() == Some(name),
        }
    }
}

impl fmt::Display for GitHubRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PullRequest { repo, number } => write!(f, "PR {repo}#{number}"),
            Self::Branch { repo, name } => write!(f, "branch {name} ({repo})"),
        }
    }
}

/// An issue identifier ("ENG-123", any case) from an identifier or a Linear issue link, in capitals.
pub fn linear_identifier(input: &str) -> Option<String> {
    let raw = input.trim();
    if let Some(id) = bare_identifier(raw) {
        return Some(id);
    }
    let url = if raw.contains("://") {
        Url::parse(raw)
    } else {
        Url::parse(&format!("https://{raw}"))
    }
    .ok()?;
    let host = url.host_str()?;
    if host != "linear.app" && !host.ends_with(".linear.app") {
        return None;
    }
    let parts = path_parts(&url);
    let at = parts.iter().position(|p| *p == "issue")?;
    bare_identifier(parts.get(at + 1)?)
}

/// A team key of up to ten characters starting with a letter, a dash and a number.
fn bare_identifier(text: &str) -> Option<String> {
    let (team, number) = text.split_once('-')?;
    let team_ok = team.len() <= 10
        && team.starts_with(|c: char| c.is_ascii_alphabetic())
        && team.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
    let number_ok = !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit());
    (team_ok && number_ok).then(|| text.to_uppercase())
}
