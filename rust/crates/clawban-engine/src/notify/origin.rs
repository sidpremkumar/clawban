//! Where a notification comes from: the board, and who on it is asking.
//!
//! It is the notification's subtitle ("OVH Migration › 🎯 Mission: Debezium"), so the user can tell the captain from a
//! mission's mate or a card's agent before opening anything, and the bar shown after the click names it again.

use clawban_domain::board::Board;
use clawban_domain::card::Card;
use clawban_domain::ids::{BoardId, CardId};
use clawban_domain::mission::model::Mission;
use clawban_domain::time::Timestamp;

use crate::ports::Target;
use crate::query::View;

/// The longest name in a subtitle.
const LONGEST_NAME: usize = 40;

/// Who asks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Speaker {
    /// The board's captain.
    Captain,
    /// A mission's mate, or the captain speaking for the mission. Its title.
    Mission(String),
    /// A card's agent, and the mission the card belongs to.
    Agent {
        card: String,
        mission: Option<String>,
    },
    /// A card without an agent.
    Card {
        name: String,
        mission: Option<String>,
    },
    /// What the minion brought the user.
    Inbox,
}

/// Where a notification comes from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Origin {
    /// Notifications are grouped by it.
    pub board: BoardId,
    pub board_name: String,
    pub speaker: Speaker,
    /// The card to point at after the click.
    pub card: Option<CardId>,
}

impl Origin {
    fn new(board: &Board, speaker: Speaker) -> Self {
        Self {
            board: board.id,
            board_name: board.name.clone(),
            speaker,
            card: None,
        }
    }

    pub fn captain(board: &Board) -> Self {
        Self::new(board, Speaker::Captain)
    }

    pub fn mission(mission: &Mission, board: &Board) -> Self {
        Self::new(board, Speaker::Mission(short(&mission.title)))
    }

    pub fn inbox(board: &Board) -> Self {
        Self::new(board, Speaker::Inbox)
    }

    /// `missions` are the board's.
    pub fn card(card: &Card, board: &Board, missions: &[Mission]) -> Self {
        let mission = missions.iter().find(|m| Some(m.id) == card.mission_id);
        let mission = mission.map(|m| short(&m.title));
        let issue = card.linear_issue().map(|issue| issue.identifier.clone());
        let name = issue.unwrap_or_else(|| short(&card.title));
        let speaker = match card.agent {
            Some(_) => Speaker::Agent {
                card: name,
                mission,
            },
            None => Speaker::Card { name, mission },
        };
        Self {
            card: Some(card.id),
            ..Self::new(board, speaker)
        }
    }

    /// Where a notification that opens `target` comes from. `None` when that is gone.
    pub fn of(target: Target, view: &View) -> Option<Self> {
        match target {
            Target::Card(id) => {
                let card = view.card(id)?;
                let missions = view.missions_on(card.board_id);
                Some(Self::card(card, view.board(card.board_id)?, missions))
            }
            Target::Mission(id) => {
                let (board, mission) = view.mission(id)?;
                Some(Self::mission(mission, board))
            }
            Target::Board(id) => view.board(id).map(Self::captain),
            Target::Inbox(id) => view.board(id).map(Self::inbox),
        }
    }

    /// "🎯 Mission: Debezium › 🤖 Agent · PLA-1999": who asks, without the board.
    pub fn speaker_label(&self) -> String {
        let under = |mission: &Option<String>, who: String| match mission {
            Some(mission) => format!("🎯 Mission: {mission} › {who}"),
            None => who,
        };
        match &self.speaker {
            Speaker::Captain => "⛵ Captain".to_owned(),
            Speaker::Mission(title) => format!("🎯 Mission: {title}"),
            Speaker::Agent { card, mission } => under(mission, format!("🤖 Agent · {card}")),
            Speaker::Card { name, mission } => under(mission, name.clone()),
            Speaker::Inbox => "📥 Inbox".to_owned(),
        }
    }

    /// The notification's subtitle.
    pub fn subtitle(&self) -> String {
        format!("{} › {}", self.board_name, self.speaker_label())
    }

    /// The bar shown after the click: what it was, then who asked. The board is the one on show.
    pub fn landing(&self, title: &str) -> String {
        format!("{title} — {}", self.speaker_label())
    }
}

/// The first line of a name, cut when it is long.
fn short(name: &str) -> String {
    let line = name.lines().find(|line| !line.is_empty()).unwrap_or(name);
    let line = line.trim();
    if line.chars().count() <= LONGEST_NAME {
        return line.to_owned();
    }
    let cut: String = line.chars().take(LONGEST_NAME - 1).collect();
    format!("{cut}…")
}

/// A card the board points at: a clicked notification's, or one picked from the "needs you" bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pointer {
    pub board: BoardId,
    pub card: CardId,
    pub at: Timestamp,
}

impl Pointer {
    /// The newer of the two.
    pub fn newest(landing: Option<Self>, spotlight: Option<Self>) -> Option<Self> {
        match (landing, spotlight) {
            (Some(landing), Some(spotlight)) if landing.at > spotlight.at => Some(landing),
            (landing, spotlight) => spotlight.or(landing),
        }
    }
}
