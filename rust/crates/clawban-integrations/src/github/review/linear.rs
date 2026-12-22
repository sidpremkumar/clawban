//! Linear's review links name a pull request by its title only.

use url::Url;

use super::queue;
use crate::github::client::{Client, GhError};
use clawban_domain::pr::ids::PrId;

/// The title in a Linear review link (`linear.app/<workspace>/review/<title>-<12 hex digits>`), as Linear writes it
/// there: lowercase words with dashes between them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinearReview {
    slug: String,
}

impl LinearReview {
    /// `None` when it isn't a Linear review link.
    pub fn parse(link: &str) -> Option<Self> {
        let url = Url::parse(link.trim()).ok()?;
        if !matches!(url.host_str(), Some("linear.app" | "www.linear.app")) {
            return None;
        }
        let mut parts = url.path_segments()?.skip(1);
        if parts.next()? != "review" {
            return None;
        }
        let name = parts.next()?;
        let is_id = |text: &str| {
            text.len() == 12 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
        };
        let slug = match name.rsplit_once('-') {
            Some((slug, id)) if is_id(id) => slug,
            _ => name,
        };
        (!slug.is_empty()).then(|| Self {
            slug: slug.to_owned(),
        })
    }

    /// The title makes the same words, or the start of them: Linear cuts long titles.
    pub fn is_titled(&self, title: &str) -> bool {
        let title = slugify(title);
        let shorter = title.len().min(self.slug.len());
        title == self.slug
            || (shorter >= 24 && (title.starts_with(&self.slug) || self.slug.starts_with(&title)))
    }

    /// Finds the pull request by searching GitHub for the title: first among the user's own, then everywhere they can
    /// see.
    pub fn find(&self, client: &Client) -> Result<PrId, GhError> {
        let words: Vec<&str> = self.slug.split('-').take(8).collect();
        let words = words.join(" ");
        let mut refused = None;
        for scope in ["involves:@me ", ""] {
            let found = queue::search(client, &format!("is:pr {scope}{words} in:title"))?;
            if let Some(pr) = found.prs.into_iter().find(|pr| self.is_titled(&pr.title)) {
                return Ok(pr.id);
            }
            refused = refused.or(found.refused);
        }
        Err(refused.unwrap_or(GhError::NotFound))
    }
}

fn slugify(title: &str) -> String {
    title
        .to_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}
