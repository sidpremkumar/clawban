//! `@` completion in the chats: finding the `@word` being typed, ranking what it could mean, and writing the reference
//! that goes in the message, a Markdown link the reader can resolve.
//!
//! Positions are byte offsets into the text and must fall between characters.

use std::ops::Range;

use crate::board::Board;
use crate::board::BoardContext;
use crate::board::canvas::Canvas;
use crate::board::column::Column;
use crate::board::link::{DeepLink, canvas_link};
use crate::board::mission_facts::MissionFacts;
use crate::card::Card;
use crate::chat::text::one_line;
use crate::ids::BoardId;
use crate::pr::PrDetails;

/// The longest query, in characters.
const QUERY_LIMIT: usize = 60;

/// The `@query` being typed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Token<'t> {
    /// Where it is, `@` included.
    pub range: Range<usize>,
    pub query: &'t str,
}

/// The `@query` that ends at `cursor`. The `@` starts the text or follows whitespace. The query may have spaces, as
/// titles do, but no line break.
pub fn token(text: &str, cursor: usize) -> Option<Token<'_>> {
    let head = text.get(..cursor)?;
    let at = head.rfind('@')?;
    let query = &head[at + 1..];
    let is_apart = head[..at]
        .chars()
        .next_back()
        .is_none_or(char::is_whitespace);
    let fits = !query.contains(['\n', '\r']) && query.chars().count() <= QUERY_LIMIT;
    (is_apart && fits).then_some(Token {
        range: at..cursor,
        query,
    })
}

/// `text` with `reference` in place of the `@query` at `range`, and the cursor after it and a space.
pub fn replace(text: &str, range: Range<usize>, reference: &str) -> (String, usize) {
    let (before, after) = (&text[..range.start], &text[range.end..]);
    let after = after.strip_prefix(' ').unwrap_or(after);
    (
        format!("{before}{reference} {after}"),
        before.len() + reference.len() + 1,
    )
}

/// `text` with `reference` put at `cursor`, or at the end, spaced from the words around it, and the cursor after it.
pub fn insert(text: &str, cursor: Option<usize>, reference: &str) -> (String, usize) {
    let (before, after) = cursor
        .and_then(|at| text.split_at_checked(at))
        .unwrap_or((text, ""));
    let lead = if before.is_empty() || before.ends_with(char::is_whitespace) {
        ""
    } else {
        " "
    };
    let trail = if after.starts_with(char::is_whitespace) {
        ""
    } else {
        " "
    };
    let head = format!("{before}{lead}{reference}{trail}");
    let cursor = head.len();
    (head + after, cursor)
}

fn link(label: &str, url: impl std::fmt::Display) -> String {
    format!("[{}]({url})", label.replace('[', "(").replace(']', ")"))
}

fn named(kind: &str, name: &str, url: impl std::fmt::Display) -> String {
    link(&format!("{kind}: {}", one_line(name, 60)), url)
}

/// `[PLA-12 Fix export](clawban://card/<id>)`
pub fn card_reference(card: &Card) -> String {
    let id = card
        .linear_issue()
        .map_or_else(String::new, |l| format!("{} ", l.identifier));
    link(
        &format!("{id}{}", one_line(&card.title, 60)),
        DeepLink::Card(card.id),
    )
}

/// `[Mission: Offline mode](clawban://mission/<id>)`
pub fn mission_reference(mission: &MissionFacts) -> String {
    named("Mission", &mission.title, DeepLink::Mission(mission.id))
}

/// `[Board: Name](clawban://board/<id>)`
pub fn board_reference(board: &Board) -> String {
    named("Board", &board.name, DeepLink::Board(board.id))
}

/// `[Canvas: Title](clawban://canvas/<board>/<canvas>)`
pub fn canvas_reference(canvas: &Canvas, on: &Board) -> String {
    named("Canvas", &canvas.title, canvas_link(on.id, &canvas.id))
}

/// `[Captain: Name](clawban://board/<id>/mate)`
pub fn captain_reference(of: &Board) -> String {
    named("Captain", &of.name, DeepLink::Captain(of.id))
}

/// `[Mate: Mission](clawban://mission/<id>)`
pub fn mission_mate_reference(of: &MissionFacts) -> String {
    named("Mate", &of.title, DeepLink::Mission(of.id))
}

/// The query in lowercase, and its words.
struct Words {
    whole: String,
    words: Vec<String>,
}

impl Words {
    fn new(query: &str) -> Self {
        let whole = query.trim().to_lowercase();
        let words = whole.split_whitespace().map(str::to_owned).collect();
        Self { whole, words }
    }

    fn all_in(&self, text: &str) -> bool {
        let text = text.to_lowercase();
        self.words.iter().all(|w| text.contains(w))
    }

    fn starts(&self, text: &str) -> bool {
        text.to_lowercase().starts_with(&self.whole)
    }

    fn is_in(&self, text: &str) -> bool {
        text.to_lowercase().contains(&self.whole)
    }

    fn rank(&self, title: &str) -> Option<u32> {
        if self.starts(title) {
            Some(1)
        } else {
            self.all_in(title).then_some(2)
        }
    }
}

/// The first `limit` of `scored` by score, keeping order among equals.
fn best<T, S: Ord + Copy>(mut scored: Vec<(S, T)>, limit: usize) -> impl Iterator<Item = T> {
    scored.sort_by_key(|(score, _)| *score);
    scored.into_iter().take(limit).map(|(_, item)| item)
}

/// A card the query could mean.
#[derive(Clone, Debug, PartialEq)]
pub struct CardMatch<'c> {
    pub card: &'c Card,
    /// What matched, when it wasn't the title or the issue: "PR #12 Fix export", "branch fix-export".
    pub detail: Option<String>,
    /// The card's column and its place on its board, when the board is known.
    pub column: Option<(usize, &'c Column)>,
}

/// Cards that match by Linear identifier, title, pull request or branch. Those on `home` come first, and an empty query
/// lists only them. Among equals the card further left on its board wins, so To Do rises and Done sinks.
pub fn cards<'c, 'd>(
    all: impl IntoIterator<Item = &'c Card>,
    boards: impl IntoIterator<Item = &'c Board, IntoIter: Clone>,
    query: &str,
    home: Option<BoardId>,
    details: impl Fn(&str) -> Option<&'d PrDetails>,
    limit: usize,
) -> Vec<CardMatch<'c>> {
    let query = Words::new(query);
    let boards = boards.into_iter();
    let mut scored = Vec::new();
    for card in all.into_iter().filter(|c| !c.pending_archive) {
        let is_away = home != Some(card.board_id);
        let hit = if query.whole.is_empty() {
            (!is_away).then_some((0, None))
        } else {
            rank(card, &query, &details)
        };
        let Some((score, detail)) = hit else { continue };
        let board = boards.clone().find(|b| b.id == card.board_id);
        let column = board.and_then(|b| {
            b.columns
                .iter()
                .enumerate()
                .find(|(_, c)| c.id == card.column_id)
        });
        scored.push((
            (is_away, score, column.map_or(0, |c| c.0)),
            CardMatch {
                card,
                detail,
                column,
            },
        ));
    }
    scored.sort_by(|(a, x), (b, y)| {
        a.cmp(b)
            .then(x.card.sort_order.total_cmp(&y.card.sort_order))
    });
    scored
        .into_iter()
        .take(limit)
        .map(|(_, found)| found)
        .collect()
}

/// How well a card matches, lower is better, with what matched.
fn rank<'d>(
    card: &Card,
    query: &Words,
    details: impl Fn(&str) -> Option<&'d PrDetails>,
) -> Option<(u32, Option<String>)> {
    let mut hits = Vec::new();
    if let Some(issue) = card.linear_issue() {
        let id = issue.identifier.to_lowercase();
        let score = if id == query.whole {
            Some(0)
        } else {
            query.starts(&id).then_some(1)
        };
        hits.extend(score.or(query.is_in(&id).then_some(3)).map(|s| (s, None)));
    }
    let title = if query.starts(&card.title) {
        Some(2)
    } else {
        query.all_in(&card.title).then_some(4)
    };
    hits.extend(title.map(|s| (s, None)));
    let number: Option<u64> = query
        .whole
        .strip_prefix('#')
        .unwrap_or(&query.whole)
        .parse()
        .ok();
    for pr in card.agent.iter().flat_map(|a| &a.pull_requests) {
        let found = details(&pr.url);
        let score = if number == Some(pr.number) {
            1
        } else if query.is_in(&pr.url) {
            2
        } else if found.is_some_and(|d| query.all_in(&d.title)) {
            5
        } else if found
            .and_then(|d| d.head_ref_name.as_ref())
            .is_some_and(|b| query.is_in(b))
        {
            6
        } else {
            continue;
        };
        let title = found.map_or_else(String::new, |d| format!(" {}", d.title));
        hits.push((score, Some(format!("PR #{}{title}", pr.number))));
    }
    let branch = card
        .agent
        .as_ref()
        .and_then(|a| a.branch.as_ref())
        .filter(|b| query.is_in(b));
    hits.extend(branch.map(|b| (6, Some(format!("branch {b}")))));
    hits.into_iter().min_by_key(|(score, _)| *score)
}

/// Open missions that match by title or goal, best first, then in board order. An empty query matches them all, and so
/// does the start of the word "mission".
pub fn missions<'m>(all: &'m [MissionFacts], query: &str, limit: usize) -> Vec<&'m MissionFacts> {
    let query = Words::new(query);
    let score = |m: &MissionFacts| {
        let by_goal = || query.all_in(&m.goal).then_some(3);
        query
            .rank(&m.title)
            .or_else(by_goal)
            .or_else(|| query.starts("mission").then_some(4))
    };
    let hits = all
        .iter()
        .filter(|m| m.is_open())
        .filter_map(|m| Some((score(m)?, m)))
        .collect();
    best(hits, limit).collect()
}

/// A board, or a canvas on one.
#[derive(Clone, Copy, Debug)]
pub enum BoardMatch<'b> {
    Board(&'b Board),
    Canvas(&'b Canvas, &'b Board),
}

impl BoardMatch<'_> {
    /// What goes in the message.
    pub fn reference(&self) -> String {
        match self {
            Self::Board(board) => board_reference(board),
            Self::Canvas(canvas, board) => canvas_reference(canvas, board),
        }
    }
}

/// Boards other than `excluding` and their canvases, boards first, up to `limit` of each. An empty query lists nothing,
/// so these don't crowd out cards and missions.
pub fn boards<'b>(
    all: impl IntoIterator<Item = &'b Board, IntoIter: Clone>,
    query: &str,
    excluding: Option<BoardId>,
    limit: usize,
) -> Vec<BoardMatch<'b>> {
    let query = Words::new(query);
    if query.whole.is_empty() {
        return Vec::new();
    }
    let others = all.into_iter().filter(|b| Some(b.id) != excluding);
    let boards = others
        .clone()
        .filter_map(|b| Some((query.rank(&b.name)?, BoardMatch::Board(b))))
        .collect();
    let canvases = others.flat_map(|b| b.canvases.iter().map(move |c| (c, b)));
    let canvases = canvases
        .filter_map(|(c, b)| Some((query.rank(&c.title)?, BoardMatch::Canvas(c, b))))
        .collect();
    best(boards, limit).chain(best(canvases, limit)).collect()
}

/// A coordinator to ask: a board's captain or a mission's mate.
#[derive(Clone, Copy, Debug)]
pub enum CoordinatorMatch<'b> {
    Captain(&'b Board),
    MissionMate(&'b MissionFacts),
}

impl CoordinatorMatch<'_> {
    /// What goes in the message.
    pub fn reference(&self) -> String {
        match self {
            Self::Captain(board) => captain_reference(board),
            Self::MissionMate(mission) => mission_mate_reference(mission),
        }
    }

    fn name(&self) -> &str {
        match self {
            Self::Captain(board) => &board.name,
            Self::MissionMate(mission) => &mission.title,
        }
    }

    /// What the user types to find it: `captain-of-payments-api`.
    pub fn handle(&self) -> String {
        let kind = match self {
            Self::Captain(_) => "captain-of",
            Self::MissionMate(_) => "mate-of",
        };
        format!("{kind}-{}", alphanumeric_words(self.name()).join("-"))
    }

    fn score(&self, words: &[String]) -> Option<u32> {
        let whole = words.concat();
        let name = alphanumeric_words(self.name()).concat();
        if alphanumeric_words(&self.handle())
            .concat()
            .starts_with(&whole)
        {
            Some(1)
        } else if name.starts_with(&whole) {
            Some(2)
        } else {
            words.iter().all(|w| name.contains(w)).then_some(3)
        }
    }
}

fn alphanumeric_words(text: &str) -> Vec<String> {
    let text = text.to_lowercase();
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Captains of boards other than `excluding`, then mates of their open missions, up to `limit` of each, by handle or
/// name. An empty query lists nothing.
pub fn coordinators<'b>(
    all: &[BoardContext<'b>],
    query: &str,
    excluding: Option<BoardId>,
    limit: usize,
) -> Vec<CoordinatorMatch<'b>> {
    let words = alphanumeric_words(query);
    if words.is_empty() {
        return Vec::new();
    }
    let others = || all.iter().filter(|on| Some(on.board.id) != excluding);
    let captains = others()
        .filter(|on| on.board.captain.is_some())
        .map(|on| CoordinatorMatch::Captain(on.board));
    let with_mate = others()
        .flat_map(|on| on.missions)
        .filter(|m| m.is_open() && m.mate.is_some());
    let mates = with_mate.map(CoordinatorMatch::MissionMate);
    let scored = |hits: &mut dyn Iterator<Item = CoordinatorMatch<'b>>| -> Vec<_> {
        hits.filter_map(|m| Some((m.score(&words)?, m))).collect()
    };
    let (captains, mates) = (scored(&mut { captains }), scored(&mut { mates }));
    best(captains, limit).chain(best(mates, limit)).collect()
}
