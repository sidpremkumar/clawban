//! Starting a session: the sessions already under way that the prompt seems to be about, so the user can go to one
//! instead of starting a duplicate.

use std::cmp::Reverse;
use std::collections::HashSet;

use super::agents::PastedReference;
use super::fuzzy::{Query, STRONG};
use crate::card::Card;
use crate::card::agent::AgentStatus;
use crate::ids::CardId;
use crate::pr::link::linear_identifier;

/// At most this many sessions with a similar title.
pub const MAX_SIMILAR: usize = 3;
/// Titles are compared once the prompt has this many words.
pub const SIMILAR_MIN_WORDS: usize = 3;

/// Why a session is suggested.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SuggestionKind {
    /// The prompt names the card's Linear issue.
    Ticket,
    /// The card's title is close to the prompt.
    Similar,
    /// The prompt is a link to a pull request the card's agent opened.
    PullRequest,
}

/// A session to go to instead.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Suggestion {
    pub card_id: CardId,
    pub kind: SuggestionKind,
}

/// The Linear identifiers a text names, in capitals, each once, in order: bare ids anywhere in it and issue links.
pub fn linear_references(text: &str) -> Vec<String> {
    let bare = text
        .match_indices('-')
        .filter_map(|(dash, _)| bare_reference(text, dash));
    let mut found: Vec<(usize, String)> = bare.collect();
    // Links also allow team keys that are too loose to pick out of a sentence.
    let is_edge = |c: char| c.is_whitespace() || "<>()[]\"'".contains(c);
    let mut start = 0;
    for token in text.split_inclusive(is_edge) {
        let link = token.trim_end_matches(is_edge);
        if link.to_lowercase().contains("linear.app/") {
            found.extend(linear_identifier(link).map(|id| (start, id)));
        }
        start += token.len();
    }
    found.sort_by_key(|(at, _)| *at);
    let mut seen = HashSet::new();
    found
        .into_iter()
        .map(|(_, id)| id)
        .filter(|id| seen.insert(id.clone()))
        .collect()
}

/// "PLA-12" around the dash at `dash`: two to ten letters, one to nine digits, and nothing else touching them.
fn bare_reference(text: &str, dash: usize) -> Option<(usize, String)> {
    let (before, after) = (&text[..dash], &text[dash + 1..]);
    let team_start = before
        .trim_end_matches(|c: char| c.is_ascii_alphabetic())
        .len();
    let digits = after.len() - after.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let is_apart = !before[..team_start].ends_with(|c: char| c.is_ascii_digit())
        && !after[digits..].starts_with(|c: char| c.is_ascii_alphabetic());
    let fits = (2..=10).contains(&(dash - team_start)) && (1..=9).contains(&digits);
    (is_apart && fits).then(|| (team_start, text[team_start..=dash + digits].to_uppercase()))
}

/// The first Linear identifier the prompt names that no card has yet, to offer linking the new card to it.
pub fn unattached_linear_reference<'c>(
    prompt: &str,
    cards: impl IntoIterator<Item = &'c Card>,
) -> Option<String> {
    let named = linear_references(prompt);
    if named.is_empty() {
        return None;
    }
    let links = cards
        .into_iter()
        .flat_map(|c| [&c.linear, &c.imported_from])
        .flatten();
    let taken: HashSet<String> = links.map(|l| l.identifier.to_uppercase()).collect();
    named.into_iter().find(|id| !taken.contains(id))
}

/// Still under way: the card has an agent that isn't settled or missing, and isn't being deleted.
pub fn is_in_progress(card: &Card) -> bool {
    let live = card
        .agent
        .as_ref()
        .is_some_and(|a| !a.settled && a.status != AgentStatus::Missing);
    live && !card.pending_archive
}

/// How closely a prompt and a title match, when they do: the prompt is in the title, or a title long enough to mean
/// something is in the prompt.
fn similarity(prompt: &Query, title: &str) -> Option<i64> {
    let is_strong = |score: &i64| *score >= STRONG;
    let forward = prompt.score(title).filter(is_strong);
    let title = Query::new(title).filter(|t| t.word_count() >= SIMILAR_MIN_WORDS);
    let reverse = title
        .and_then(|t| t.score(prompt.as_str()))
        .filter(is_strong);
    forward.max(reverse)
}

/// The sessions the prompt seems to be about: those of the Linear issues it names, in its order, then up to
/// [`MAX_SIMILAR`] with a close title, best first. `cards` come in the search's default order, which breaks ties.
pub fn suggestions(prompt: &str, cards: &[&Card]) -> Vec<Suggestion> {
    let suggest = |kind| {
        move |card: &Card| Suggestion {
            card_id: card.id,
            kind,
        }
    };
    // A pasted link names the session that opened it, finished or not.
    if let Some(pasted @ PastedReference::PullRequest(_)) = PastedReference::parse(prompt) {
        let open = cards
            .iter()
            .filter(|c| !c.pending_archive && pasted.matches(c));
        return open
            .map(|c| suggest(SuggestionKind::PullRequest)(c))
            .collect();
    }
    let live = || cards.iter().filter(|c| is_in_progress(c));
    let mut out: Vec<Suggestion> = Vec::new();
    for id in linear_references(prompt) {
        let same = live().filter(|c| {
            c.linear_issue()
                .is_some_and(|l| l.identifier.to_uppercase() == id)
        });
        out.extend(same.map(|c| suggest(SuggestionKind::Ticket)(c)));
    }
    let Some(query) = Query::new(prompt).filter(|q| q.word_count() >= SIMILAR_MIN_WORDS) else {
        return out;
    };
    let is_new = |c: &&&Card| !out.iter().any(|s| s.card_id == c.id);
    let mut similar: Vec<_> = live()
        .filter(is_new)
        .filter_map(|c| Some((similarity(&query, &c.title)?, c)))
        .collect();
    similar.sort_by_key(|(score, _)| Reverse(*score));
    out.extend(
        similar
            .into_iter()
            .take(MAX_SIMILAR)
            .map(|(_, c)| suggest(SuggestionKind::Similar)(c)),
    );
    out
}
