//! What coordinators and the user are told, and when.
//!
//! [`Herald`] tells what happens to agents and pull requests, [`Triage`](inbox::Triage) brings the Inbox to captains
//! and to the user, and [`Nudges`](nudges::Nudges) reminds both of what has waited too long. Lines for coordinators go
//! into the [outbox](crate::outbox); what the user is told goes through the
//! [`Notifier`](crate::ports::Notifier).

mod badge;
mod cards;
pub mod inbox;
pub mod nudges;
pub mod origin;
mod pulls;
mod said;
#[cfg(test)]
mod tests;
mod watches;

pub use badge::Badge;
pub use cards::Herald;

use std::sync::{Arc, Mutex, PoisonError};

use clawban_domain::agent_runtime::{RuntimeKind, SendRequest};
use clawban_domain::board::{Board, BoardContext};
use clawban_domain::card::Card;
use clawban_domain::chat::fence::Fence;
use clawban_domain::coordinator::CoordinatorThread;
use clawban_domain::ids::{BoardId, CardId, ThreadId};
use clawban_domain::mission::model::Mission;
use clawban_domain::time::Timestamp;
use clawban_integrations::rex::redact::Redactor;

use crate::engine::Engine;
use crate::monitor::eyes::Eyes;
use crate::monitor::{Health, Reach};
use crate::outbound::{Acted, Answer, Outbound, OutboundError};
use crate::outbox::Mail;
use crate::ports::{Notification, Target};
use crate::query::{Seen, View};

/// What the user looks at right now, which only the window knows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OnShow {
    /// `None` while the app isn't in front.
    pub board: Option<BoardId>,
    /// The card that is open.
    pub card: Option<CardId>,
}

/// What everything that tells somebody something works with. Clones share it.
#[derive(Clone)]
pub struct Tools {
    pub engine: Engine,
    pub out: Outbound,
    pub mail: Arc<Mail>,
    pub eyes: Arc<dyn Eyes>,
    /// Keeps secrets out of notifications.
    pub redactor: Arc<Redactor>,
    pub health: Arc<Mutex<Health>>,
    pub on_show: Arc<Mutex<OnShow>>,
}

/// What became of a message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sent {
    Delivered,
    /// This is a dry run: it is on the list of what would have been sent.
    DryRun,
    /// It wasn't tried, since its thread can't take it now.
    NotNow(String),
    Failed(String),
}

impl Sent {
    fn of(answer: Acted<()>) -> Self {
        match answer {
            Ok(Answer::Done(())) => Self::Delivered,
            Ok(Answer::DryRun) => Self::DryRun,
            Err(OutboundError::Held(why)) => Self::NotNow(why.to_string()),
            Err(OutboundError::Busy(why)) => Self::NotNow(why),
            Err(why) => Self::Failed(why.to_string()),
        }
    }
}

impl Tools {
    pub fn new(engine: Engine, out: Outbound, mail: Arc<Mail>, eyes: Arc<dyn Eyes>) -> Self {
        Self {
            engine,
            out,
            mail,
            eyes,
            redactor: Arc::default(),
            health: Arc::default(),
            on_show: Arc::default(),
        }
    }

    /// Whether the user looks at a board.
    pub(crate) fn is_in_front(&self) -> bool {
        let on_show = self.on_show.lock();
        let on_show = *on_show.unwrap_or_else(PoisonError::into_inner);
        on_show.board.is_some()
    }

    /// Tells the user something that isn't about the app itself.
    pub(crate) fn notify(&self, id: String, title: &str, body: &str, target: Target) {
        self.post(Notification {
            id,
            title: title.to_owned(),
            body: body.to_owned(),
            target: Some(target),
            card: None,
            sound: true,
        });
    }

    /// Shows the user a notification, with the secrets taken out of its words.
    pub fn post(&self, notification: Notification) {
        let notification = Notification {
            title: self.redactor.redact(&notification.title),
            body: self.redactor.redact(&notification.body),
            ..notification
        };
        // The notifier says itself when it isn't allowed to show any.
        let _ = self.engine.ports().notifier.post(&notification);
    }

    /// Marks what others wrote in one message. Each message gets a fence of its own.
    pub fn fence(&self) -> Fence {
        let [a, b, c, d, e, f, g, h, ..] = self.engine.unique();
        Fence::random_from([a, b, c, d, e, f, g, h])
    }

    /// Whether T3 answered the last time it was asked.
    fn is_t3_up(&self) -> bool {
        let health = self.health.lock().unwrap_or_else(PoisonError::into_inner);
        !matches!(health.t3, Reach::Silent(_))
    }

    /// Why nothing can be sent to T3 now.
    fn t3_obstacle(&self) -> Option<&'static str> {
        if !self.is_t3_up() {
            return Some("T3 isn't reachable");
        }
        let has_leave = !self.out.is_live() || self.eyes.is_connected_to_t3();
        (!has_leave).then_some("Clawban isn't connected to T3 Code")
    }

    pub(crate) fn can_reach_t3(&self) -> bool {
        self.t3_obstacle().is_none()
    }

    /// Why nothing can be sent to a coordinator now. Rex says so itself when it is asked to send.
    pub(crate) fn obstacle(&self, to: &CoordinatorThread) -> Option<&'static str> {
        match to.effective_runtime() {
            RuntimeKind::T3 => self.t3_obstacle(),
            RuntimeKind::Rex => None,
        }
    }

    /// Sends a coordinator something Clawban has to say.
    pub(crate) fn send(&self, to: &CoordinatorThread, message: String) -> Sent {
        self.send_as(to, message, true)
    }

    /// Unless it is `automated`, it may reach a coordinator in Rex that is at work.
    pub(crate) fn send_as(&self, to: &CoordinatorThread, message: String, automated: bool) -> Sent {
        let request = SendRequest { message, automated };
        Sent::of(self.out.send_to_coordinator(to, &request))
    }

    /// Sends several messages at once, since most of a send is waiting. The answers are in the order of `messages`.
    pub(crate) fn send_all(&self, messages: &[(CoordinatorThread, String)]) -> Vec<Sent> {
        std::thread::scope(|scope| {
            let send = |(to, text): &(CoordinatorThread, String)| {
                let (to, text) = (to.clone(), text.clone());
                scope.spawn(move || self.send(&to, text))
            };
            let sends: Vec<_> = messages.iter().map(send).collect();
            // A send that panicked is a bug; its message is tried again.
            let broke = |_| Sent::Failed("Clawban couldn't send it.".to_owned());
            let sends = sends.into_iter();
            sends
                .map(|send| send.join().unwrap_or_else(broke))
                .collect()
        })
    }
}

/// Calls `run` with the card and its board, as the rules want them. `None` when either is gone.
fn on_board<T>(
    view: &View,
    card: CardId,
    now: Timestamp,
    run: impl FnOnce(&Card, BoardContext<'_>) -> T,
) -> Option<T> {
    let card = view.card(card)?;
    let board = view.board(card.board_id)?;
    let facts = view.facts(board, Seen::at(now));
    Some(run(card, board.with(&facts)))
}

/// Everybody who coordinates something on a board, the mates of finished missions too.
pub(crate) fn coordinators_on<'v>(
    board: &'v Board,
    missions: &'v [Mission],
) -> impl Iterator<Item = &'v CoordinatorThread> {
    let captain = board.captain.iter().map(|c| &c.thread);
    let minion = board.minion.iter().map(|m| &m.thread);
    let mates = missions
        .iter()
        .flat_map(|m| m.mate.iter().map(|mate| &mate.thread));
    captain.chain(minion).chain(mates)
}

/// The coordinator in a thread, on whatever board.
pub(crate) fn coordinator_in<'v>(
    view: &'v View,
    thread: &ThreadId,
) -> Option<&'v CoordinatorThread> {
    let boards = view.workspace().boards.iter();
    let mut everybody = boards.flat_map(|b| coordinators_on(b, view.missions_on(b.id)));
    everybody.find(|coordinator| coordinator.thread_id == *thread)
}

/// Whether a coordinator watches a pull request itself. It hears of it from its watch then, and not twice.
fn watches(view: &View, thread: &ThreadId, url: &str) -> bool {
    let boards = view.workspace().boards.iter();
    let mut watches = boards.flat_map(|board| &board.watched_prs);
    watches.any(|watch| watch.url == url && watch.thread_id == *thread)
}
