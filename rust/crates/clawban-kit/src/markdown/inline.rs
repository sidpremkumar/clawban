//! Markdown inside a line: bold, italics, code, struck text and links. The text keeps its own line breaks.

use std::collections::HashMap;
use std::ops::Range;

use super::auto_link::bare_url;
use super::media::{decode_entities, destination};
use super::scan::{Ahead, Links, code_span};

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

/// What a reader of one text knows of what is ahead of it.
struct Reader<'t> {
    source: &'t str,
    /// Whether links are read. Not in a link's own label.
    links: bool,
    /// What may end an address in `<>`: its `>` or a space.
    angle: Ahead,
    found: Links<'t>,
}

impl<'t> Reader<'t> {
    fn new(source: &'t str, links: bool) -> Self {
        Self {
            source,
            links,
            angle: Ahead::default(),
            found: Links::of(source),
        }
    }

    /// `[label](dest)` from its `[`.
    fn link(&mut self, from: usize) -> Option<(&'t str, &'t str, usize)> {
        let (label, raw, end) = self.found.at(from)?;
        Some((label, destination(raw)?, end))
    }

    /// The address in the `<…>` at `at`.
    fn angle(&mut self, at: usize) -> Option<&'t str> {
        let rest = &self.source[at + 1..];
        let scheme = scheme(rest).filter(|scheme| *scheme > 1)?;
        let is_end = |c: char| c == '>' || c.is_whitespace();
        let end = self.angle.next(self.source, at + 1 + scheme, is_end);
        let inside = &self.source[at + 1..end];
        self.source[end..].starts_with('>').then_some(inside)
    }
}

/// How long the scheme is that `text` starts with, before its `:`.
pub(super) fn scheme(text: &str) -> Option<usize> {
    let is_in = |b: u8| b.is_ascii_alphanumeric() || b"+.-".contains(&b);
    let length = text.bytes().take_while(|b| is_in(*b)).count();
    let is_one = text.starts_with(|c: char| c.is_ascii_alphabetic());
    (is_one && text[length..].starts_with(':')).then_some(length)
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
        let mut reader = Reader::new(source, links);
        let (mut i, mut before) = (0, None);
        while let Some(c) = source[i..].chars().next() {
            let start = i;
            i += self
                .special(&mut reader, i, before, marks)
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
        reader: &mut Reader<'_>,
        i: usize,
        before: Option<char>,
        marks: &mut Vec<Mark>,
    ) -> Option<usize> {
        let (source, links) = (reader.source, reader.links);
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
                let end = rest.bytes().take(7).position(|b| b == b';')? + 1;
                let decoded = decode_entities(&rest[..end]);
                (decoded.len() < end).then(|| self.text.push_str(&decoded))?;
                Some(end)
            }
            '!' if rest[1..].starts_with('[') => {
                let (label, _, end) = reader.link(i + 1)?;
                self.text.push_str(label);
                Some(end - i)
            }
            '[' if links => {
                let (label, dest, end) = reader.link(i)?;
                let from = self.text.len();
                self.read(label, false, marks);
                self.link(from, dest);
                Some(end - i)
            }
            '<' if links => {
                let inside = reader.angle(i)?;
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
        // How much is gone before each cut.
        let gone = cuts.iter().scan(0, |gone, cut| {
            let before = *gone;
            *gone += cut.len();
            Some(before)
        });
        let gone: Vec<usize> = gone.collect();
        let moved = |at: usize| {
            let last = cuts.partition_point(|cut| cut.start < at).checked_sub(1);
            at - last.map_or(0, |i| gone[i] + cuts[i].end.min(at) - cuts[i].start)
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
        let mut text = String::with_capacity(self.text.len());
        let mut from = 0;
        for cut in cuts {
            text.push_str(&self.text[from..cut.start]);
            from = cut.end;
        }
        text.push_str(&self.text[from..]);
        self.text = text;
        self
    }

    /// Puts other words in place of those of some links: which links, in their order, and the words.
    pub fn relabel(&mut self, labels: &[(usize, String)]) {
        let mut text = String::with_capacity(self.text.len());
        // Where each of them was, and where its words are now.
        let mut moves: Vec<(Range<usize>, Range<usize>)> = Vec::new();
        let mut from = 0;
        for (link, label) in labels {
            let Some(old) = self.links.get(*link).map(|link| link.range.clone()) else {
                continue;
            };
            text.push_str(&self.text[from..old.start]);
            let start = text.len();
            text.push_str(label);
            from = old.end;
            moves.push((old, start..text.len()));
        }
        if moves.is_empty() {
            return;
        }
        text.push_str(&self.text[from..]);
        self.text = text;
        let moved = |at: usize| {
            let before = moves.partition_point(|(old, _)| old.start < at);
            match before.checked_sub(1).map(|last| &moves[last]) {
                Some((old, new)) if at >= old.end => at - old.end + new.end,
                Some((_, new)) => new.start,
                None => at,
            }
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

    /// All that [`Mark::pairs_with`] asks of a closing run: where one finds nothing, neither does another like it.
    const fn like(&self) -> (char, bool, usize) {
        let run = if self.mark == '~' {
            self.run
        } else {
            self.run % 3
        };
        (self.mark, self.opens, run)
    }
}

/// Pairs each closing run with the nearest one that opens it, inside out.
fn pair(marks: &mut [Mark], styles: &mut Vec<(Range<usize>, Style)>) {
    // The runs so far that can still open something.
    let mut open: Vec<usize> = Vec::new();
    // How many of those, from the first, nothing like a closing run pairs with.
    let mut searched: HashMap<(char, bool, usize), usize> = HashMap::new();
    for close in 0..marks.len() {
        while marks[close].closes && !marks[close].left.is_empty() {
            let bottom = searched.entry(marks[close].like()).or_default();
            let mut above = open.iter().enumerate().skip(*bottom).rev();
            let found = above.find(|(_, open)| marks[**open].pairs_with(&marks[close]));
            let Some((place, opener)) = found.map(|(place, opener)| (place, *opener)) else {
                *bottom = open.len();
                break;
            };
            let (style, count) = match marks[close].mark {
                '~' => (Style::Strike, marks[close].run),
                _ if marks[opener].left.len() >= 2 && marks[close].left.len() >= 2 => {
                    (Style::Bold, 2)
                }
                _ => (Style::Italic, 1),
            };
            let from = marks[opener].left.end;
            let to = marks[close].left.start;
            styles.push((from..to, style));
            marks[opener].left.end -= count;
            marks[opener].cuts.push(from - count..from);
            marks[close].left.start += count;
            marks[close].cuts.push(to..to + count);
            // What is between them can't open anything outside any more.
            for between in open.drain(place + 1..) {
                marks[between].opens = false;
            }
            if marks[opener].left.is_empty() {
                open.pop();
            }
            for bottom in searched.values_mut() {
                *bottom = open.len().min(*bottom);
            }
        }
        if marks[close].opens && !marks[close].left.is_empty() {
            open.push(close);
        }
    }
}
