//! Mentions of issues and pull requests in a message made into links, and their bare addresses made short.

use std::collections::HashMap;

use super::app_link::AppLink;
use super::inline::scheme;
use super::link_index::LinkIndex;
use super::scan::Ahead;
use super::urls::{linear_issue, short_label};

/// `markdown` with its mentions made into links. The rest stays as it was, byte for byte.
pub fn auto_link(markdown: &str, index: &LinkIndex) -> String {
    let mut out = String::with_capacity(markdown.len() + 64);
    // Lines outside code are linked together, so that a mention can be told from what is before it.
    let mut run = String::new();
    let mut fence = None;
    for line in markdown.split_inclusive('\n') {
        match (fence, fence_mark(line)) {
            (Some(open), mark) => {
                out.push_str(line);
                if mark == Some((open, true)) {
                    fence = None;
                }
            }
            (None, Some((open, plain)))
                if plain || open == '~' || !line.trim().trim_start_matches('`').contains('`') =>
            {
                out.push_str(&linked(&std::mem::take(&mut run), index));
                out.push_str(line);
                fence = Some(open);
            }
            _ => run.push_str(line),
        }
    }
    out.push_str(&linked(&run, index));
    out
}

/// The mark of a line of three or more, up to three spaces in, and whether nothing comes after it.
fn fence_mark(line: &str) -> Option<(char, bool)> {
    let text = line.trim_start_matches(' ');
    let mark = text.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let rest = text.trim_start_matches(mark);
    (line.len() - text.len() < 4 && text.len() - rest.len() >= 3)
        .then(|| (mark, rest.trim().is_empty()))
}

/// Something found at a place in the text.
enum Token {
    /// Up to here, nothing may be changed: code, a link, an address of its own.
    Keep(usize),
    /// Up to here, this link.
    Link {
        end: usize,
        label: String,
        target: String,
    },
}

/// What is known of what is ahead in a text, and behind.
struct Reader<'t> {
    text: &'t str,
    index: &'t LinkIndex,
    angle: Ahead,
    space: Ahead,
    bracket: Ahead,
    paren: Ahead,
    pulls: Pulls,
}

fn linked(text: &str, index: &LinkIndex) -> String {
    let mut reader = Reader {
        text,
        index,
        angle: Ahead::default(),
        space: Ahead::default(),
        bracket: Ahead::default(),
        paren: Ahead::default(),
        pulls: Pulls::default(),
    };
    let mut out = String::new();
    let (mut from, mut i) = (0, 0);
    let mut before = None;
    while let Some(c) = text[i..].chars().next() {
        match token(&mut reader, i, before) {
            Some(Token::Keep(end)) => i = end,
            Some(Token::Link { end, label, target }) => {
                out.push_str(&text[from..i]);
                out.push_str(&format!("[{label}]({target})"));
                (from, i) = (end, end);
            }
            None => i += c.len_utf8(),
        }
        before = text[..i].chars().next_back();
    }
    out.push_str(&text[from..]);
    out
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// The length of the start of `text` whose characters all pass.
fn span(text: &str, mut passes: impl FnMut(char) -> bool) -> usize {
    text.find(|c| !passes(c)).unwrap_or(text.len())
}

fn token(reader: &mut Reader<'_>, at: usize, before: Option<char>) -> Option<Token> {
    let (text, index) = (reader.text, reader.index);
    let rest = &text[at..];
    let first = rest.chars().next()?;
    let keep = |length: usize| Some(Token::Keep(at + length));
    let link = |length: usize, label: &str, target: Option<String>| {
        Some(match target {
            Some(target) => Token::Link {
                end: at + length,
                label: label.to_owned(),
                target,
            },
            None => Token::Keep(at + length),
        })
    };
    match first {
        '`' => return code(rest).and_then(keep),
        '[' => return reader.markdown_link(at).map(Token::Keep),
        '<' => return reader.angle(at).map(Token::Keep),
        _ => {}
    }
    if let Some((length, is_app)) = bare_url(rest) {
        let raw =
            rest[..length].trim_end_matches(['.', ',', ';', ':', '!', '?', '*', '_', '\'', '"']);
        if is_app {
            return match AppLink::parse(raw) {
                Some(place) => link(raw.len(), place.label(), Some(place.url())),
                None => keep(length),
            };
        }
        // Any other address is made a link when it is drawn.
        return match short_label(raw) {
            Some(label) => link(raw.len(), &label, Some(raw.to_owned())),
            None => keep(length),
        };
    }
    let follows = |joining: &str| before.is_some_and(|c| is_word(c) || joining.contains(c));
    if !follows("/.&-")
        && let Some((repository, number, length)) = repository_number(rest)
    {
        let target = number.and_then(|n| index.pull_request_in(repository, n));
        return link(length, &rest[..length], target);
    }
    if !follows("/.#-")
        && let Some(length) = identifier(rest)
    {
        let id = &rest[..length];
        if let Some((url, end)) = own_address(&rest[length..], id) {
            return link(length + end, id, Some(url.to_owned()));
        }
        let after = &rest[length..];
        let goes_on = after.strip_prefix('-').unwrap_or(after);
        if !goes_on.starts_with(is_word) {
            return link(length, id, index.issue(id));
        }
    }
    if first == '#' && !follows("/&#.-") {
        let digits = span(&rest[1..], |c| c.is_ascii_digit());
        if digits > 0 && !rest[1 + digits..].starts_with(is_word) {
            // "#1" and "#12" are as often items of a list, so those need the text to say PR.
            let is_pr = digits >= 3 || reader.pulls.says_pr(text, at);
            let number = rest[1..=digits].parse().ok().filter(|_| is_pr);
            let target = number.and_then(|n| index.pull_request(n));
            return link(1 + digits, &rest[..=digits], target);
        }
    }
    None
}

fn code(rest: &str) -> Option<usize> {
    let open = span(rest, |c| c == '`');
    match rest[open..].find('`') {
        Some(inside) => {
            let close = open + inside;
            Some(close + span(&rest[close..], |c| c == '`'))
        }
        None => (open > 1).then_some(open),
    }
}

impl Reader<'_> {
    /// Where the `[text](url)` at `at` ends.
    fn markdown_link(&mut self, at: usize) -> Option<usize> {
        let text = self.text;
        let is_end = |c| matches!(c, ']' | '\n');
        let label = self.bracket.next(text, at + 1, is_end);
        text[label..].strip_prefix("](")?;
        let is_end = |c| matches!(c, ')' | '\n');
        let end = self.paren.next(text, label + 2, is_end);
        text[end..].starts_with(')').then_some(end + 1)
    }

    /// Where the `<img …>` or `<https://…>` at `at` ends.
    fn angle(&mut self, at: usize) -> Option<usize> {
        let (text, inside) = (self.text, &self.text[at + 1..]);
        let is_picture = inside
            .get(..3)
            .is_some_and(|tag| tag.eq_ignore_ascii_case("img"))
            && !inside[3..].starts_with(is_word);
        if !is_picture && scheme(inside).is_none() {
            return None;
        }
        let end = self.angle.next(text, at + 1, |c| c == '>');
        let is_whole = is_picture || self.space.next(text, at + 1, char::is_whitespace) > end;
        (is_whole && end < text.len()).then_some(end + 1)
    }
}

/// The length of a bare address, and whether it is one of Clawban's.
pub(super) fn bare_url(rest: &str) -> Option<(usize, bool)> {
    ["https://", "http://", "ftp://", "clawban://"]
        .into_iter()
        .find_map(|scheme| {
            let start = rest.get(..scheme.len())?;
            if !start.eq_ignore_ascii_case(scheme) {
                return None;
            }
            // A bracket the address opens belongs to it; one that closes the text around it doesn't.
            let mut open = 0_usize;
            let body = span(&rest[scheme.len()..], |c| {
                match c {
                    '(' => open += 1,
                    ')' if open == 0 => return false,
                    ')' => open -= 1,
                    _ => {}
                }
                !(c.is_whitespace() || "<>]".contains(c))
            });
            (body > 0).then_some((scheme.len() + body, scheme == "clawban://"))
        })
}

/// `repo#12` or `owner/repo#12`: the repository, the number and how long it all is.
fn repository_number(rest: &str) -> Option<(&str, Option<u32>, usize)> {
    let name = |text: &str| span(text, |c| is_word(c) || matches!(c, '.' | '-'));
    let mut end = name(rest);
    if end > 0 && rest[end..].starts_with('/') {
        let repo = name(&rest[end + 1..]);
        end = if repo == 0 { 0 } else { end + 1 + repo };
    }
    let digits = span(rest[end..].strip_prefix('#')?, |c| c.is_ascii_digit());
    let length = end + 1 + digits;
    (end > 0 && digits > 0 && !rest[length..].starts_with(is_word))
        .then(|| (&rest[..end], rest[end + 1..length].parse().ok(), length))
}

/// The length of a `KEY-123`.
fn identifier(rest: &str) -> Option<usize> {
    let team = span(rest, |c| c.is_ascii_alphanumeric());
    let digits = span(rest[team..].strip_prefix('-')?, |c| c.is_ascii_digit());
    let is_team = (2..=10).contains(&team) && rest.starts_with(|c: char| c.is_ascii_alphabetic());
    (is_team && digits > 0).then_some(team + 1 + digits)
}

/// ` (https://linear.app/…/issue/KEY-123…)` after `KEY-123`, as briefs for agents have it: one link, not two.
fn own_address<'t>(after: &'t str, id: &str) -> Option<(&'t str, usize)> {
    let inside = after.strip_prefix(" (")?;
    let (length, _) = bare_url(inside)?;
    let url = &inside[..length];
    let (_, named) = linear_issue(url)?;
    let is_own = named.eq_ignore_ascii_case(id) && url.starts_with("https://linear.app/");
    (is_own && inside[length..].starts_with(')')).then_some((url, length + 3))
}

/// Which numbers a text calls pull requests, by where their `#` is.
#[derive(Default)]
struct Pulls(HashMap<usize, bool>);

impl Pulls {
    /// Whether what is before `at` ends with "PR ", or with a list that starts so: "PRs #36, #35 and ".
    fn says_pr(&mut self, text: &str, at: usize) -> bool {
        const BETWEEN: [&str; 10] = [
            ", and ", ",and ", ", ", ",", " and ", " & ", " / ", " /", "/ ", "/",
        ];
        const LEADS: [&str; 4] = ["pr ", "prs ", "pull request ", "pull requests "];
        let (mut list, mut start) = (Vec::new(), at);
        let is_pr = loop {
            // The rest of a long list was read for the number before this one.
            if let Some(known) = self.0.get(&start) {
                break *known;
            }
            list.push(start);
            let rest = &text[..start];
            let led = LEADS.iter().filter_map(|lead| before_words(rest, lead));
            if led
                .into_iter()
                .any(|start| !start.ends_with(|c: char| c.is_ascii_alphanumeric()))
            {
                break true;
            }
            let number = BETWEEN.iter().find_map(|between| {
                let list = before_words(rest, between)?;
                let start = list.trim_end_matches(|c: char| c.is_ascii_digit());
                (start.len() < list.len()).then(|| start.strip_suffix('#'))?
            });
            match number {
                Some(before) => start = before.len(),
                None => break false,
            }
        };
        self.0.extend(list.into_iter().map(|at| (at, is_pr)));
        is_pr
    }
}

/// What is before `words`, in any case, at the end of `text`.
fn before_words<'t>(text: &'t str, words: &str) -> Option<&'t str> {
    let at = text.len().checked_sub(words.len())?;
    let end = text.get(at..)?;
    end.eq_ignore_ascii_case(words).then(|| &text[..at])
}
