//! Inbox items: what a board's minion asks of the user.

pub mod messages;
pub mod review;

use serde::{Deserialize, Serialize};

use crate::chat::text::{cap, flatten};
use crate::ids::{CardId, InboxItemId};
use crate::time::Timestamp;

/// Longest summary, in characters.
pub const SUMMARY_LIMIT: usize = 120;
/// An item's drawn page is cut at this many characters.
pub const HTML_LIMIT: usize = 20_000;

/// What an item asks of the user.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InboxKind {
    Decision,
    Action,
    /// Nothing: it's only worth knowing.
    Fyi,
}

impl InboxKind {
    /// What the user calls it.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Decision => "Decision",
            Self::Action => "Action",
            Self::Fyi => "FYI",
        }
    }

    /// Decisions and actions need the user.
    pub fn needs_user(self) -> bool {
        self != Self::Fyi
    }
}

/// One answer the user can pick with a click.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct InboxOption {
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

/// Something a board's minion brought to the user: it stays open until they answer or dismiss it.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InboxItem {
    pub id: InboxItemId,
    pub kind: InboxKind,
    /// One line.
    pub summary: String,
    /// The minion's full message, in Markdown.
    pub detail: String,
    #[serde(rename = "cardID", default, skip_serializing_if = "Option::is_none")]
    pub card_id: Option<CardId>,
    /// A small page the minion drew for the item, shown instead of `detail`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub html: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<InboxOption>,
    /// The minion's recommendation, as an index into `options`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pick: Option<usize>,
    pub created_at: Timestamp,
    /// When the user answered or dismissed it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolved_at: Option<Timestamp>,
    /// The answer, or "Dismissed".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolution: Option<String>,
    /// When it last went out to the captain.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub digested_at: Option<Timestamp>,
    /// When Clawban sent it to the captain again by itself, after the captain's run failed. At most once.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_resent_at: Option<Timestamp>,
    /// When the captain finished a clean run after getting it and left it for the user.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reviewed_at: Option<Timestamp>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notified_at: Option<Timestamp>,
    /// When the captain and the user began talking it through. The captain has it until it's resolved.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub discussed_at: Option<Timestamp>,
    /// When the user last said something elsewhere that may answer it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_spoke_at: Option<Timestamp>,
    /// Set when the minion withdrew an item the captain knew of, until the captain is told.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub withdrawn_unheard_at: Option<Timestamp>,
    /// When the captain was asked to raise it with a user who had its chat open. At most once.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub presented_at: Option<Timestamp>,
}

impl InboxItem {
    /// An open item.
    pub fn new(
        id: InboxItemId,
        kind: InboxKind,
        summary: impl Into<String>,
        detail: impl Into<String>,
        created_at: Timestamp,
    ) -> Self {
        Self {
            id,
            kind,
            summary: summary.into(),
            detail: detail.into(),
            card_id: None,
            html: None,
            options: Vec::new(),
            pick: None,
            created_at,
            resolved_at: None,
            resolution: None,
            digested_at: None,
            auto_resent_at: None,
            reviewed_at: None,
            notified_at: None,
            discussed_at: None,
            user_spoke_at: None,
            withdrawn_unheard_at: None,
            presented_at: None,
        }
    }

    /// The card it's about: `card_id`, else the first card link in its text (the minion often only links the card).
    pub fn linked_card_id(&self) -> Option<CardId> {
        self.card_id
            .or_else(|| linked_card(&self.detail))
            .or_else(|| linked_card(&self.summary))
    }

    /// The summary without a leading "[decision]" tag.
    pub fn display_summary(&self) -> &str {
        strip_kind_tag(&self.summary)
    }

    /// Not answered or dismissed.
    pub const fn is_open(&self) -> bool {
        self.resolved_at.is_none()
    }

    /// Open, and being talked through with the captain.
    pub const fn is_held(&self) -> bool {
        self.is_open() && self.discussed_at.is_some()
    }

    /// The captain has finished with it, or an older build already notified the user.
    pub const fn is_reviewed_by_captain(&self) -> bool {
        self.reviewed_at.is_some() || self.notified_at.is_some()
    }

    /// Open and asking something of the user.
    pub fn is_open_ask(&self) -> bool {
        self.is_open() && self.kind.needs_user()
    }
}

fn linked_card(text: &str) -> Option<CardId> {
    let (_, after) = text.split_once("clawban://card/")?;
    after.get(..36)?.parse().ok()
}

/// `text` without a leading "[decision]", "[action]" or "[fyi]".
pub fn strip_kind_tag(text: &str) -> &str {
    let tagged = text
        .trim_start()
        .strip_prefix('[')
        .and_then(|rest| rest.split_once(']'));
    match tagged {
        Some((tag, rest))
            if ["decision", "action", "fyi"].contains(&tag.to_lowercase().as_str()) =>
        {
            rest.strip_prefix(':').unwrap_or(rest).trim_start()
        }
        _ => text,
    }
}

/// A summary for a message that came without one: its first sentence, on one line, without Markdown emphasis.
pub fn summary_from(message: &str) -> String {
    let paragraph = message
        .split("\n\n")
        .find(|p| !p.trim().is_empty())
        .unwrap_or_default();
    let flat = flatten(&paragraph.replace("**", "").replace('`', ""));
    let flat = flat.trim_start_matches(['#', '-', '>', '*', ' ']);
    let ends_sentence = |(i, c): &(usize, char)| {
        matches!(c, '.' | '!' | '?') && flat[i + 1..].chars().next().is_none_or(char::is_whitespace)
    };
    let sentence = match flat.char_indices().find(ends_sentence) {
        Some((i, '.')) => &flat[..i],
        Some((i, _)) => &flat[..=i],
        None => flat,
    };
    cap(sentence, SUMMARY_LIMIT)
}

/// The items a captain's message answers, by "Re: ib-1a2b3c".
pub fn settled_item_ids(message: &str) -> Vec<InboxItemId> {
    let lower = message.to_lowercase();
    let after_re = lower.split("re:").skip(1);
    after_re
        .filter_map(|rest| {
            let id = rest.trim_start().get(..9)?;
            let hex = id.strip_prefix("ib-")?;
            hex.bytes()
                .all(|b| b.is_ascii_hexdigit())
                .then(|| InboxItemId::new(id))
        })
        .collect()
}

#[cfg(test)]
mod tests;
