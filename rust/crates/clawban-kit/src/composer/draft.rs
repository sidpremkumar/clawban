//! A draft: markdown to the app and the agent, and text with pills in the box.

use std::ops::Range;

use rune::TextEdit;

use super::markdown::{NewLine, smart_newline};
use crate::markdown::{AppLink, AppPlace};

/// The longest label a pill has, in characters.
const LONGEST: usize = 40;

/// A message being written, and whether files are being dragged over it.
#[derive(Default)]
pub struct Draft {
    /// The box's own text. A pill in it has its whole link for an id.
    pub(super) edit: TextEdit,
    pub(super) dropping: bool,
}

/// A link that the box shows as a pill: where it is, and its label.
fn next_link(markdown: &str, from: usize) -> Option<(Range<usize>, &str)> {
    let mut search = from;
    loop {
        let middle = search + markdown[search..].find("](clawban://")?;
        search = middle + 2;
        let Some(open) = markdown[from..middle]
            .rfind(['[', ']', '\n'])
            .map(|at| from + at)
        else {
            continue;
        };
        let Some(close) = markdown[search..].find(')').map(|at| search + at) else {
            continue;
        };
        let place = AppLink::parse(&markdown[search..close]).map(|link| link.place);
        let shown = matches!(
            place,
            Some(AppPlace::Card | AppPlace::Mission | AppPlace::Captain)
        );
        if shown && markdown[open..].starts_with('[') {
            return Some((open..close + 1, &markdown[open + 1..middle]));
        }
    }
}

/// The issue number that a card's label starts with, such as "PLA-1".
pub(super) fn identifier(label: &str) -> Option<&str> {
    let (first, _) = label.split_once(' ')?;
    let is_identifier =
        first.contains('-') && first.chars().all(|c| c.is_alphanumeric() || c == '-');
    is_identifier.then_some(first)
}

fn pill_label(label: &str) -> String {
    let label = label.trim();
    if label.is_empty() {
        return "Card".to_owned();
    }
    if label.chars().count() <= LONGEST {
        return label.to_owned();
    }
    // A long identifier still leaves a few letters of the title.
    let least = identifier(label).map_or(0, |id| id.chars().count() + 7);
    let kept: String = label.chars().take(least.max(LONGEST - 1)).collect();
    format!("{}…", kept.trim_end())
}

impl Draft {
    pub fn new(markdown: &str) -> Self {
        let mut draft = Self::default();
        draft.set(markdown);
        draft
    }

    /// Puts other text in the box, with the caret at its end. What was undone before stays undone.
    pub fn set(&mut self, markdown: &str) {
        let focused = self.edit.focused;
        self.edit = TextEdit::default();
        self.edit.focused = focused;
        self.insert(markdown);
        self.edit.clear_history();
    }

    /// Puts markdown in at the caret, with its links as pills: a mention, or a quote.
    pub fn insert(&mut self, markdown: &str) {
        self.edit.undo_group(|edit| {
            let mut from = 0;
            while let Some((at, label)) = next_link(markdown, from) {
                if at.start > from {
                    edit.insert(&markdown[from..at.start]);
                }
                edit.insert_pill(&markdown[at.clone()], &pill_label(label));
                from = at.end;
            }
            if from < markdown.len() {
                edit.insert(&markdown[from..]);
            }
        });
    }

    /// Puts a mention in the place of the last `typed` bytes before the caret, such as "@pla".
    pub fn complete(&mut self, typed: usize, markdown: &str) {
        let caret = self.edit.range().1;
        self.edit.set_selection(caret.saturating_sub(typed), caret);
        self.insert(markdown);
    }

    fn markdown_to(&self, end: usize) -> String {
        let text = &self.edit.text;
        let mut out = String::with_capacity(end);
        let mut from = 0;
        for (at, link) in self.edit.pills().take_while(|(at, _)| at.end <= end) {
            out.push_str(&text[from..at.start]);
            out.push_str(link);
            from = at.end;
        }
        out.push_str(&text[from..end.max(from)]);
        out
    }

    /// What the agent receives.
    pub fn markdown(&self) -> String {
        self.markdown_to(self.edit.text.len())
    }

    /// Where the caret is in [`Self::markdown`], in bytes.
    pub fn caret(&self) -> usize {
        self.markdown_to(self.edit.range().1).len()
    }

    /// Puts the caret at a place in [`Self::markdown`]; inside a link that is after its pill.
    pub fn set_caret(&mut self, place: usize) {
        // How much longer the markdown is than the box's text, up to where the caret goes.
        let mut longer = 0;
        let mut caret = None;
        for (at, link) in self.edit.pills() {
            if place <= at.start + longer {
                break;
            }
            if place < at.start + longer + link.len() {
                caret = Some(at.end);
                break;
            }
            longer += link.len() - at.len();
        }
        let caret = caret.unwrap_or(place - longer);
        let text = &self.edit.text;
        let caret = (0..=caret.min(text.len()))
            .rev()
            .find(|at| text.is_char_boundary(*at));
        self.edit.set_caret(caret.unwrap_or(0));
    }

    pub fn is_empty(&self) -> bool {
        self.edit.text.trim().is_empty()
    }

    pub const fn is_focused(&self) -> bool {
        self.edit.focused
    }

    /// Starts a line, going on with a list or into a code block.
    pub(super) fn new_line(&mut self) {
        let (from, to) = self.edit.range();
        let smart = (from == to)
            .then(|| smart_newline(&self.edit.text, to))
            .flatten();
        let NewLine { range, text, caret } = smart.unwrap_or_else(|| NewLine {
            range: from..to,
            text: "\n".to_owned(),
            caret: from + 1,
        });
        self.edit.set_selection(range.start, range.end);
        self.edit.insert(&text);
        self.edit.set_caret(caret);
    }
}
