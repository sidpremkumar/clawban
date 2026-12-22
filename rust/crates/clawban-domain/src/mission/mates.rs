//! Who looks after a mission: its own mission mate, started when planning does or when the user opens an older
//! mission, else the board's captain.

use super::model::Mission;
use super::strings::mates as words;
use super::text;
use crate::board::Board;
use crate::coordinator::{CoordinatorThread, CrewMember, CrewMessage, MissionMate};
use crate::ids::{MessageId, MissionId, ThreadId};
use crate::time::{Span, Timestamp};

/// How long after a mission's mate failed to start before opening its tab tries again.
pub const RETRY_AFTER: Span = Span::minutes(5);
/// How long a finished mission's mate is kept before its thread is settled.
pub const SETTLE_AFTER: Span = Span::minutes(10);

/// Starting a mission's mate. Kept in memory by whoever starts them, not saved.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MateStart {
    #[default]
    NotTried,
    /// One is being started right now.
    InFlight,
    FailedAt(Timestamp),
}

/// Why a mission's mate is started, which decides how it is briefed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MateBrief {
    /// The user just started planning.
    Planning,
    /// It takes over a mission that has been going on.
    Handoff,
}

/// The mission is under way without a mate of its own: it is from before mission mates, or its mate couldn't start.
pub fn needs_handoff(mission: &Mission) -> bool {
    mission.phase.is_started() && mission.live_mate().is_none()
}

/// Opening the mission's tab now would hand it to its own mate.
pub fn will_hand_off(mission: &Mission, start: MateStart, now: Timestamp) -> bool {
    needs_handoff(mission)
        && match start {
            MateStart::NotTried => true,
            MateStart::InFlight => false,
            MateStart::FailedAt(at) => now.since(at) >= RETRY_AFTER,
        }
}

/// The mission has been over long enough for its mate to go.
pub fn is_ready_to_settle(mission: &Mission, now: Timestamp) -> bool {
    !mission.phase.is_open()
        && mission.live_mate().is_some()
        && now.since(mission.updated_at) >= SETTLE_AFTER
}

/// The thread that hears about a mission: its own mate, else the captain.
pub fn coordinator<'a>(mission: &'a Mission, on: &'a Board) -> Option<&'a CoordinatorThread> {
    mission
        .live_mate()
        .map(|m| &m.thread)
        .or_else(|| on.captain.as_ref().map(|c| &c.thread))
}

/// Which conversation a tab of the chat shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChatRoute<'m> {
    /// The board's tab: the captain.
    Captain,
    /// A mission with its own mate.
    Mate(&'m MissionMate),
    /// A mission still with the captain, about to be handed over.
    HandingOff,
    /// A mission the captain keeps: its own mate couldn't start.
    WithCaptain,
}

impl<'m> ChatRoute<'m> {
    /// The conversation for a mission's tab, or the board's when there is no mission.
    pub fn new(mission: Option<&'m Mission>, start: MateStart, now: Timestamp) -> Self {
        let Some(mission) = mission else {
            return Self::Captain;
        };
        if let Some(mate) = mission.live_mate() {
            return Self::Mate(mate);
        }
        let hands_off = match start {
            MateStart::InFlight => true,
            MateStart::NotTried => will_hand_off(mission, start, now),
            MateStart::FailedAt(_) => false,
        };
        if hands_off {
            Self::HandingOff
        } else {
            Self::WithCaptain
        }
    }

    /// The mission's own mate, when it shows one.
    pub const fn mate(self) -> Option<&'m MissionMate> {
        match self {
            Self::Mate(mate) => Some(mate),
            _ => None,
        }
    }

    /// The note in the mission's header.
    pub const fn note(self) -> Option<&'static str> {
        match self {
            Self::Captain | Self::Mate(_) => None,
            Self::HandingOff => Some(words::HANDING_OFF),
            Self::WithCaptain => Some(words::WITH_CAPTAIN),
        }
    }
}

/// Switching to a mission is worth telling the captain only while the captain has it.
pub fn captain_hears_switch(mission: &Mission, on: &Board) -> bool {
    on.captain.is_some() && mission.live_mate().is_none()
}

/// Someone the user can write to on the message board.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Recipient {
    /// What the picker shows.
    pub label: String,
    pub to: CrewMember,
    /// `None` for the captain.
    pub mission: Option<MissionId>,
    pub thread: ThreadId,
}

impl Recipient {
    /// What it receives when the user writes `body`.
    pub fn delivered(&self, body: &str) -> String {
        words::from_the_user(body, self.mission.is_none())
    }

    /// What the user sees when that couldn't be sent.
    pub fn couldnt_reach(&self, reason: &str) -> String {
        words::couldnt_reach(self.mission.map(|_| self.label.as_str()), reason)
    }

    /// The user's message as the board keeps it. `None` when there is nothing in it.
    pub fn message(&self, text: &str, id: MessageId, now: Timestamp) -> Option<CrewMessage> {
        let text = text::trimmed(text, CrewMessage::TEXT_LIMIT);
        (!text.is_empty()).then(|| CrewMessage {
            id,
            from: CrewMember::User,
            mission_id: self.mission,
            to: Some(self.to.clone()),
            text,
            created_at: now,
        })
    }
}

/// The captain, then each open mission's own mate, in board order.
pub fn recipients(board: &Board, missions: &[Mission]) -> Vec<Recipient> {
    let captain = board.captain.iter().map(|c| Recipient {
        label: words::CAPTAIN.to_owned(),
        to: CrewMember::Captain,
        mission: None,
        thread: c.thread.thread_id.clone(),
    });
    let mates = missions
        .iter()
        .filter(|m| m.phase.is_open())
        .filter_map(|m| {
            Some(Recipient {
                label: m.title.clone(),
                to: CrewMember::MissionMate(m.title.clone()),
                mission: Some(m.id),
                thread: m.live_mate()?.thread.thread_id.clone(),
            })
        });
    captain.chain(mates).collect()
}

/// Who a message is from or to, on its row. A row already tagged with the mission doesn't repeat its title.
pub fn short_name(who: Option<&CrewMember>, is_tagged: bool) -> String {
    match who {
        None => "everyone".to_owned(),
        Some(CrewMember::MissionMate(_)) if is_tagged => "mission mate".to_owned(),
        Some(who) => who.clone().into(),
    }
}
