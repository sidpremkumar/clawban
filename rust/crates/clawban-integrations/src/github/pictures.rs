//! Puts a picture on a pull request, in a comment or in the description.
//!
//! GitHub has no API for the image upload of its web editor. So the picture is committed to [`ASSETS_BRANCH`], which
//! shares no history with the code and holds nothing but pictures, and the pull request links to it with `?raw=true`.
//! That shows for anyone who can see the repo, private ones included.

use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use clawban_domain::pr::ids::{PrId, RepoId};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::client::{Client, GhError, gh};
use super::review;

pub const ASSETS_BRANCH: &str = "clawban-assets";
/// Most bytes in a picture.
pub const SIZE_LIMIT: usize = 8_000_000;
/// Starts the pictures in a description, so that a later one goes under the same heading.
pub const DESCRIPTION_MARKER: &str = "<!-- clawban-images -->";

const README: &str = "Pictures Clawban attached to pull requests. Nothing here is source code.";
const TIMEOUT: Duration = Duration::from_secs(90);
/// Most characters of a picture's name in its path.
const NAME_LIMIT: usize = 40;
/// Most characters of a refusal to keep.
const REFUSAL_LIMIT: usize = 240;

/// A PNG and the words that go with it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    pub png: Arc<[u8]>,
    /// Names its file.
    pub name: String,
    /// Stands in for it where it can't be seen.
    pub alt: String,
    /// A line above it.
    pub caption: Option<String>,
}

/// Where on the pull request a picture goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placement {
    /// A new comment.
    Comment,
    /// The end of the description.
    Description,
}

impl Placement {
    /// Reads `comment` or `description`.
    pub fn parse(text: &str) -> Option<Self> {
        [Self::Comment, Self::Description]
            .into_iter()
            .find(|placement| placement.as_str() == text)
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Comment => "comment",
            Self::Description => "description",
        }
    }
}

impl fmt::Display for Placement {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A picture that is on a pull request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Posted {
    pub url: String,
    /// Shows it, with its caption, anywhere on the same pull request.
    pub markdown: String,
}

/// Where a picture is on the assets branch: a folder per pull request, and a name with a hash of the picture. So the same
/// picture is stored once, and a new version never overwrites the old one.
pub fn asset_path(pr: u64, name: &str, png: &[u8]) -> String {
    let dashed: String = name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '-' })
        .take(NAME_LIMIT)
        .collect();
    let words: Vec<&str> = dashed.split('-').filter(|word| !word.is_empty()).collect();
    let slug = if words.is_empty() {
        "image".to_owned()
    } else {
        words.join("-")
    };
    let hash: String = Sha256::digest(png)
        .iter()
        .take(4)
        .map(|byte| format!("{byte:02x}"))
        .collect();
    format!("pr-{pr}/{slug}-{hash}.png")
}

/// The address that shows what is at `path` on the assets branch.
pub fn image_url(repo: &RepoId, path: &str) -> String {
    format!("https://github.com/{repo}/blob/{ASSETS_BRANCH}/{path}?raw=true")
}

/// `![alt](url)`, with the caption as a line above it.
pub fn markdown(url: &str, alt: &str, caption: Option<&str>) -> String {
    let alt = alt.replace('[', "(").replace(']', ")").replace('\n', " ");
    let image = format!("![{alt}]({url})");
    match caption.map(str::trim) {
        None | Some("") => image,
        Some(caption) => format!("{caption}\n\n{image}"),
    }
}

/// A description with `block` at its end: under the heading an earlier picture made, or under a new one.
pub fn appending(block: &str, body: &str) -> String {
    let body = body.trim();
    if body.contains(DESCRIPTION_MARKER) {
        return format!("{body}\n\n{block}\n");
    }
    let gap = if body.is_empty() { "" } else { "\n\n" };
    format!("{body}{gap}{DESCRIPTION_MARKER}\n## Images\n\n{block}\n")
}

/// Stores the picture, then puts it on the pull request. Nothing is sent when it is too large, and nothing links to a
/// picture that couldn't be stored.
pub fn post(
    client: &Client,
    pr: &PrId,
    picture: &Picture,
    placement: Placement,
) -> Result<Posted, GhError> {
    let size = picture.png.len();
    if size > SIZE_LIMIT {
        return Err(GhError::Failed(format!(
            "The picture is {} MB; GitHub's limit for this is {} MB. Use a smaller `scale`, `width` or `selector`.",
            size / 1_000_000,
            SIZE_LIMIT / 1_000_000,
        )));
    }
    ensure_branch(client, &pr.repo)?;
    let path = asset_path(pr.number, &picture.name, &picture.png);
    store(client, pr, &path, &picture.png).map_err(during("storing the picture"))?;
    let url = image_url(&pr.repo, &path);
    let markdown = markdown(&url, &picture.alt, picture.caption.as_deref());
    match placement {
        Placement::Comment => {
            review::comment(client, pr, &markdown).map_err(during("adding the comment"))?;
        }
        Placement::Description => {
            let body = description(client, pr).map_err(during("reading the description"))?;
            describe(client, pr, &appending(&markdown, &body))
                .map_err(during("updating the description"))?;
        }
    }
    Ok(Posted { url, markdown })
}

/// Makes the assets branch, with one commit that holds a README, in a repo that has none.
fn ensure_branch(client: &Client, repo: &RepoId) -> Result<(), GhError> {
    let path = format!("repos/{repo}/git/ref/heads/{ASSETS_BRANCH}");
    match client.success(gh(["api", &path, "--silent"]).timeout(TIMEOUT)) {
        Ok(_) => Ok(()),
        Err(GhError::NotFound) => {
            create_branch(client, repo).map_err(during("creating the clawban-assets branch"))
        }
        // Anything else would fail the same way a moment later.
        Err(why) => Err(during("checking the clawban-assets branch")(why)),
    }
}

fn create_branch(client: &Client, repo: &RepoId) -> Result<(), GhError> {
    #[derive(Serialize)]
    struct File {
        path: &'static str,
        mode: &'static str,
        #[serde(rename = "type")]
        kind: &'static str,
        content: &'static str,
    }
    #[derive(Serialize)]
    struct Tree {
        tree: [File; 1],
    }
    #[derive(Serialize)]
    struct Commit<'a> {
        message: &'static str,
        tree: &'a str,
        /// None, so the branch has no code and no workflow runs on it.
        parents: [&'static str; 0],
    }
    #[derive(Serialize)]
    struct Ref<'a> {
        #[serde(rename = "ref")]
        name: String,
        sha: &'a str,
    }
    let tree = Tree {
        tree: [File {
            path: "README.md",
            mode: "100644",
            kind: "blob",
            content: README,
        }],
    };
    let tree = created(client, &format!("repos/{repo}/git/trees"), &tree)?;
    let commit = Commit {
        message: "Start the Clawban image branch",
        tree: &tree,
        parents: [],
    };
    let commit = created(client, &format!("repos/{repo}/git/commits"), &commit)?;
    let branch = Ref {
        name: format!("refs/heads/{ASSETS_BRANCH}"),
        sha: &commit,
    };
    let path = format!("repos/{repo}/git/refs");
    match client.write("POST", &path, &branch, TIMEOUT) {
        // Somebody else made it since the check.
        Err(GhError::Failed(said)) if said.contains("already exists") => Ok(()),
        made => made.map(drop),
    }
}

/// Makes a git object and returns its SHA.
fn created(client: &Client, path: &str, object: &impl Serialize) -> Result<String, GhError> {
    #[derive(Deserialize)]
    struct Created {
        sha: String,
    }
    let answer = client.write("POST", path, object, TIMEOUT)?;
    let created: Created = serde_json::from_slice(&answer).map_err(|_| GhError::Unreadable)?;
    Ok(created.sha)
}

fn store(client: &Client, pr: &PrId, path: &str, png: &[u8]) -> Result<(), GhError> {
    #[derive(Serialize)]
    struct Body {
        message: String,
        content: String,
        branch: &'static str,
    }
    let body = Body {
        message: format!("Image for #{}", pr.number),
        content: STANDARD.encode(png),
        branch: ASSETS_BRANCH,
    };
    let path = format!("repos/{}/contents/{path}", pr.repo);
    match client.write("PUT", &path, &body, TIMEOUT) {
        // The path has the picture's hash, so what is there already is the same picture.
        Err(GhError::Failed(said))
            if said.contains("\"sha\" wasn't supplied") || said.contains("already exists") =>
        {
            Ok(())
        }
        stored => stored.map(drop),
    }
}

fn description(client: &Client, pr: &PrId) -> Result<String, GhError> {
    #[derive(Deserialize)]
    struct Pr {
        body: String,
    }
    let args = ["pr", "view", &pr.url(), "--json", "body"];
    let pr: Pr = client.json(gh(args).timeout(TIMEOUT))?;
    Ok(pr.body)
}

fn describe(client: &Client, pr: &PrId, body: &str) -> Result<(), GhError> {
    // The text goes through stdin, so it isn't in the process list.
    let edit = gh(["pr", "edit", &pr.url(), "--body-file", "-"]).stdin(body);
    client.success(edit.timeout(TIMEOUT)).map(drop)
}

/// Adds which step failed, unless the error is about `gh` as a whole.
fn during(doing: &'static str) -> impl Fn(GhError) -> GhError {
    move |why| match why {
        GhError::NotInstalled | GhError::NotLoggedIn | GhError::RateLimited { .. } => why,
        GhError::NotFound | GhError::TimedOut | GhError::Unreadable | GhError::Failed(_) => {
            let said = why.to_string();
            let line = said.lines().next().unwrap_or_default();
            let line: String = line.chars().take(REFUSAL_LIMIT).collect();
            GhError::Failed(format!("GitHub refused while {doing}: {line}"))
        }
    }
}
