//! ⌘K: finding a card's agent by title, Linear issue, board or pull request.

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};

use super::fuzzy::Query;
use crate::card::Card;
use crate::ids::{BoardId, CardId};
use crate::pr::PullRequestRef;
use crate::pr::link::{PrLink, linear_identifier};
use crate::time::Timestamp;

/// Above every fuzzy score: the query names the card's pull request or issue.
const NAMED: i64 = 2000;

/// A query that names a pull request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PrQuery {
    /// "25296" or "#25296".
    Number(u64),
    /// A GitHub link.
    Link(PrLink),
}

fn number(digits: &str) -> Option<u64> {
    let is_number = (1..=9).contains(&digits.len()) && digits.bytes().all(|b| b.is_ascii_digit());
    is_number.then(|| digits.parse().ok()).flatten()
}

impl PrQuery {
    /// Reads "#123", "123" or a GitHub pull request link, with or without its scheme.
    pub fn parse(raw: &str) -> Option<Self> {
        let text = raw.trim();
        if let Some(n) = number(text.strip_prefix('#').unwrap_or(text)) {
            return Some(Self::Number(n));
        }
        let lower = text.to_lowercase();
        let is_bare = lower.starts_with("github.com/") || lower.starts_with("www.github.com/");
        let link = if is_bare {
            PrLink::parse(&format!("https://{text}"))
        } else {
            PrLink::parse(text)
        };
        link.map(Self::Link)
    }

    /// Whether `pr` is the one named. A link has to match the owner and repo too.
    pub fn matches(&self, pr: &PullRequestRef) -> bool {
        match self {
            Self::Number(n) => pr.number == *n,
            Self::Link(link) if pr.number != link.number => false,
            Self::Link(link) => match PrLink::parse(&pr.url) {
                Some(own) => {
                    own.owner.eq_ignore_ascii_case(&link.owner)
                        && own.repo.eq_ignore_ascii_case(&link.repo)
                }
                None => {
                    let name = format!("{}/{}", link.owner, link.repo);
                    pr.repository
                        .as_ref()
                        .is_some_and(|r| r.eq_ignore_ascii_case(&name))
                }
            },
        }
    }
}

/// What a pasted text names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PastedReference {
    PullRequest(PrLink),
    /// A Linear identifier, in capitals.
    Linear(String),
}

impl PastedReference {
    /// Only a whole, one-line paste counts, and a pull request only by its link: a bare "1745" is just a number.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        if text.is_empty() || text.chars().count() > 300 || text.contains([' ', '\n', '\r']) {
            return None;
        }
        match PrQuery::parse(text) {
            Some(PrQuery::Link(link)) if is_url(text) => Some(Self::PullRequest(link)),
            _ => linear_identifier(text).map(Self::Linear),
        }
    }

    /// Whether `card`'s agent opened the pull request, or the card is the issue's.
    pub fn matches(&self, card: &Card) -> bool {
        let Some(agent) = &card.agent else {
            return false;
        };
        match self {
            Self::PullRequest(link) => {
                let query = PrQuery::Link(link.clone());
                agent.pull_requests.iter().any(|pr| query.matches(pr))
            }
            Self::Linear(id) => is_issue(card, id),
        }
    }
}

fn is_issue(card: &Card, identifier: &str) -> bool {
    card.linear_issue()
        .is_some_and(|l| l.identifier.eq_ignore_ascii_case(identifier))
}

/// The query looks like a link, so it is not matched against titles.
pub fn is_url(raw: &str) -> bool {
    let text = raw.trim().to_lowercase();
    ["http://", "https://", "github.com/", "www.github.com/"]
        .iter()
        .any(|start| text.starts_with(start))
}

/// The number of a Linear identifier: 1745 for "PLA-1745".
pub fn linear_number(identifier: &str) -> Option<u64> {
    let (team, digits) = identifier.rsplit_once('-')?;
    number(digits).filter(|_| !team.is_empty())
}

/// Cards with an agent that match, best first. `cards` come in the order for an empty query, which breaks ties.
///
/// A card whose pull request or Linear issue the query names comes first; a bare number names either, and is still
/// looked for in titles below them.
pub fn results<'c, 'b>(
    query: &str,
    cards: impl IntoIterator<Item = &'c Card>,
    board_name: impl Fn(BoardId) -> Option<&'b str>,
) -> Vec<&'c Card> {
    let cards = cards.into_iter().filter(|c| c.agent.is_some());
    let query = query.trim();
    if query.is_empty() {
        return cards.collect();
    }
    let pr = PrQuery::parse(query);
    let issue = match PastedReference::parse(query) {
        Some(PastedReference::Linear(id)) => Some(id),
        _ => None,
    };
    let is_named = |card: &Card| {
        let prs = card.agent.iter().flat_map(|a| &a.pull_requests);
        let own_number = || {
            card.linear_issue()
                .and_then(|l| linear_number(&l.identifier))
        };
        pr.as_ref()
            .is_some_and(|q| prs.into_iter().any(|p| q.matches(p)))
            || issue.as_ref().is_some_and(|id| is_issue(card, id))
            || matches!(pr, Some(PrQuery::Number(n)) if own_number() == Some(n))
    };
    let words = if is_url(query) {
        None
    } else {
        Query::new(query.strip_prefix('#').unwrap_or(query))
    };
    let mut board_scores: HashMap<BoardId, Option<i64>> = HashMap::new();
    let mut scored: Vec<(i64, &Card)> = Vec::new();
    for card in cards {
        if is_named(card) {
            scored.push((NAMED, card));
            continue;
        }
        let Some(words) = &words else { continue };
        // Every card on a board shares its name, so that ranks below a good title.
        let board = *board_scores.entry(card.board_id).or_insert_with(|| {
            board_name(card.board_id)
                .and_then(|name| words.score(name))
                .map(|s| s * 6 / 10)
        });
        let issue = card.linear_issue().and_then(|l| words.score(&l.identifier));
        if let Some(best) = words.score(&card.title).max(issue).max(board) {
            scored.push((best, card));
        }
    }
    scored.sort_by_key(|(score, _)| Reverse(*score));
    scored.into_iter().map(|(_, card)| card).collect()
}

/// The order for an empty query: the agents in flight as the sidebar lists them, then every other card with an agent,
/// the latest change first.
pub fn default_order<'c>(
    in_flight: Vec<&'c Card>,
    all: impl IntoIterator<Item = &'c Card>,
) -> Vec<&'c Card> {
    let shown: HashSet<CardId> = in_flight.iter().map(|c| c.id).collect();
    let mut rest: Vec<_> = all
        .into_iter()
        .filter(|c| c.agent.is_some() && !shown.contains(&c.id))
        .collect();
    rest.sort_by_key(|c| Reverse(recency(c)));
    in_flight.into_iter().chain(rest).collect()
}

/// When the card's agent last changed.
pub fn recency(card: &Card) -> Timestamp {
    card.agent
        .as_ref()
        .map_or(card.updated_at, |a| a.updated_at.unwrap_or(a.started_at))
}
