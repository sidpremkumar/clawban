//! The user's notifications, the Dock badge, and what a click brings back.
//!
//! macOS takes notifications only from an app bundle, so one started from a terminal posts none.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use clawban_domain::board::link::DeepLink;
use clawban_engine::engine::Engine;
use clawban_engine::ports::{Notification, Notifier, PortError};
use rune_notify::Click;

use super::links;
use crate::shell::origin::{Tap, content};

const LINK: &str = "url";
const CARD: &str = "card";
const TITLE: &str = "title";

/// Posts what the engine says, naming the board it is about once the engine is there to ask.
#[derive(Default)]
pub struct MacNotifier {
    engine: Mutex<Option<Engine>>,
    /// The link of everything posted, by its id.
    links: Mutex<HashMap<String, DeepLink>>,
}

impl MacNotifier {
    pub fn asks(&self, engine: Engine) {
        *lock(&self.engine) = Some(engine);
    }

    /// Takes everything that opens `link` out of Notification Center: it has been seen to.
    pub fn clear_same(&self, link: DeepLink) {
        let mut ids = Vec::new();
        lock(&self.links).retain(|id, other| {
            let is_same = *other == link;
            if is_same {
                ids.push(id.clone());
            }
            !is_same
        });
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
            lock(&self.links).insert(notification.id.clone(), link);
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
        let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
        rune_notify::remove(&ids);
    }

    fn set_badge(&self, count: usize) {
        let count = u32::try_from(count).ok().filter(|count| *count > 0);
        // A badge that isn't shown is all that is lost.
        let _ = rune::taskbar::set_app_badge(count);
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
