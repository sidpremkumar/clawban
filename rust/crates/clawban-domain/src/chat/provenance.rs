//! Messages in a coordinator's chat that aren't the user talking.
//!
//! They carry a text prefix, because agents and runtimes only pass text along. This module is the only one that reads
//! those prefixes: everything else asks for a [`Provenance`].

use super::text::one_line;
use crate::inbox::messages::DISCUSS_HINT_MARKER;

/// Who a prefixed message is from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Provenance {
    /// A board's captain.
    Captain,
    /// A mission's mate.
    MissionMate,
    /// A board's minion.
    Minion,
    /// Clawban's own events and updates.
    Clawban,
    /// An inbox item the user brought to talk through.
    Inbox,
}

impl Provenance {
    /// Every provenance.
    pub const ALL: [Self; 5] = [
        Self::Captain,
        Self::MissionMate,
        Self::Minion,
        Self::Clawban,
        Self::Inbox,
    ];

    /// The text a message from it starts with.
    pub const fn prefix(self) -> &'static str {
        match self {
            Self::Captain => "[Captain]",
            Self::MissionMate => "[Mate]",
            Self::Minion => "[Minion]",
            Self::Clawban => "[Clawban]",
            Self::Inbox => "[Inbox]",
        }
    }

    /// What the chat calls it.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Captain => "Captain",
            Self::MissionMate => "Mission mate",
            Self::Minion => "Minion",
            Self::Clawban => "Clawban",
            Self::Inbox => "Inbox",
        }
    }

    /// `body` as a message from it.
    pub fn format(self, body: &str) -> String {
        format!("{} {body}", self.prefix())
    }

    /// Who `text` is from, and the rest of it.
    pub fn parse(text: &str) -> Option<(Self, &str)> {
        let text = text.trim();
        Self::ALL.into_iter().find_map(|p| {
            Some((
                p,
                text.strip_prefix(p.prefix())?
                    .trim_start_matches([' ', '\t']),
            ))
        })
    }
}

/// What a message that isn't the user's is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NoteKind {
    From(Provenance),
    /// A coordinator's starting prompt.
    Instructions,
}

impl NoteKind {
    /// What a message is; `None` for one the user typed. The runtime marks what came through Clawban as `from_agent`,
    /// and that includes the user's own messages from Clawban's composer.
    pub fn of(text: &str, from_agent: bool) -> Option<Self> {
        if !from_agent {
            return None;
        }
        let is_prompt = || OPENINGS.iter().any(|o| text.trim_start().starts_with(o));
        Provenance::parse(text)
            .map(|(p, _)| Self::From(p))
            .or_else(|| is_prompt().then_some(Self::Instructions))
    }

    /// What the chat calls it.
    pub const fn label(self) -> &'static str {
        match self {
            Self::From(provenance) => provenance.label(),
            Self::Instructions => "Starting instructions",
        }
    }
}

/// How starting prompts begin.
const OPENINGS: [&str; 3] = [
    "You are the **captain**",
    "You are the **mate**",
    "You are the **minion**",
];

/// Hints appended for the receiving thread, which the chat leaves out.
pub const HINTS: [&str; 3] = [
    " (From the board's minion. Tell the user only what is theirs to know, decide or do; answer it with \
     clawban_tell_minion.)",
    " (Do it; report back with clawban_tell_mate only what the user needs to know.)",
    " (Do it; put only what the user needs in their inbox with clawban_tell_mate.)",
];

/// A message that isn't the user's, as the chat shows it: one slim row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Note {
    pub kind: NoteKind,
    /// The message without its prefix and the hint for the receiving thread.
    pub body: String,
    /// One line for the collapsed row.
    pub summary: String,
}

impl Note {
    /// The note for a message; `None` for one the user typed.
    pub fn parse(text: &str, from_agent: bool) -> Option<Self> {
        let kind = NoteKind::of(text, from_agent)?;
        let body = match Provenance::parse(text) {
            Some((provenance, body)) => {
                let body = HINTS
                    .iter()
                    .fold(body, |b, hint| b.strip_suffix(hint).unwrap_or(b));
                match body.split_once(DISCUSS_HINT_MARKER) {
                    Some((said, _)) if provenance == Provenance::Inbox => said,
                    _ => body,
                }
            }
            None => text.trim(),
        };
        Some(Self {
            kind,
            body: body.to_owned(),
            summary: one_line(&body.replace("**", ""), 160),
        })
    }
}
