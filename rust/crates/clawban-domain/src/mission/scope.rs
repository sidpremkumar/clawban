//! Write scopes: which files a stage may write, and whether two stages could write the same one.

use std::ops::RangeInclusive;

use super::strings::refusals::{ScopeConflict, ScopeIssue};

/// Most characters in one scope.
pub const MAX_LENGTH: usize = 1024;

/// One entry of a stage's write scopes, checked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scope {
    kind: Kind,
    /// Relative to the repo.
    path: String,
    segments: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Glob,
    /// `new: <path>`, a file or folder the stage creates.
    New,
}

impl Scope {
    /// Checks one entry.
    pub fn parse(raw: &str) -> Result<Self, ScopeIssue> {
        let whole = raw.trim();
        if whole.is_empty() {
            return Err(ScopeIssue::Empty);
        }
        let length = whole.chars().count();
        if length > MAX_LENGTH {
            return Err(ScopeIssue::TooLong(length));
        }
        let new = whole
            .split_at_checked(4)
            .filter(|(mark, _)| mark.eq_ignore_ascii_case("new:"))
            .map(|(_, path)| path.trim());
        let (kind, path) = match new {
            Some("") => return Err(ScopeIssue::EmptyNew),
            Some(path) if path.contains(['*', '?', '[', ']']) => {
                return Err(ScopeIssue::WildcardInNew(path.to_owned()));
            }
            Some(path) => (Kind::New, path),
            None => (Kind::Glob, whole),
        };
        if path.starts_with(['/', '~']) {
            return Err(ScopeIssue::NotRelative(whole.to_owned()));
        }
        if path.contains(['\\', '\0']) {
            return Err(ScopeIssue::BadCharacter(whole.to_owned()));
        }
        let segments = segments(path);
        for segment in &segments {
            match segment.as_str() {
                "" => return Err(ScopeIssue::EmptySegment(whole.to_owned())),
                "." | ".." => return Err(ScopeIssue::DotSegment(whole.to_owned())),
                s if kind == Kind::Glob && tokens(s).is_none() => {
                    return Err(ScopeIssue::BadClass {
                        scope: whole.to_owned(),
                        segment: s.to_owned(),
                    });
                }
                _ => {}
            }
        }
        Ok(Self {
            kind,
            path: path.to_owned(),
            segments,
        })
    }

    /// How it is saved and shown: `Sources/*.swift` or `new: Sources/Trail.swift`.
    pub fn shown(&self) -> String {
        match self.kind {
            Kind::Glob => self.path.clone(),
            Kind::New => format!("new: {}", self.path),
        }
    }

    fn is_new(&self) -> bool {
        self.kind == Kind::New
    }
}

fn segments(path: &str) -> Vec<String> {
    path.split('/').map(str::to_owned).collect()
}

/// A tracked file, split at its slashes.
pub(super) struct RepoFile {
    path: String,
    segments: Vec<String>,
}

impl RepoFile {
    pub(super) fn all(paths: Vec<String>) -> Vec<Self> {
        paths
            .into_iter()
            .map(|path| Self {
                segments: path
                    .split('/')
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
                    .collect(),
                path,
            })
            .collect()
    }
}

/// Two new paths in one list that are the same, or one inside the other.
pub(super) fn conflicting_new(scopes: &[Scope]) -> Vec<(String, String)> {
    let new: Vec<&Scope> = scopes.iter().filter(|s| s.is_new()).collect();
    let mut out = Vec::new();
    for (i, a) in new.iter().enumerate() {
        for b in &new[i + 1..] {
            if one_holds_the_other(&a.segments, &b.segments) {
                out.push((a.path.clone(), b.path.clone()));
            }
        }
    }
    out
}

/// Whether two stages' scopes, as saved, could touch the same file. No file list is needed: it compares patterns.
pub fn conflict(a: &[String], a_tag: &str, b: &[String], b_tag: &str) -> Result<(), ScopeConflict> {
    let parse = |all: &[String], tag: &str| -> Result<Vec<Scope>, ScopeConflict> {
        all.iter()
            .map(|raw| {
                Scope::parse(raw).map_err(|_| ScopeConflict::Invalid {
                    tag: tag.to_owned(),
                    scope: raw.clone(),
                })
            })
            .collect()
    };
    overlap(&parse(a, a_tag)?, a_tag, &parse(b, b_tag)?, b_tag, None)
}

/// Whether two stages could touch the same file: new paths against each other and against globs, then globs against
/// the repo's `files` when they're known. Globs that match nothing tracked, or no known repo, are compared as
/// patterns.
pub(super) fn overlap(
    a: &[Scope],
    a_tag: &str,
    b: &[Scope],
    b_tag: &str,
    files: Option<&[RepoFile]>,
) -> Result<(), ScopeConflict> {
    let on = |path: &str, a_scope: &Scope, b_scope: &Scope| ScopeConflict::OnPath {
        a: a_tag.to_owned(),
        b: b_tag.to_owned(),
        path: path.to_owned(),
        a_scope: a_scope.shown(),
        b_scope: b_scope.shown(),
    };
    let split = |all: &'_ [Scope]| -> (Vec<Scope>, Vec<Scope>) {
        all.iter().cloned().partition(Scope::is_new)
    };
    let ((a_new, a_globs), (b_new, b_globs)) = (split(a), split(b));
    for x in &a_new {
        for y in &b_new {
            if one_holds_the_other(&x.segments, &y.segments) {
                return Err(ScopeConflict::NewPaths {
                    a: a_tag.to_owned(),
                    b: b_tag.to_owned(),
                    a_path: x.path.clone(),
                    b_path: y.path.clone(),
                });
            }
        }
    }
    for new in &a_new {
        if let Some(glob) = b_globs.iter().find(|g| glob_reaches(g, new)) {
            return Err(on(&new.path, new, glob));
        }
    }
    for new in &b_new {
        if let Some(glob) = a_globs.iter().find(|g| glob_reaches(g, new)) {
            return Err(on(&new.path, glob, new));
        }
    }
    let files = files.unwrap_or(&[]);
    let mut a_unmatched: Vec<bool> = vec![true; a_globs.len()];
    let mut b_unmatched: Vec<bool> = vec![true; b_globs.len()];
    for file in files {
        let first_a = first_match(&a_globs, file, &mut a_unmatched);
        let first_b = first_match(&b_globs, file, &mut b_unmatched);
        if let (Some(x), Some(y)) = (first_a, first_b) {
            return Err(on(&file.path, &a_globs[x], &b_globs[y]));
        }
    }
    for x in unmatched(&a_globs, &a_unmatched) {
        for y in unmatched(&b_globs, &b_unmatched) {
            if globs_meet(&x.segments, &y.segments) {
                return Err(ScopeConflict::Globs {
                    a: a_tag.to_owned(),
                    b: b_tag.to_owned(),
                    a_glob: x.path.clone(),
                    b_glob: y.path.clone(),
                });
            }
        }
    }
    Ok(())
}

/// The first glob that matches `file`; clears the mark of every one that does.
fn first_match(globs: &[Scope], file: &RepoFile, unmatched: &mut [bool]) -> Option<usize> {
    let mut first = None;
    for (i, glob) in globs.iter().enumerate() {
        if (first.is_none() || unmatched[i]) && glob_matches(&glob.segments, &file.segments) {
            unmatched[i] = false;
            first = first.or(Some(i));
        }
    }
    first
}

fn unmatched<'s>(globs: &'s [Scope], marks: &[bool]) -> impl Iterator<Item = &'s Scope> {
    globs
        .iter()
        .zip(marks.to_vec())
        .filter_map(|(glob, unmatched)| unmatched.then_some(glob))
}

/// The same path, or one is a folder the other is in.
fn one_holds_the_other(a: &[String], b: &[String]) -> bool {
    a.iter().zip(b).all(|(x, y)| x == y)
}

/// A glob could write a new path, something under it, or a folder it's in.
fn glob_reaches(glob: &Scope, new: &Scope) -> bool {
    let mut under = new.segments.clone();
    under.push("**".to_owned());
    (1..=new.segments.len()).any(|n| glob_matches(&glob.segments, &new.segments[..n]))
        || globs_meet(&glob.segments, &under)
}

// MARK: Globs

/// Whether a sequence of `m` pattern parts and one of `n` can stand for the same thing. A star stands for any number
/// of the other's parts; any other two parts have to `meet`.
fn align(
    m: usize,
    n: usize,
    left_star: impl Fn(usize) -> bool,
    right_star: impl Fn(usize) -> bool,
    meet: impl Fn(usize, usize) -> bool,
) -> bool {
    // `rows[i][j]`: what's left of the first from `i` and of the second from `j` can.
    let mut rows = vec![vec![false; n + 1]; m + 1];
    for i in (0..=m).rev() {
        for j in (0..=n).rev() {
            rows[i][j] = if i == m && j == n {
                true
            } else if i < m && left_star(i) {
                rows[i + 1][j] || (j < n && rows[i][j + 1])
            } else if j < n && right_star(j) {
                rows[i][j + 1] || (i < m && rows[i + 1][j])
            } else {
                i < m && j < n && rows[i + 1][j + 1] && meet(i, j)
            };
        }
    }
    rows[0][0]
}

/// Whether a glob matches a path, segment by segment.
pub fn glob_matches(glob: &[String], path: &[String]) -> bool {
    align(
        glob.len(),
        path.len(),
        |i| glob[i] == "**",
        |_| false,
        |i, j| segment_matches(&glob[i], &path[j]),
    )
}

/// Whether some path matches both globs.
pub fn globs_meet(a: &[String], b: &[String]) -> bool {
    align(
        a.len(),
        b.len(),
        |i| a[i] == "**",
        |j| b[j] == "**",
        |i, j| segments_meet(&a[i], &b[j]),
    )
}

/// One piece of a pattern within a segment.
#[derive(Debug, PartialEq, Eq)]
enum Token {
    Star,
    Any,
    One(char),
    Class(Class),
}

/// `[a-z_]` or `[!a-z]`.
#[derive(Debug, PartialEq, Eq)]
struct Class {
    negated: bool,
    /// Single characters are ranges of one.
    ranges: Vec<RangeInclusive<char>>,
}

impl Class {
    fn matches(&self, c: char) -> bool {
        c != '/' && self.ranges.iter().any(|r| r.contains(&c)) != self.negated
    }

    /// Some character is in both. Printable ASCII stands in for "anything else" when both are negated.
    fn meets(&self, other: &Self) -> bool {
        let bounds = self
            .ranges
            .iter()
            .chain(&other.ranges)
            .flat_map(|r| [*r.start(), *r.end()]);
        bounds
            .chain(' '..='~')
            .any(|c| self.matches(c) && other.matches(c))
    }
}

/// A segment's pattern; `None` when a character class in it is malformed.
fn tokens(segment: &str) -> Option<Vec<Token>> {
    let chars: Vec<char> = segment.chars().collect();
    let mut out: Vec<Token> = Vec::with_capacity(chars.len());
    let mut i = 0;
    while let Some(c) = chars.get(i) {
        i += 1;
        match c {
            '*' if out.last() == Some(&Token::Star) => {}
            '*' => out.push(Token::Star),
            '?' => out.push(Token::Any),
            '[' => {
                let (class, length) = class(&chars[i..])?;
                out.push(Token::Class(class));
                i += length;
            }
            c => out.push(Token::One(*c)),
        }
    }
    Some(out)
}

/// The class `chars` starts with, just after its `[`, and how many characters it takes with its `]`.
fn class(chars: &[char]) -> Option<(Class, usize)> {
    let negated = matches!(chars.first(), Some('!' | '^'));
    let mut i = usize::from(negated);
    let mut ranges: Vec<RangeInclusive<char>> = Vec::new();
    loop {
        match chars.get(i..)? {
            [']', ..] if !ranges.is_empty() => return Some((Class { negated, ranges }, i + 1)),
            [start, '-', end, ..] if *end != ']' => {
                if start > end {
                    return None;
                }
                ranges.push(*start..=*end);
                i += 3;
            }
            [one, ..] => {
                ranges.push(*one..=*one);
                i += 1;
            }
            [] => return None,
        }
    }
}

fn segment_matches(pattern: &str, literal: &str) -> bool {
    let Some(tokens) = tokens(pattern) else {
        return false;
    };
    let chars: Vec<char> = literal.chars().collect();
    align(
        tokens.len(),
        chars.len(),
        |i| tokens[i] == Token::Star,
        |_| false,
        |i, j| match &tokens[i] {
            Token::Star | Token::Any => true,
            Token::One(c) => *c == chars[j],
            Token::Class(class) => class.matches(chars[j]),
        },
    )
}

fn segments_meet(a: &str, b: &str) -> bool {
    let (Some(a), Some(b)) = (tokens(a), tokens(b)) else {
        return false;
    };
    align(
        a.len(),
        b.len(),
        |i| a[i] == Token::Star,
        |j| b[j] == Token::Star,
        |i, j| match (&a[i], &b[j]) {
            (Token::One(x), Token::One(y)) => x == y,
            (Token::One(c), Token::Class(class)) | (Token::Class(class), Token::One(c)) => {
                class.matches(*c)
            }
            (Token::Class(x), Token::Class(y)) => x.meets(y),
            (Token::Star | Token::Any, _) | (_, Token::Star | Token::Any) => true,
        },
    )
}
