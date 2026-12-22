//! Where a notification comes from, and where a click on it lands.
//!
//! Its second line names the board, then who on it is asking ("Trailhead › 🎯 Mission: Map tiles"), so the user can tell the
//! board's captain from a mission's mate or a card's agent before opening anything. The bar shown after the click names it
//! again.

use clawban_domain::board::Board;
use clawban_domain::board::link::DeepLink;
use clawban_domain::card::Card;
use clawban_domain::card::agent::CardAgent;
use clawban_domain::ids::{BoardId, CardId};
use clawban_domain::mission::model::Mission;
use clawban_domain::time::Timestamp;
use clawban_engine::ports::{Notification, Target};
use clawban_engine::query::View;

/// The most characters of a name in the second line.
const NAME_LIMIT: usize = 40;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Speaker {
    Captain,
    Mission {
        name: String,
    },
    Agent {
        name: String,
    },
    /// About a card that has no agent.
    Card {
        name: String,
    },
    Inbox,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Origin {
    pub board_id: BoardId,
    pub board: String,
    pub speaker: Speaker,
    /// The mission a card belongs to, said before the card.
    pub mission: Option<String>,
    /// The card it is about, so the board can point at it after the click.
    pub card: Option<CardId>,
}

impl Origin {
    fn on(board: &Board, speaker: Speaker) -> Self {
        Self {
            board_id: board.id,
            board: board.name.clone(),
            speaker,
            mission: None,
            card: None,
        }
    }

    pub fn captain(board: &Board) -> Self {
        Self::on(board, Speaker::Captain)
    }

    pub fn inbox(board: &Board) -> Self {
        Self::on(board, Speaker::Inbox)
    }

    pub fn mission(mission: &Mission, board: &Board) -> Self {
        let name = short(&mission.title);
        Self::on(board, Speaker::Mission { name })
    }

    /// A card's agent, or the card itself when it has none, under the mission it is a stage of.
    pub fn card(card: &Card, board: &Board, missions: &[Mission]) -> Self {
        let name = card_name(card);
        let speaker = if card.agent.is_some() {
            Speaker::Agent { name }
        } else {
            Speaker::Card { name }
        };
        let mission = missions.iter().find(|m| Some(m.id) == card.mission_id);
        Self {
            mission: mission.map(|m| short(&m.title)),
            card: Some(card.id),
            ..Self::on(board, speaker)
        }
    }

    /// Who a link's target speaks for; `None` when the target is gone.
    pub fn of(link: DeepLink, view: &View) -> Option<Self> {
        match link {
            DeepLink::Board(id) | DeepLink::Captain(id) => view.board(id).map(Self::captain),
            DeepLink::Inbox(id) => view.board(id).map(Self::inbox),
            DeepLink::Mission(id) => {
                let (board, mission) = view.mission(id)?;
                Some(Self::mission(mission, board))
            }
            DeepLink::Card(id) | DeepLink::AgentChat(id) => {
                let card = view.card(id)?;
                let board = view.board(card.board_id)?;
                Some(Self::card(card, board, view.missions_on(board.id)))
            }
        }
    }

    /// Who is asking, without the board.
    pub fn speaker_label(&self) -> String {
        let speaker = match &self.speaker {
            Speaker::Captain => "⛵ Captain".to_owned(),
            Speaker::Inbox => "📥 Inbox".to_owned(),
            Speaker::Mission { name } => format!("🎯 Mission: {name}"),
            Speaker::Agent { name } => format!("🤖 Agent · {name}"),
            Speaker::Card { name } => name.clone(),
        };
        match &self.mission {
            Some(mission) => format!("🎯 Mission: {mission} › {speaker}"),
            None => speaker,
        }
    }

    /// The notification's second line.
    pub fn subtitle(&self) -> String {
        format!("{} › {}", self.board, self.speaker_label())
    }
}

/// A card's Linear id when it has one, as the title is in the body; else its title.
fn card_name(card: &Card) -> String {
    let issue = card
        .linear_issue()
        .map(|issue| issue.identifier.to_string());
    issue.unwrap_or_else(|| short(&card.title))
}

/// The first line, cut to a length that fits.
fn short(name: &str) -> String {
    let line = name.lines().find(|l| !l.is_empty()).unwrap_or(name).trim();
    if line.chars().count() <= NAME_LIMIT {
        return line.to_owned();
    }
    let cut: String = line.chars().take(NAME_LIMIT - 1).collect();
    format!("{cut}…")
}

/// The link a notification opens.
pub const fn link(target: Target) -> DeepLink {
    match target {
        // The board's captain is who speaks for it.
        Target::Board(id) => DeepLink::Captain(id),
        Target::Inbox(id) => DeepLink::Inbox(id),
        Target::Card(id) => DeepLink::Card(id),
        Target::Mission(id) => DeepLink::Mission(id),
    }
}

/// What a notification shows and carries.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Content {
    pub body: String,
    /// What Notification Center groups it under.
    pub group: Option<String>,
    pub link: Option<DeepLink>,
}

/// macOS has a subtitle for the origin; Rune's notifications have none, so it is the body's first line.
pub fn content(notification: &Notification, view: Option<&View>) -> Content {
    let link = notification.target.map(link);
    let origin = link
        .zip(view)
        .and_then(|(link, view)| Origin::of(link, view));
    Content {
        body: match &origin {
            Some(origin) => format!("{}\n{}", origin.subtitle(), notification.body),
            None => notification.body.clone(),
        },
        group: origin.map(|o| format!("board-{}", o.board_id)),
        link,
    }
}

/// A notification of ours the user clicked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tap {
    pub title: String,
    pub link: Option<DeepLink>,
}

/// Where a click goes: to what the notification is about, except that a card whose agent waits on the user opens the
/// agent's chat.
pub fn destination(tap: &Tap, view: &View) -> Option<DeepLink> {
    let link = tap.link?;
    let DeepLink::Card(id) = link else {
        return Some(link);
    };
    let agent = view.card(id).and_then(|card| card.agent.as_ref());
    let is_your_turn =
        |a: &CardAgent| a.can_chat() && (a.needs_input() || a.finished_awaiting_user());
    Some(if agent.is_some_and(is_your_turn) {
        DeepLink::AgentChat(id)
    } else {
        link
    })
}

/// Where the user arrived from a notification: a bar says what it was and who asked, until they dismiss it or leave the
/// board.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Landing {
    pub title: String,
    pub origin: Origin,
    pub at: Timestamp,
}

impl Landing {
    /// `None` when what the link opens is gone.
    pub fn of(tap: &Tap, link: DeepLink, view: &View, at: Timestamp) -> Option<Self> {
        Some(Self {
            title: tap.title.clone(),
            origin: Origin::of(link, view)?,
            at,
        })
    }

    /// The board is the one on show, so it is left out.
    pub fn text(&self) -> String {
        format!("{} — {}", self.title, self.origin.speaker_label())
    }
}

/// A card the board scrolls to and points at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spotlight {
    pub card: CardId,
    pub board: BoardId,
    pub at: Timestamp,
}

impl Spotlight {
    /// The card to point at: a notification's or one the user picked, whichever came last.
    pub fn target(landing: Option<&Landing>, picked: Option<Self>) -> Option<Self> {
        let landed = landing.and_then(|landing| {
            Some(Self {
                card: landing.origin.card?,
                board: landing.origin.board_id,
                at: landing.at,
            })
        });
        match (landed, picked) {
            (Some(landed), Some(picked)) if landed.at > picked.at => Some(landed),
            (landed, picked) => picked.or(landed),
        }
    }
}

#[cfg(test)]
#[path = "origin_tests.rs"]
mod tests;
