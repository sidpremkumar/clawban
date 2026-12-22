//! The card over a pull request's link in a chat: when it opens and closes, and where it is.

use clawban_domain::pr::PullRequestRef;
use clawban_kit::theme::Theme;
use rune::{Align, El, Side, Tx};

use super::subject::Subject;
use crate::screens::prs::hover;
use crate::shell::state::AppState;

/// How long the pointer rests on a link before its card opens, in seconds; and on another while a card is up.
const OPENS: f64 = 0.45;
const SWITCHES: f64 = 0.15;
/// How long a card stays once the pointer left, so that it can cross the gap to the card.
const CLOSES: f64 = 0.18;

/// A link under the pointer, and the box of the line it is on, in the window.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub url: String,
    pub rect: [f32; 4],
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum PullCard {
    #[default]
    Closed,
    /// The pointer rests on a link, and its card opens at `at`.
    Waiting { place: Place, at: f64 },
    Open {
        place: Place,
        /// The pointer is on the card itself.
        is_on_card: bool,
        next: Next,
    },
}

/// What becomes of a card that is open, at which time.
#[derive(Clone, Debug, PartialEq)]
pub enum Next {
    Stay,
    Switch(Place, f64),
    Close(f64),
}

#[derive(Clone, Debug)]
pub enum Event {
    /// The pointer went to a link, or off all of them.
    Link(Option<Place>),
    /// The pointer came to the card, or left it.
    Card(bool),
    Time,
}

/// What `event`, at `now`, makes of the card.
pub fn step(card: PullCard, event: Event, now: f64) -> PullCard {
    use PullCard::{Closed, Open, Waiting};
    match (card, event) {
        (Closed | Waiting { .. }, Event::Link(Some(place))) => Waiting {
            place,
            at: now + OPENS,
        },
        (Closed | Waiting { .. }, Event::Link(None)) => Closed,
        (Open { place, .. }, Event::Link(Some(to))) => Open {
            next: if to.url == place.url {
                Next::Stay
            } else {
                Next::Switch(to, now + SWITCHES)
            },
            place,
            is_on_card: false,
        },
        // The link is told of the pointer leaving it after the card was told of it coming, or before.
        (
            Open {
                place,
                is_on_card: false,
                ..
            },
            Event::Link(None),
        )
        | (
            Open {
                place,
                is_on_card: true,
                ..
            },
            Event::Card(false),
        ) => Open {
            place,
            is_on_card: false,
            next: Next::Close(now + CLOSES),
        },
        (Open { place, .. }, Event::Card(true)) => Open {
            place,
            is_on_card: true,
            next: Next::Stay,
        },
        (Waiting { place, at }, Event::Time) if at <= now => Open {
            place,
            is_on_card: false,
            next: Next::Stay,
        },
        (
            Open {
                next: Next::Switch(place, at),
                ..
            },
            Event::Time,
        ) if at <= now => Open {
            place,
            is_on_card: false,
            next: Next::Stay,
        },
        (
            Open {
                next: Next::Close(at),
                ..
            },
            Event::Time,
        ) if at <= now => Closed,
        (card, _) => card,
    }
}

impl PullCard {
    /// Where the card that is up belongs.
    pub const fn shown(&self) -> Option<&Place> {
        match self {
            Self::Open { place, .. } => Some(place),
            Self::Closed | Self::Waiting { .. } => None,
        }
    }

    /// When time alone changes it.
    const fn due(&self) -> Option<f64> {
        match self {
            Self::Waiting { at, .. }
            | Self::Open {
                next: Next::Switch(_, at) | Next::Close(at),
                ..
            } => Some(*at),
            Self::Closed
            | Self::Open {
                next: Next::Stay, ..
            } => None,
        }
    }

    pub fn hear(&mut self, event: Event, tx: &mut Tx) {
        *self = step(std::mem::take(self), event, tx.clock());
        self.arm(tx);
    }

    /// Opens or closes it when it is time. True if what is on show changed.
    pub fn poll(&mut self, now: f64) -> bool {
        let is_due = self.due().is_some_and(|at| at <= now);
        if is_due {
            *self = step(std::mem::take(self), Event::Time, now);
        }
        is_due
    }

    /// Has Rune call the app's `poll` when something is due. Do this after each poll.
    pub fn arm(&self, tx: &mut Tx) {
        if let Some(at) = self.due() {
            tx.wake_at(at);
        }
    }
}

impl AppState {
    /// The pointer went to a link of a chat, or off it. Only a pull request the chat knows has a card.
    pub(super) fn point_at_link(&mut self, at: Option<(&str, [f32; 4])>, tx: &mut Tx) {
        let chats = self.chats_mut();
        let place = at.filter(|(url, _)| chats.pictures.knows(url));
        let place = place.map(|(url, rect)| Place {
            url: url.to_owned(),
            rect,
        });
        chats.pull_card.hear(Event::Link(place), tx);
    }

    /// The pull request of a board on show at this address, as its card names it.
    fn linked_pull(&self, url: &str) -> Option<PullRequestRef> {
        let view = self.view()?;
        let mut agents = view.all_cards().iter().filter_map(|c| c.agent.as_ref());
        agents.find_map(|agent| {
            let mut pulls = agent.pull_requests.iter();
            pulls
                .find(|pr| super::pictures::address(&pr.url) == super::pictures::address(url))
                .cloned()
        })
    }
}

/// The card, if one is up. Of the chats on show only one draws it: it has its place in the window, not in the chat.
pub fn view(app: &AppState, theme: &Theme, chat: &Subject) -> Option<El> {
    let chats = app.chats()?;
    let place = chats.pull_card.shown()?;
    if !chats.is_first(chat.thread()) {
        return None;
    }
    let pr = app.linked_pull(&place.url)?;
    let details = app.known_pulls().iter().find(|known| known.url == pr.url);
    let card = hover::face(app, theme, &pr, details)
        .key("chat-pull-card")
        .on_hover_change(|app: &mut AppState, is_on: bool, tx: &mut Tx| {
            app.chats_mut().pull_card.hear(Event::Card(is_on), tx);
        })
        .anchored_rect(place.rect, Side::Bottom, Align::Start, 4.0)
        .raise();
    Some(card)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(url: &str) -> Place {
        Place {
            url: url.to_owned(),
            rect: [0.0, 0.0, 40.0, 16.0],
        }
    }

    fn on(url: &str) -> Event {
        Event::Link(Some(place(url)))
    }

    /// Goes through events at their times, in milliseconds, and says whose card is up then.
    fn after(events: Vec<(i32, Event)>, then: i32) -> Option<String> {
        let mut card = PullCard::default();
        let time = |ms: i32| f64::from(ms) / 1000.0;
        for (at, event) in events {
            card.poll(time(at));
            card = step(card, event, time(at));
        }
        card.poll(time(then));
        card.shown().map(|place| place.url.clone())
    }

    #[test]
    fn it_opens_once_the_pointer_rested_on_a_link() {
        assert_eq!(after(vec![(0, on("a"))], 449), None);
        assert_eq!(after(vec![(0, on("a"))], 450).as_deref(), Some("a"));
        let passing = vec![(0, on("a")), (400, Event::Link(None))];
        assert_eq!(after(passing, 2000), None);
        let two = || vec![(0, on("a")), (400, on("b"))];
        assert_eq!(after(two(), 800), None, "each link has its own wait");
        assert_eq!(after(two(), 851).as_deref(), Some("b"));
    }

    #[test]
    fn another_links_card_opens_sooner() {
        let events = || vec![(0, on("a")), (500, Event::Link(None)), (510, on("b"))];
        assert_eq!(after(events(), 659).as_deref(), Some("a"));
        assert_eq!(after(events(), 660).as_deref(), Some("b"));
    }

    #[test]
    fn it_closes_a_moment_after_the_pointer_left() {
        let left = || vec![(0, on("a")), (500, Event::Link(None))];
        assert_eq!(after(left(), 679).as_deref(), Some("a"));
        assert_eq!(after(left(), 680), None);
        let mut back = left();
        back.push((600, on("a")));
        assert_eq!(after(back, 5000).as_deref(), Some("a"));
    }

    #[test]
    fn it_stays_while_the_pointer_is_on_it() {
        let onto = |mut events: Vec<(i32, Event)>| {
            events.insert(0, (0, on("a")));
            events
        };
        let after_link = onto(vec![(500, Event::Link(None)), (600, Event::Card(true))]);
        let before_link = onto(vec![(500, Event::Card(true)), (500, Event::Link(None))]);
        for events in [after_link, before_link] {
            assert_eq!(after(events.clone(), 5000).as_deref(), Some("a"));
            let mut left = events.clone();
            left.push((5000, Event::Card(false)));
            assert_eq!(after(left.clone(), 5179).as_deref(), Some("a"));
            assert_eq!(after(left, 5180), None);
            // Back on the link, whichever is told first.
            for order in [[Event::Card(false), on("a")], [on("a"), Event::Card(false)]] {
                let mut back = events.clone();
                back.extend(order.map(|event| (5000, event)));
                assert_eq!(after(back, 9000).as_deref(), Some("a"));
            }
        }
    }
}
