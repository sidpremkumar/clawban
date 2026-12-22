//! Markdown inside a line: bold, italics, code, struck text and links. The text keeps its own line breaks.

use std::ops::Range;

use super::auto_link::bare_url;
use super::media::{decode_entities, destination};
use super::scan::{close_bracket, close_paren, code_span};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    Bold,
    Italic,
    Strike,
    Code,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InlineLink {
    pub range: Range<usize>,
    pub url: String,
}

/// Text without its marks, and where they applied, in bytes of that text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Inline {
    pub text: String,
    pub styles: Vec<(Range<usize>, Style)>,
    pub links: Vec<InlineLink>,
}

impl Inline {
    pub fn parse(markdown: &str) -> Self {
        let mut out = Self::default();
        let mut marks = Vec::new();
        out.read(markdown, true, &mut marks);
        out.finish(marks)
    }

    /// Reads `source` onto the end of the text. Runs of `*`, `_` and `~` stay in it until `finish` pairs them.
    fn read(&mut self, source: &str, links: bool, marks: &mut Vec<Mark>) {
        let first = marks.len();
        let (mut i, mut before) = (0, None);
        while let Some(c) = source[i..].chars().next() {
            let start = i;
            i += self
                .special(source, i, before, links, marks)
                .unwrap_or_else(|| {
                    self.text.push(c);
                    c.len_utf8()
                });
            before = source[start..i].chars().next_back();
        }
        pair(&mut marks[first..], &mut self.styles);
    }

    /// Reads a mark at `i`, if there is one, and says how long it was.
    fn special(
        &mut self,
        source: &str,
        i: usize,
        before: Option<char>,
        links: bool,
        marks: &mut Vec<Mark>,
    ) -> Option<usize> {
        let rest = &source[i..];
        let first = rest.chars().next()?;
        match first {
            '\\' => {
                let next = rest[1..]
                    .chars()
                    .next()
                    .filter(char::is_ascii_punctuation)?;
                self.text.push(next);
                Some(2)
            }
            '`' => {
                let Some((code, end)) = code_span(source, i) else {
                    let run = rest.len() - rest.trim_start_matches('`').len();
                    self.text.push_str(&rest[..run]);
                    return Some(run);
                };
                // One space each side is for code that itself starts or ends with a backtick.
                let bare = code
                    .strip_prefix(' ')
                    .and_then(|code| code.strip_suffix(' '));
                let code = bare.filter(|code| !code.trim().is_empty()).unwrap_or(code);
                let from = self.text.len();
                self.text.push_str(code);
                self.styles.push((from..self.text.len(), Style::Code));
                Some(end - i)
            }
            '*' | '_' | '~' => {
                let run = rest.len() - rest.trim_start_matches(first).len();
                let after = rest[run..].chars().next();
                marks.push(Mark::new(first, self.text.len(), run, before, after));
                self.text.push_str(&rest[..run]);
                Some(run)
            }
            '&' => {
                let end = rest.find(';').filter(|end| *end < 7)? + 1;
                let decoded = decode_entities(&rest[..end]);
                (decoded.len() < end).then(|| self.text.push_str(&decoded))?;
                Some(end)
            }
            '!' if rest[1..].starts_with('[') => {
                let (label, _, end) = link(source, i + 1)?;
                self.text.push_str(label);
                Some(end - i)
            }
            '[' if links => {
                let (label, dest, end) = link(source, i)?;
                let from = self.text.len();
                self.read(label, false, marks);
                self.link(from, dest);
                Some(end - i)
            }
            '<' if links => {
                let inside = &rest[1..rest.find('>')?];
                let (scheme, _) = inside.split_once(':')?;
                let is_scheme = scheme.len() > 1
                    && scheme.starts_with(|c: char| c.is_ascii_alphabetic())
                    && scheme
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"+.-".contains(&b));
                if !is_scheme || inside.contains(char::is_whitespace) {
                    return None;
                }
                let from = self.text.len();
                self.text.push_str(inside);
                self.link(from, inside);
                Some(inside.len() + 2)
            }
            _ if links && !before.is_some_and(char::is_alphanumeric) => {
                let (length, _) = bare_url(rest)?;
                let ends = ['.', ',', ';', ':', '!', '?', '*', '_', '~', '\'', '"', '`'];
                let url = rest[..length].trim_end_matches(ends);
                let from = self.text.len();
                self.text.push_str(url);
                self.link(from, url);
                Some(url.len())
            }
            _ => None,
        }
    }

    fn link(&mut self, from: usize, url: &str) {
        self.links.push(InlineLink {
            range: from..self.text.len(),
            url: decode_entities(url),
        });
    }

    /// Takes the paired marks out of the text and moves everything after them back.
    fn finish(mut self, marks: Vec<Mark>) -> Self {
        let mut cuts: Vec<Range<usize>> = marks.into_iter().flat_map(|mark| mark.cuts).collect();
        cuts.sort_by_key(|cut| cut.start);
        let moved = |at: usize| {
            let before = cuts.iter().take_while(|cut| cut.start < at);
            at - before.map(|cut| cut.end.min(at) - cut.start).sum::<usize>()
        };
        let shift = |range: &Range<usize>| moved(range.start)..moved(range.end);
        for (range, _) in &mut self.styles {
            *range = shift(range);
        }
        self.styles.retain(|(range, _)| !range.is_empty());
        self.styles
            .sort_by_key(|(range, _)| (range.start, range.end));
        for link in &mut self.links {
            link.range = shift(&link.range);
        }
        for cut in cuts.into_iter().rev() {
            self.text.replace_range(cut, "");
        }
        self
    }

    /// Puts other words in place of a link's own.
    pub fn relabel(&mut self, link: usize, label: &str) {
        let Some(old) = self.links.get(link).map(|link| link.range.clone()) else {
            return;
        };
        self.text.replace_range(old.clone(), label);
        let moved = |at: usize| match at {
            at if at <= old.start => at,
            at if at >= old.end => at - old.len() + label.len(),
            _ => old.start,
        };
        let shift = |range: &mut Range<usize>| *range = moved(range.start)..moved(range.end);
        self.styles.iter_mut().for_each(|(range, _)| shift(range));
        self.styles.retain(|(range, _)| !range.is_empty());
        self.links
            .iter_mut()
            .for_each(|link| shift(&mut link.range));
    }

    /// Markdown without its marks, for a label of one line.
    pub fn plain(markdown: &str) -> String {
        Self::parse(markdown).text
    }
}

/// `[label](dest)` from its `[`.
fn link(source: &str, from: usize) -> Option<(&str, &str, usize)> {
    let close = close_bracket(source, from)?;
    if !source[close + 1..].starts_with('(') {
        return None;
    }
    let end = close_paren(source, close + 1)?;
    let dest = destination(&source[close + 2..end])?;
    Some((&source[from + 1..close], dest, end + 1))
}

/// A run of `*`, `_` or `~` that may open or close a style.
struct Mark {
    mark: char,
    /// What isn't paired yet.
    left: Range<usize>,
    run: usize,
    opens: bool,
    closes: bool,
    cuts: Vec<Range<usize>>,
}

impl Mark {
    /// CommonMark's rules for which side of a word a run is on.
    fn new(mark: char, at: usize, run: usize, before: Option<char>, after: Option<char>) -> Self {
        let space = |c: Option<char>| c.is_none_or(char::is_whitespace);
        let punctuation =
            |c: Option<char>| c.is_some_and(|c| !c.is_alphanumeric() && !c.is_whitespace());
        let left = !space(after) && (!punctuation(after) || space(before) || punctuation(before));
        let right = !space(before) && (!punctuation(before) || space(after) || punctuation(after));
        let (opens, closes) = match mark {
            '_' => (
                left && (!right || punctuation(before)),
                right && (!left || punctuation(after)),
            ),
            '~' => (left && run <= 2, right && run <= 2),
            _ => (left, right),
        };
        Self {
            mark,
            left: at..at + run,
            run,
            opens,
            closes,
            cuts: Vec::new(),
        }
    }

    fn pairs_with(&self, close: &Self) -> bool {
        if self.mark != close.mark || !self.opens || self.left.is_empty() {
            return false;
        }
        if self.mark == '~' {
            return self.run == close.run;
        }
        // A run that can do both only pairs when the lengths don't add up to a multiple of three.
        let either = self.closes || close.opens;
        !(either
            && (self.run + close.run).is_multiple_of(3)
            && !(self.run.is_multiple_of(3) && close.run.is_multiple_of(3)))
    }
}

/// Pairs each closing run with the nearest one that opens it, inside out.
fn pair(marks: &mut [Mark], styles: &mut Vec<(Range<usize>, Style)>) {
    for close in 0..marks.len() {
        while marks[close].closes && !marks[close].left.is_empty() {
            let found = (0..close)
                .rev()
                .find(|open| marks[*open].pairs_with(&marks[close]));
            let Some(open) = found else {
                break;
            };
            let (style, count) = match marks[close].mark {
                '~' => (Style::Strike, marks[close].run),
                _ if marks[open].left.len() >= 2 && marks[close].left.len() >= 2 => {
                    (Style::Bold, 2)
                }
                _ => (Style::Italic, 1),
            };
            let from = marks[open].left.end;
            let to = marks[close].left.start;
            styles.push((from..to, style));
            marks[open].left.end -= count;
            marks[open].cuts.push(from - count..from);
            marks[close].left.start += count;
            marks[close].cuts.push(to..to + count);
            // What is between them can't open anything outside any more.
            for between in &mut marks[open + 1..close] {
                between.opens = false;
            }
        }
    }
}
