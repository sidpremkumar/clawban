//! ⌘V outside a text field: a pasted pull request or Linear issue opens the session that has it.

use clawban_domain::card::Card;
use clawban_domain::ids::CardId;
use clawban_domain::search::agents::PastedReference;
use clawban_store::settings::SessionTarget;

use super::open;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pasted {
    /// The agent's chat, in Clawban.
    Chat(CardId),
    /// The agent in the app it runs in.
    Agent(CardId),
    /// The card on its board: its agent has nowhere to open.
    Card(CardId),
    /// Find Agent with this text: no session has it, or several do.
    Search(String),
}

/// What pasting `text` does; `None` for text that is no reference.
pub fn action<'c>(
    text: &str,
    cards: impl IntoIterator<Item = &'c Card>,
    target: SessionTarget,
) -> Option<Pasted> {
    let reference = PastedReference::parse(text)?;
    let mut matching = cards.into_iter().filter(|card| reference.matches(card));
    let (Some(card), None) = (matching.next(), matching.next()) else {
        return Some(Pasted::Search(text.trim().to_owned()));
    };
    let agent = card.agent.as_ref();
    Some(match agent {
        Some(agent) if target == SessionTarget::Clawban && agent.can_chat() => {
            Pasted::Chat(card.id)
        }
        Some(agent) if open::can_open(agent) => Pasted::Agent(card.id),
        _ => Pasted::Card(card.id),
    })
}
