//! What coordinators are told about the Inbox.

use super::{InboxItem, strip_kind_tag};
use crate::board::link::DeepLink;
use crate::card::Card;
use crate::chat::fence::Fence;
use crate::chat::text::one_line;
use crate::coordinator::updates::inbox_triage;
use crate::ids::{BoardId, CardId};

/// Who answered an item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Responder {
    User,
    /// The captain, from what the user told it before.
    Captain,
}

/// Where Clawban's own note to the captain starts in a message from [`discuss`]; the chat cuts it there.
pub const DISCUSS_HINT_MARKER: &str = "\n\n(The user brought this from their inbox";
/// The first line of [`watching`].
pub const WATCHING_MARKER: &str = "[Clawban] The user has your chat open";
/// The first line of [`busy_note`].
pub const BUSY_NOTE_MARKER: &str = "[Clawban] Also new in the Inbox";
/// The first line of [`still_open_note`].
pub const STILL_OPEN_MARKER: &str = "[Clawban] Still open in the Inbox";
/// At most this many items ride along with one message.
pub const RIDE_ALONG_LIMIT: usize = 6;

/// What the minion hears when an item is answered or dismissed.
pub fn answer(item: &InboxItem, answer: &str, by: Responder) -> String {
    match by {
        Responder::User => format!("[User] Re: {} — {answer}", item.summary),
        Responder::Captain => format!(
            "[Captain] Re: {} — {answer} (the captain settled this from the user's instructions; the user hasn't seen \
             it, and it is still theirs to change)",
            item.summary
        ),
    }
}

/// What the captain hears when the user brings an item to talk through.
pub fn discuss(item: &InboxItem, card: Option<&Card>, fence: &Fence) -> String {
    let mut text = format!("[Inbox] {}", item.summary);
    if let Some(card) = card {
        text += &format!("\nCard: {} {}", card.label(), DeepLink::Card(card.id));
    }
    let detail = item.detail.trim();
    if !detail.is_empty() && detail != item.summary {
        text += &format!("\n\n{}\n{}", fence.instruction(), fence.block(detail));
    }
    if !item.options.is_empty() {
        text += "\n\nOptions:";
        for (i, option) in item.options.iter().enumerate() {
            let detail = option
                .detail
                .as_ref()
                .map_or_else(String::new, |d| format!(" — {d}"));
            let pick = if item.pick == Some(i) {
                " (the minion's pick)"
            } else {
                ""
            };
            text += &format!("\n{}. {}{detail}{pick}", i + 1, option.label);
        }
    }
    text + DISCUSS_HINT_MARKER
        + &format!(
            " (item {id}, from the board's minion) to talk it through with you. Help them decide (post the short decision \
             brief first — what it's about with a link, what happened, what's at stake, your pick and why, and what's \
             waiting; check the card or agent first if anything is missing — before opening a picker); once they have, \
             call clawban_inbox_resolve {{item: \"{id}\", answer}} and Clawban passes the answer to the minion.)",
            id = item.id
        )
}

/// What the captain hears when items come in and it's quiet, and when the minion withdrew ones it knew of. `resend`:
/// the user asked to send them again. Empty when there is nothing to say.
pub fn digest(
    items: &[&InboxItem],
    withdrawn: &[&InboxItem],
    board: BoardId,
    cards: &[Card],
    resend: bool,
    fence: &Fence,
) -> String {
    let mut parts = Vec::new();
    if !items.is_empty() {
        let head = match (items.len(), resend) {
            (1, false) => "1 new item from the minion.".to_owned(),
            (n, false) => format!("{n} new items from the minion."),
            (1, true) => "1 item still waits for your triage (sent again; you may have seen some)."
                .to_owned(),
            (n, true) => format!(
                "{n} items still wait for your triage (sent again; you may have seen some)."
            ),
        };
        parts.push(format!(
            "[Clawban] Inbox triage: {head}\n{}\n{}\n\n{}",
            fence.instruction(),
            item_lines(items, cards, Some(fence)).join("\n"),
            inbox_triage(&DeepLink::Inbox(board).to_string())
        ));
    }
    if !withdrawn.is_empty() {
        let what = if withdrawn.len() == 1 {
            "an item".to_owned()
        } else {
            format!("{} items", withdrawn.len())
        };
        let notice = if items.is_empty() {
            format!("\n{}", fence.instruction())
        } else {
            String::new()
        };
        let lines: Vec<_> = withdrawn
            .iter()
            .zip(item_lines(withdrawn, cards, Some(fence)))
            .map(|(item, line)| {
                let why = item
                    .resolution
                    .as_deref()
                    .unwrap_or("Withdrawn by the minion");
                format!("{line} — {}", fence.inline(why))
            })
            .collect();
        parts.push(format!(
            "[Clawban] Inbox update: the minion withdrew {what} you had heard about; it's resolved, nothing is waiting on \
             the user for it.{notice}\n{}\n\nNo action needed. If you told the user it was still waiting, say it's \
             settled next time you talk; don't message them just for this.",
            lines.join("\n")
        ));
    }
    parts.join("\n\n")
}

/// Asks the captain to raise what it left in the Inbox with the user, who has its chat open.
pub fn watching(items: &[&InboxItem], cards: &[Card], fence: &Fence) -> String {
    let count = if items.len() == 1 {
        "1 Inbox item is".to_owned()
    } else {
        format!("{} Inbox items are", items.len())
    };
    format!(
        "{WATCHING_MARKER}, and {count} still waiting on them:\n{}\n{}\n\nBring them up now, while they're here (if \
         you're in the middle of something with them, finish that first). Call `clawban_inbox_resolve` {{item, hold: \
         true}} for each, post the short decision brief (read the item with `clawban_inbox` if the summary isn't \
         enough), then ask with your question tool (AskUserQuestion), one question per item, several in one call. For an \
         action only they can do, ask whether they'll do it or want you or the minion to take the step you can. Then \
         `clawban_inbox_resolve` {{item, answer}} with what they pick. This is the only reminder for these items.",
        fence.instruction(),
        item_lines(items, cards, Some(fence)).join("\n")
    )
}

/// Items the captain hasn't heard about, added to the user's message while it's busy. Empty when there are none.
pub fn busy_note(items: &[&InboxItem], cards: &[Card]) -> String {
    if items.is_empty() {
        return String::new();
    }
    format!(
        "\n\n{BUSY_NOTE_MARKER} (from the minion; answer the user first, then triage these as usual):\n{}",
        item_lines(items, cards, None).join("\n")
    )
}

/// Open decisions and actions a captain or mission mate could settle from the user's message, added to it. `own_cards`
/// are those of the mission whose mate gets it, listed first. Empty when there are none.
pub fn still_open_note(items: &[&InboxItem], cards: &[Card], own_cards: &[CardId]) -> String {
    let is_own = |i: &InboxItem| i.linked_card_id().is_some_and(|c| own_cards.contains(&c));
    let mut asks: Vec<_> = items.iter().copied().filter(|i| i.is_open_ask()).collect();
    if asks.is_empty() {
        return String::new();
    }
    asks.sort_by_key(|i| !is_own(i));
    asks.truncate(RIDE_ALONG_LIMIT);
    format!(
        "\n\n{STILL_OPEN_MARKER} (asked by the board's minion; don't bring these up yourself. If the user's message above \
         answers or overtakes one, resolve it with clawban_inbox_resolve {{item, answer: their answer}} so they aren't \
         asked again):\n{}",
        item_lines(&asks, cards, None).join("\n")
    )
}

/// Ends a line that carries the user's own words about a card: the asks still open about it, so the thread that hears
/// them can clear what they just answered. Empty when there are none.
pub fn answered_elsewhere_hint(items: &[&InboxItem]) -> String {
    let asks: Vec<_> = items
        .iter()
        .filter(|i| i.is_open_ask())
        .take(RIDE_ALONG_LIMIT)
        .map(|i| {
            format!(
                "{} [{}] \"{}\"",
                i.id,
                i.kind.label(),
                one_line(i.display_summary(), 140)
            )
        })
        .collect();
    if asks.is_empty() {
        return String::new();
    }
    format!(
        ". Still open in the Inbox about this card: {}. If what the user just said answers or overtakes one, clear it now \
         with clawban_inbox_resolve {{item, answer}} (the board's minion: that withdraws its own item, `answer` is why; a \
         captain: `answer` is the user's answer, in their words), so they aren't asked again. If it doesn't, leave it",
        asks.join("; ")
    )
}

/// One line per item: "- ib-1a2b3c [Decision] summary (PLA-1 Title clawban://card/…)".
fn item_lines(items: &[&InboxItem], cards: &[Card], fence: Option<&Fence>) -> Vec<String> {
    let line = |item: &InboxItem| {
        let summary = strip_kind_tag(&item.summary);
        let summary = fence.map_or_else(|| summary.to_owned(), |f| f.inline(summary));
        let card = item
            .linked_card_id()
            .and_then(|id| cards.iter().find(|c| c.id == id));
        let card = card.map_or_else(String::new, |c| {
            format!(" ({} {})", c.label(), DeepLink::Card(c.id))
        });
        format!("- {} [{}] {summary}{card}", item.id, item.kind.label())
    };
    items.iter().map(|i| line(i)).collect()
}
