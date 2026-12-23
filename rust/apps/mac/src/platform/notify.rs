//! The user's notifications, the Dock badge, and what a click brings back.
//!
//! macOS takes notifications only from an app bundle, so one started from a terminal posts none.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use clawban_domain::board::link::DeepLink;
use clawban_engine::engine::Engine;
use clawban_engine::ports::{Notification, Notifier, PortError};
use clawban_engine::query::View;
use rune_notify::Click;

use super::links;
use super::main_thread::on_main;
use crate::shell::origin::{Tap, content};

const LINK: &str = "url";
const CARD: &str = "card";
const TITLE: &str = "title";

/// Posts what the engine says, naming the board it is about once the engine is there to ask.
pub struct MacNotifier {
    engine: Mutex<Option<Engine>>,
    links: Mutex<Links>,
    /// Runs a job on the main thread, in the order they come.
    on_main: fn(Job),
}

type Job = Box<dyn FnOnce() + Send>;

impl Default for MacNotifier {
    fn default() -> Self {
        Self {
            engine: Mutex::default(),
            links: Mutex::default(),
            on_main,
        }
    }
}

/// What the notifications that were posted open, by their id.
#[derive(Default)]
struct Links(HashMap<String, DeepLink>);

impl Links {
    /// Adds one, and lets go of those that lead to something that is gone.
    fn add(&mut self, id: &str, link: DeepLink, view: Option<&View>) {
        if let Some(view) = view {
            self.0.retain(|_, link| view.has_link(*link));
        }
        self.0.insert(id.to_owned(), link);
    }

    /// Takes out those that open `link`.
    fn take(&mut self, link: DeepLink) -> Vec<String> {
        let same = self.0.extract_if(|_, other| *other == link);
        same.map(|(id, _)| id).collect()
    }

    fn remove(&mut self, ids: &[String]) {
        for id in ids {
            self.0.remove(id);
        }
    }
}

impl MacNotifier {
    pub fn asks(&self, engine: Engine) {
        *lock(&self.engine) = Some(engine);
    }

    /// Takes everything that opens `link` out of Notification Center: it has been seen to.
    pub fn clear_same(&self, link: DeepLink) {
        let ids = lock(&self.links).take(link);
        self.clear(&ids);
    }
}

fn lock<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    value.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Notifier for MacNotifier {
    fn post(&self, notification: &Notification) -> Result<(), PortError> {
        let engine = lock(&self.engine).clone();
        let view = engine.map(|engine| engine.view());
        let content = content(notification, view.as_deref());
        let mut note = rune_notify::Notification::new(&notification.id, &notification.title)
            .body(content.body)
            .info(TITLE, &notification.title)
            .sound(notification.sound);
        if let Some(group) = content.group {
            note = note.group(group);
        }
        if let Some(link) = content.link {
            note = note.info(LINK, link.to_string());
            lock(&self.links).add(&notification.id, link, view.as_deref());
        }
        if let Some(card) = notification.card {
            note = note.info(CARD, card.to_string());
        }
        let is_posted = rune_notify::post(&note);
        is_posted.then_some(()).ok_or_else(|| {
            PortError("macOS takes notifications only from an app in a bundle".to_owned())
        })
    }

    fn clear(&self, ids: &[String]) {
        lock(&self.links).remove(ids);
        let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
        rune_notify::remove(&ids);
    }

    fn set_badge(&self, count: usize) {
        let count = u32::try_from(count).ok().filter(|count| *count > 0);
        // The agents are looked at on a thread of their own, and macOS takes a badge only from the main one.
        (self.on_main)(Box::new(move || {
            if let Err(why) = rune::taskbar::set_app_badge(count) {
                eprintln!("can't show the number on the Dock icon: {why}");
            }
        }));
    }
}

/// Asks for permission the first time, so the first notification isn't lost to the question.
pub fn ask_permission() {
    if rune_notify::available() {
        rune_notify::request_permission(|_| {});
    }
}

/// Calls `land` with each notification of ours that is clicked, on any thread. Call it before the app runs, or the click
/// that launched it is missed.
pub fn on_click(land: impl Fn(Tap) + Send + Sync + 'static) {
    rune_notify::on_click(move |click| land(tap(&click)));
}

fn tap(click: &Click) -> Tap {
    Tap {
        title: click.get(TITLE).unwrap_or_default().to_owned(),
        link: click.get(LINK).and_then(links::parse),
        card: click.get(CARD).and_then(|id| id.parse().ok()),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::thread;

    use clawban_engine::command::{BoardCommand, CardCommand};

    use super::*;
    use crate::testing::demo_engine;

    #[test]
    fn the_badge_is_set_on_the_main_thread_wherever_it_changed() {
        static HANDED_OVER: AtomicUsize = AtomicUsize::new(0);
        let notifier = MacNotifier {
            on_main: |_| {
                HANDED_OVER.fetch_add(1, Ordering::Relaxed);
            },
            ..MacNotifier::default()
        };
        thread::scope(|scope| scope.spawn(|| notifier.set_badge(2)).join()).unwrap();
        notifier.set_badge(0);
        assert_eq!(HANDED_OVER.load(Ordering::Relaxed), 2);
    }

    #[test]
    fn the_link_of_a_notification_goes_with_it_and_with_what_it_leads_to() {
        let demo = demo_engine();
        let board = demo.board("Trailhead");
        let view = demo.engine.view();
        // One that syncs stays until its issue is archived.
        let local = view.cards_on(board).filter(|card| card.linear.is_none());
        let [a, b, ..] = local.map(|card| card.id).collect::<Vec<_>>()[..] else {
            panic!("the board has cards that don't sync");
        };
        let (card, inbox) = (DeepLink::Card(a), DeepLink::Inbox(board));
        let mut links = Links::default();
        for (id, link) in [
            ("1", card),
            ("2", card),
            ("3", DeepLink::AgentChat(b)),
            ("4", inbox),
        ] {
            links.add(id, link, Some(&view));
        }
        links.remove(&["2".to_owned()]);
        assert_eq!(links.take(card), ["1"]);
        assert_eq!(links.0.len(), 2);

        demo.engine.apply(CardCommand::Delete(b)).unwrap();
        links.add("5", inbox, Some(&demo.engine.view()));
        assert!(!links.0.contains_key("3"), "its card is gone");
        demo.engine.apply(BoardCommand::Delete(board)).unwrap();
        let other = DeepLink::Board(demo.board("Chores"));
        links.add("6", other, Some(&demo.engine.view()));
        assert_eq!(
            links.0.into_iter().collect::<Vec<_>>(),
            [("6".to_owned(), other)]
        );
    }
}
