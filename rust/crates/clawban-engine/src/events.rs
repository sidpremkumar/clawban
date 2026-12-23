//! What the engine tells its subscribers: which part of the workspace changed, and what is left to do outside it.

use std::fmt;
use std::sync::mpsc::{self, Receiver};
use std::sync::{Mutex, PoisonError};

use clawban_domain::board::column::ColumnRole;
use clawban_domain::ids::{BoardId, CardId, LinearIssueId, MissionId};
use clawban_domain::mission::step::Effect;

/// A part of the state that is no longer what it was. Coarse on purpose: read the part again.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Change {
    /// The list of boards or sections, or their order.
    BoardsChanged,
    /// A board's own fields: its name, columns, coordinators, canvases, settings.
    BoardChanged(BoardId),
    /// Which cards a board has, or where they are.
    CardsChanged(BoardId),
    /// What a card says, or how its agent is doing.
    CardChanged(CardId),
    InboxChanged(BoardId),
    MissionsChanged(BoardId),
    SettingsChanged,
    /// How a board's captain panel is left, but for its width.
    PanelChanged(BoardId),
    /// The width of a board's captain panel. Told apart, because a drag changes it many times a second.
    PanelResized(BoardId),
    /// Other remembered view state: zoom, folded sections, dismissed hints.
    ViewStateChanged,
    /// A canvas's page of this board has been read, or couldn't be: ask for it again.
    PageRead(BoardId),
    /// GitHub says something new about a pull request of one of this board's cards.
    PullsChanged(BoardId),
    /// Whether T3, Rex or GitHub answers: [`Monitor::health`](crate::monitor::Monitor::health).
    HealthChanged,
    /// Clawban connected to T3 Code, or was disconnected: [`Tokens::t3_token`](crate::tokens::Tokens::t3_token).
    T3ConnectionChanged,
    /// T3 Code's theme: [`Follower::theme`](crate::theme::Follower::theme).
    ThemeChanged,
    /// Linear is being synced, or no longer: [`Syncer::is_syncing`](crate::sync::Syncer::is_syncing).
    SyncChanged,
    /// How full the coordinators' sessions are: [`Gauge::health`](crate::recycle::gauge::Gauge::health).
    ContextChanged,
    /// Which Linear projects could use a captain: [`Suggestions::shown`](crate::sync::suggest::Suggestions::shown).
    SuggestionsChanged,
    /// Which of this board's agents are being started: [`Monitor::starting`](crate::monitor::Monitor::starting).
    StartingChanged(BoardId),
}

/// Something to do outside the workspace because of a change. One service does each kind; the screens can ignore them.
#[derive(Clone, Debug, PartialEq)]
pub enum Errand {
    /// The board has something Linear doesn't: sync it soon.
    PushToLinear(BoardId),
    /// A card on a personal board that refers to an issue changed column: Linear's issue follows.
    MoveReferencedIssue {
        issue: LinearIssueId,
        role: ColumnRole,
        column: String,
    },
    /// The user took the card from its coordinators, or gave it back: drop what is queued about it, and log the
    /// switch.
    HandsOff {
        card: CardId,
        on: bool,
        /// How many pull request watches went.
        watches: usize,
    },
    /// A line for `moves.log`.
    LogMove(String),
    /// Send this to the board's captain.
    TellCaptain { board: BoardId, text: String },
    /// Hand the mission to a mate of its own. If that fails, the captain keeps it and gets `otherwise`.
    HandOffMission {
        board: BoardId,
        mission: MissionId,
        otherwise: Option<String>,
    },
    /// What a mission step left to do. Its own changes to the workspace are done already.
    Mission {
        board: BoardId,
        mission: MissionId,
        effect: Box<Effect>,
    },
}

/// One thing a subscriber is told.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Change(Change),
    Errand(Errand),
}

/// Hears every event, and says whether it still wants to.
type Listener = Box<dyn Fn(&Event) -> bool + Send>;

/// Sends events to everyone who listens.
#[derive(Default)]
pub(crate) struct Hub {
    listeners: Mutex<Vec<Listener>>,
}

impl fmt::Debug for Hub {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Hub")
    }
}

impl Hub {
    pub(crate) fn subscribe(&self) -> Receiver<Event> {
        let (sender, receiver) = mpsc::channel();
        self.listen(move |event| sender.send(event.clone()).is_ok());
        receiver
    }

    /// Calls `listener` with every event, on the thread that made the change, until it returns false. It has to be
    /// quick, and can't give commands.
    pub(crate) fn listen(&self, listener: impl Fn(&Event) -> bool + Send + 'static) {
        let mut listeners = self
            .listeners
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        listeners.push(Box::new(listener));
    }

    /// Tells everyone still listening; the others are forgotten.
    pub(crate) fn publish(&self, changes: &[Change], errands: &[Errand]) {
        let mut listeners = self
            .listeners
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        listeners.retain(|listener| {
            let changes = changes.iter().map(|c| Event::Change(*c));
            let mut events = changes.chain(errands.iter().cloned().map(Event::Errand));
            events.all(|event| listener(&event))
        });
    }
}
