//! Changing one part of a JSON text and leaving every other byte as it was: the order of keys, the indentation, and how
//! numbers and strings are written. Settings files belong to the user, so they are never written back from a parsed
//! value.

use std::ops::Range;

/// Deeper nesting than any settings file has.
const DEEPEST: usize = 100;

/// Why a text can't be edited.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum JsonError {
    #[error("not valid JSON ({0})")]
    Invalid(String),
    /// Programs disagree on which of the two counts.
    #[error("the key \"{0}\" is there twice")]
    Duplicate(String),
}

/// A value and where it is in the text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Node {
    pub span: Range<usize>,
    pub kind: Kind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    Object(Vec<Member>),
    Array(Vec<Node>),
    Text(String),
    /// A number, `true`, `false` or `null`.
    Other,
}

/// A key and its value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Member {
    pub key: String,
    /// From the key's quote to the value's end.
    pub span: Range<usize>,
    pub value: Node,
}

impl Node {
    /// The value under `key`, when this is an object that has it.
    pub fn get(&self, key: &str) -> Option<&Node> {
        self.members()
            .iter()
            .find(|member| member.key == key)
            .map(|member| &member.value)
    }

    /// An object's members, else none.
    pub fn members(&self) -> &[Member] {
        match &self.kind {
            Kind::Object(members) => members,
            _ => &[],
        }
    }

    /// A list's items. `None` for anything else.
    pub fn items(&self) -> Option<&[Node]> {
        match &self.kind {
            Kind::Array(items) => Some(items),
            _ => None,
        }
    }

    /// A string's text.
    pub fn text(&self) -> Option<&str> {
        match &self.kind {
            Kind::Text(text) => Some(text),
            _ => None,
        }
    }

    pub fn is_object(&self) -> bool {
        matches!(self.kind, Kind::Object(_))
    }

    /// Where its members or items are.
    fn children(&self) -> Vec<Range<usize>> {
        match &self.kind {
            Kind::Object(members) => members.iter().map(|m| m.span.clone()).collect(),
            Kind::Array(items) => items.iter().map(|item| item.span.clone()).collect(),
            Kind::Text(_) | Kind::Other => Vec::new(),
        }
    }
}

/// A value to put in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum New<'a> {
    Text(&'a str),
    List(Vec<New<'a>>),
    Object(Vec<(&'a str, New<'a>)>),
}

/// Reads a whole JSON text.
pub fn parse(text: &str) -> Result<Node, JsonError> {
    // The scanner below only finds where things are; this decides whether they are allowed.
    serde_json::from_str::<serde::de::IgnoredAny>(text)
        .map_err(|error| JsonError::Invalid(error.to_string()))?;
    let mut scanner = Scanner { text, at: 0 };
    scanner.space();
    scanner.value(0)
}

/// `text` with `value` added at the end of `container`, under `key` when that is an object.
pub fn insert(text: &str, container: &Node, key: Option<&str>, value: &New<'_>) -> String {
    let style = Style::of(text);
    let children = container.children();
    let own_line = children
        .first()
        .and_then(|first| indentation(text, first.start));
    let is_spread = match children.is_empty() {
        true => style.is_spread,
        false => own_line.is_some(),
    };
    let outer = line_indentation(text, container.span.start);
    let indent = own_line.map_or_else(|| format!("{outer}{}", style.unit), str::to_owned);
    let mut new = key.map_or_else(String::new, |key| format!("{}: ", quoted(key)));
    let layout = is_spread.then_some(indent.as_str());
    style.write(value, layout, &mut new);

    let newline = style.newline;
    match (children.last(), is_spread) {
        (Some(last), true) => replace(
            text,
            last.end..last.end,
            &format!(",{newline}{indent}{new}"),
        ),
        (Some(last), false) => replace(text, last.end..last.end, &format!(", {new}")),
        (None, true) => replace(
            text,
            inside(container),
            &format!("{newline}{indent}{new}{newline}{outer}"),
        ),
        (None, false) => replace(text, inside(container), &new),
    }
}

/// `text` without the member or item of `container` at `index`, and without one comma beside it.
pub fn remove(text: &str, container: &Node, index: usize) -> String {
    let children = container.children();
    let Some(child) = children.get(index) else {
        return text.to_owned();
    };
    let before = index.checked_sub(1).and_then(|at| children.get(at));
    let gone = match (before, children.get(index + 1)) {
        (Some(before), _) => before.end..child.end,
        (None, Some(after)) => child.start..after.start,
        (None, None) => inside(container),
    };
    replace(text, gone, "")
}

/// `text` with other bytes at `span`.
pub fn replace(text: &str, span: Range<usize>, with: &str) -> String {
    format!("{}{with}{}", &text[..span.start], &text[span.end..])
}

/// `text` as a JSON string.
pub fn quoted(text: &str) -> String {
    serde_json::Value::from(text).to_string()
}

/// Between a container's brackets.
fn inside(container: &Node) -> Range<usize> {
    container.span.start + 1..container.span.end - 1
}

/// The spaces before `at` when nothing else is on its line.
pub fn indentation(text: &str, at: usize) -> Option<&str> {
    let line = text[..at].rfind('\n')? + 1;
    let before = &text[line..at];
    before.bytes().all(is_blank).then_some(before)
}

/// The spaces the line that holds `at` starts with.
fn line_indentation(text: &str, at: usize) -> &str {
    let line = text[..at].rfind('\n').map_or(0, |newline| newline + 1);
    let length = text[line..at].bytes().take_while(|b| is_blank(*b)).count();
    &text[line..line + length]
}

const fn is_blank(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t')
}

/// How the file is laid out, so that what is added looks like the rest.
struct Style<'a> {
    unit: &'a str,
    newline: &'static str,
    /// Things are on lines of their own.
    is_spread: bool,
}

impl<'a> Style<'a> {
    fn of(text: &'a str) -> Self {
        let first_key = text.find('"');
        let unit = first_key
            .and_then(|at| indentation(text, at))
            .filter(|unit| !unit.is_empty());
        Self {
            unit: unit.unwrap_or("  "),
            newline: if text.contains("\r\n") { "\r\n" } else { "\n" },
            is_spread: unit.is_some() || first_key.is_none(),
        }
    }

    /// Writes `value`, spread over lines when it is at an indentation.
    fn write(&self, value: &New<'_>, indent: Option<&str>, out: &mut String) {
        let (open, close, items): (char, char, Vec<(Option<&str>, &New<'_>)>) = match value {
            New::Text(text) => return out.push_str(&quoted(text)),
            New::List(items) => ('[', ']', items.iter().map(|item| (None, item)).collect()),
            New::Object(members) => {
                let members = members.iter().map(|(key, value)| (Some(*key), value));
                ('{', '}', members.collect())
            }
        };
        let inner = indent.map(|indent| format!("{indent}{}", self.unit));
        out.push(open);
        for (index, (key, item)) in items.into_iter().enumerate() {
            match &inner {
                Some(inner) => {
                    out.push_str(if index == 0 { "" } else { "," });
                    out.push_str(self.newline);
                    out.push_str(inner);
                }
                None => out.push_str(if index == 0 { "" } else { ", " }),
            }
            if let Some(key) = key {
                out.push_str(&quoted(key));
                out.push_str(": ");
            }
            self.write(item, inner.as_deref(), out);
        }
        if let Some(indent) = indent {
            out.push_str(self.newline);
            out.push_str(indent);
        }
        out.push(close);
    }
}

/// Finds where the values of a text that is known to be JSON are.
struct Scanner<'a> {
    text: &'a str,
    at: usize,
}

impl Scanner<'_> {
    fn peek(&self) -> Option<u8> {
        self.text.as_bytes().get(self.at).copied()
    }

    fn space(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.at += 1;
        }
    }

    /// Past `byte`, if it's next.
    fn takes(&mut self, byte: u8) -> bool {
        self.space();
        let is_next = self.peek() == Some(byte);
        self.at += usize::from(is_next);
        is_next
    }

    fn value(&mut self, depth: usize) -> Result<Node, JsonError> {
        if depth > DEEPEST {
            return Err(JsonError::Invalid("nested too deeply".to_owned()));
        }
        self.space();
        let start = self.at;
        let kind = match self.peek() {
            Some(b'"') => Kind::Text(self.string()?),
            Some(b'{') => {
                self.at += 1;
                Kind::Object(self.object(depth)?)
            }
            Some(b'[') => {
                self.at += 1;
                let mut items = Vec::new();
                while !self.takes(b']') {
                    items.push(self.value(depth + 1)?);
                    self.takes(b',');
                }
                Kind::Array(items)
            }
            _ => {
                while !matches!(
                    self.peek(),
                    None | Some(b',' | b'}' | b']' | b' ' | b'\t' | b'\n' | b'\r')
                ) {
                    self.at += 1;
                }
                Kind::Other
            }
        };
        Ok(Node {
            span: start..self.at,
            kind,
        })
    }

    fn object(&mut self, depth: usize) -> Result<Vec<Member>, JsonError> {
        let mut members: Vec<Member> = Vec::new();
        while !self.takes(b'}') {
            let start = self.at;
            let key = self.string()?;
            if members.iter().any(|member| member.key == key) {
                return Err(JsonError::Duplicate(key));
            }
            self.takes(b':');
            let value = self.value(depth + 1)?;
            members.push(Member {
                key,
                span: start..self.at,
                value,
            });
            self.takes(b',');
        }
        Ok(members)
    }

    /// Past a string, whose first quote is next.
    fn string(&mut self) -> Result<String, JsonError> {
        let start = self.at;
        self.at += 1;
        loop {
            match self.peek() {
                Some(b'"') => break,
                Some(b'\\') => self.at += 2,
                Some(_) => self.at += 1,
                None => return Err(JsonError::Invalid("a string has no end".to_owned())),
            }
        }
        self.at += 1;
        serde_json::from_str(&self.text[start..self.at])
            .map_err(|error| JsonError::Invalid(error.to_string()))
    }
}

#[cfg(test)]
mod tests;
