//! Folding the work between two messages (thinking, tool calls, Clawban's own notes) into one line.

use std::collections::HashSet;

use super::provenance::{Note, NoteKind, Provenance};
use super::text::one_line;
use super::transcript::{Item, ItemKind, ItemStatus, ToolKind};
use crate::ids::TranscriptItemId;

/// What the chat draws: an item on its own, or a run of work.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Block<'a> {
    Item(&'a Item),
    /// Never empty.
    Activity(Vec<&'a Item>),
}

impl<'a> Block<'a> {
    fn items(&self) -> &[&'a Item] {
        match self {
            Self::Item(item) => std::slice::from_ref(item),
            Self::Activity(items) => items,
        }
    }

    /// The first item's id, so a block keeps its identity while work is added to it.
    pub fn id(&self) -> Option<&'a TranscriptItemId> {
        self.items().first().map(|i| &i.id)
    }

    /// Whether the item is in it.
    pub fn contains(&self, id: &TranscriptItemId) -> bool {
        self.items().iter().any(|i| i.id == *id)
    }
}

/// The blocks to draw. `standalone` items have something drawn under them, such as a canvas, so they aren't folded.
pub fn group<'a>(items: &'a [Item], standalone: &HashSet<TranscriptItemId>) -> Vec<Block<'a>> {
    let mut blocks = Vec::new();
    for item in items {
        if !is_activity(item) || standalone.contains(&item.id) {
            blocks.push(Block::Item(item));
        } else if let Some(Block::Activity(run)) = blocks.last_mut() {
            run.push(item);
        } else {
            blocks.push(Block::Activity(vec![item]));
        }
    }
    blocks
}

/// Work rather than conversation. What the captain and minion tell each other, and items the user brought up, are part
/// of the conversation.
pub fn is_activity(item: &Item) -> bool {
    match &item.kind {
        ItemKind::Reasoning(_) => true,
        ItemKind::Tool(tool) => tool.page.is_none(),
        ItemKind::Message {
            is_user,
            text,
            images,
            from_agent,
        } => {
            let is_own = |kind| {
                matches!(
                    kind,
                    NoteKind::From(Provenance::Clawban) | NoteKind::Instructions
                )
            };
            *is_user && images.is_empty() && NoteKind::of(text, *from_agent).is_some_and(is_own)
        }
        ItemKind::Request(_) | ItemKind::Notice { .. } => false,
    }
}

/// The folded line for a run of work: "Inbox triage: 1 new item from the minion · 2 steps".
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ActivitySummary {
    pub text: String,
    /// How much more is inside, when `text` is a note's.
    pub detail: Option<String>,
    /// How many tool calls failed.
    pub failed: usize,
    /// A step is running, and `text` is that step.
    pub live: bool,
    /// `text` comes from a message by Clawban.
    pub from_clawban: bool,
}

impl ActivitySummary {
    /// The line for these items.
    pub fn of(items: &[&Item]) -> Self {
        let is_failed =
            |i: &&&Item| i.status == ItemStatus::Failed && matches!(i.kind, ItemKind::Tool(_));
        let failed = items.iter().filter(is_failed).count();
        if let Some(text) = items.last().and_then(|last| live_step(last)) {
            return Self {
                text,
                failed,
                live: true,
                ..Self::default()
            };
        }
        let notes: Vec<Note> = items
            .iter()
            .filter_map(|i| match &i.kind {
                ItemKind::Message {
                    text, from_agent, ..
                } => Note::parse(text, *from_agent),
                _ => None,
            })
            .collect();
        let Some(note) = notes.last() else {
            return Self {
                text: tools_text(items),
                failed,
                ..Self::default()
            };
        };
        let steps = items
            .iter()
            .filter(|i| matches!(i.kind, ItemKind::Reasoning(_) | ItemKind::Tool(_)))
            .count();
        let text = match note.kind {
            NoteKind::Instructions => note.kind.label().to_owned(),
            NoteKind::From(_) if notes.len() > 1 => format!("{} updates from Clawban", notes.len()),
            NoteKind::From(_) => one_line(&first_line(&note.body), 120),
        };
        Self {
            text,
            detail: (steps > 0).then(|| count(steps, "step")),
            failed,
            live: false,
            from_clawban: true,
        }
    }
}

fn live_step(last: &Item) -> Option<String> {
    if !last.status.is_live() && !last.streaming {
        return None;
    }
    match &last.kind {
        ItemKind::Reasoning(_) => Some("Thinking…".to_owned()),
        ItemKind::Tool(tool) => Some(tool.summary.clone()),
        _ => None,
    }
}

/// "Edited 2 files, ran 1 command", or "Thought" without tool calls.
fn tools_text(items: &[&Item]) -> String {
    const ORDER: [ToolKind; 7] = [
        ToolKind::Edit,
        ToolKind::Command,
        ToolKind::Search,
        ToolKind::Web,
        ToolKind::Subagent,
        ToolKind::Mcp,
        ToolKind::Other,
    ];
    let used = |kind| {
        items
            .iter()
            .filter(|i| matches!(&i.kind, ItemKind::Tool(t) if t.kind == kind))
            .count()
    };
    let times = |what: &str, n| {
        if n == 1 {
            what.to_owned()
        } else {
            format!("{what} {n} times")
        }
    };
    let phrases = ORDER
        .into_iter()
        .map(|kind| (kind, used(kind)))
        .filter(|(_, n)| *n > 0)
        .map(|(kind, n)| match kind {
            ToolKind::Edit => format!("edited {}", count(n, "file")),
            ToolKind::Command => format!("ran {}", count(n, "command")),
            ToolKind::Search => times("searched files", n),
            ToolKind::Web => times("searched the web", n),
            ToolKind::Subagent => format!("used {}", count(n, "subagent")),
            ToolKind::Mcp => format!("called {}", count(n, "tool")),
            ToolKind::Other => format!("took {}", count(n, "other step")),
        });
    let text = phrases.collect::<Vec<_>>().join(", ");
    let mut chars = text.chars();
    chars.next().map_or_else(
        || "Thought".to_owned(),
        |first| first.to_uppercase().chain(chars).collect(),
    )
}

fn count(n: usize, noun: &str) -> String {
    format!("{n} {noun}{}", if n == 1 { "" } else { "s" })
}

fn first_line(body: &str) -> String {
    let line = body
        .split('\n')
        .find(|l| !l.is_empty())
        .unwrap_or(body)
        .replace("**", "");
    let line = line.trim();
    line.strip_suffix('.').unwrap_or(line).to_owned()
}
