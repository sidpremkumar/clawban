//! The web addresses chat messages name: Linear issues and GitHub pull requests.

use url::Url;

fn parse(url: &str, hosts: [&str; 2]) -> Option<(String, Vec<String>)> {
    let url = Url::parse(url).ok()?;
    let host = url.host_str().filter(|host| hosts.contains(host))?;
    let path = url.path_segments()?;
    let path = path.filter(|part| !part.is_empty()).map(str::to_owned);
    Some((host.to_owned(), path.collect()))
}

/// `(workspace, KEY-123)` of a Linear issue's address.
pub fn linear_issue(url: &str) -> Option<(String, String)> {
    let (_, path) = parse(url, ["linear.app", "www.linear.app"])?;
    let [workspace, kind, id, ..] = path.as_slice() else {
        return None;
    };
    let (team, number) = id.split_once('-')?;
    let is_issue = kind == "issue"
        && team.starts_with(|c: char| c.is_ascii_alphabetic())
        && team.bytes().all(|b| b.is_ascii_alphanumeric())
        && !number.is_empty()
        && number.bytes().all(|b| b.is_ascii_digit());
    is_issue.then(|| (workspace.clone(), id.clone()))
}

/// A pull request's address, taken apart.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PullRequestUrl {
    pub owner: String,
    pub repo: String,
    pub number: String,
}

impl PullRequestUrl {
    /// Reads `https://github.com/<owner>/<repo>/pull/<n>`, whatever comes after it.
    pub fn parse(url: &str) -> Option<Self> {
        let (_, path) = parse(url, ["github.com", "www.github.com"])?;
        let [owner, repo, kind, number, ..] = path.as_slice() else {
            return None;
        };
        let is_pull = kind == "pull" && number.bytes().all(|b| b.is_ascii_digit());
        is_pull.then(|| Self {
            owner: owner.clone(),
            repo: repo.clone(),
            number: number.clone(),
        })
    }

    /// `owner/repo`.
    pub fn repository(&self) -> String {
        format!("{}/{}", self.owner, self.repo)
    }
}

/// `KEY-123` for a Linear issue's address and `repo#123` for a pull request's.
pub fn short_label(url: &str) -> Option<String> {
    match linear_issue(url) {
        Some((_, id)) => Some(id.to_uppercase()),
        None => PullRequestUrl::parse(url).map(|pr| format!("{}#{}", pr.repo, pr.number)),
    }
}

/// `text` with its `%20`s read. Text that would not be readable afterwards is left as it was.
pub(super) fn percent_decoded(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while let Some(&byte) = bytes.get(i) {
        let hex = |at: usize| bytes.get(at).and_then(|b| char::from(*b).to_digit(16));
        let code = match (byte, hex(i + 1), hex(i + 2)) {
            (b'%', Some(high), Some(low)) => u8::try_from(high * 16 + low).ok(),
            _ => None,
        };
        out.push(code.unwrap_or(byte));
        i += if code.is_some() { 3 } else { 1 };
    }
    String::from_utf8(out).unwrap_or_else(|_| text.to_owned())
}
