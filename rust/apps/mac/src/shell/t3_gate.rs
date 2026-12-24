//! What the window shows while T3 Code is closed: agents run in it, so the user is asked to open it before they go on.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use clawban_domain::agent_runtime::RuntimeKind;
use clawban_engine::ports::Openable;
use clawban_integrations::http::UreqClient;
use clawban_integrations::process::SystemRunner;
use clawban_integrations::t3::paths::T3Paths;
use clawban_integrations::t3::server;
use clawban_kit::theme::Theme;
use clawban_kit::ui::icons;
use clawban_kit::ui::{Button, EmptyState};
use rune::{El, col};

use super::open::T3_APP;
use super::state::AppState;
use crate::repeat::repeat;

/// How often to look for T3 Code, so the screen goes soon after it starts.
const LOOK_EVERY: Duration = Duration::from_secs(3);

/// What a look at this Mac found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum T3Presence {
    NotInstalled,
    Running,
    Closed,
}

/// Where the question stands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum T3Gate {
    /// Not looked yet.
    #[default]
    Unknown,
    /// T3 Code runs, or there is none to open.
    Clear,
    /// It was running and one look missed it, which a restart does too.
    Missed,
    /// The user is asked to open it.
    Waiting,
    /// The user went on without it. Asked again only after it has run.
    Passed,
}

impl T3Gate {
    pub const fn found(self, presence: T3Presence) -> Self {
        match (presence, self) {
            (T3Presence::NotInstalled | T3Presence::Running, _) => Self::Clear,
            (T3Presence::Closed, Self::Clear) => Self::Missed,
            (T3Presence::Closed, Self::Passed) => Self::Passed,
            (T3Presence::Closed, _) => Self::Waiting,
        }
    }

    pub const fn passed(self) -> Self {
        match self {
            Self::Waiting => Self::Passed,
            other => other,
        }
    }
}

/// Keeps the window from being drawn again for every look that found nothing new.
#[derive(Default)]
struct News {
    last: Option<T3Presence>,
    told_again: bool,
}

impl News {
    /// A change is told twice: the second time confirms that it is closed.
    fn is_news(&mut self, found: T3Presence) -> bool {
        if self.last != Some(found) {
            self.last = Some(found);
            self.told_again = false;
            return true;
        }
        !std::mem::replace(&mut self.told_again, true)
    }
}

/// Looks on this Mac.
pub fn look() -> T3Presence {
    let runner = SystemRunner::new();
    let paths = T3Paths::of_user(runner.home());
    if !paths.launcher().exists() {
        T3Presence::NotInstalled
    } else if server::answers(&paths, &UreqClient::new()) {
        T3Presence::Running
    } else {
        T3Presence::Closed
    }
}

/// Whether anything here runs in T3 Code: a board's agents do, or Rex isn't there to run new ones.
fn needs_t3(app: &AppState) -> bool {
    !app.settings().rex.enabled
        || app.view().is_some_and(|view| {
            let boards = view.boards();
            boards
                .iter()
                .any(|board| board.effective_runtime() == RuntimeKind::T3)
        })
}

/// Whether the screen is on show.
pub fn is_up(app: &AppState) -> bool {
    app.t3_gate == T3Gate::Waiting && app.engine().is_some() && needs_t3(app)
}

/// Over the whole window, until T3 Code runs or the user goes on without it.
pub fn view(app: &AppState, theme: &Theme) -> Option<El> {
    if !is_up(app) {
        return None;
    }
    let open = Button::primary("Open T3 Code")
        .key("open-t3")
        .on_press(|app: &mut AppState, tx| {
            let t3 = Openable::App {
                bundle_id: T3_APP.to_owned(),
                url: None,
            };
            app.open_on_mac(&t3, tx);
        });
    let go_on = Button::secondary("Continue Anyway")
        .key("continue-without-t3")
        .on_press(|app: &mut AppState, _| app.t3_gate = app.t3_gate.passed());
    let words = EmptyState::new(&icons::TERMINAL, "Open T3 Code first")
        .body(
            "Your agents run in T3 Code, and it isn't running. Clawban can't start or follow them until it is. This \
             screen goes away by itself once T3 Code is open.",
        )
        .action(open)
        .action(go_on)
        .build(theme);
    Some(
        col()
            .key("t3-closed")
            .role("dialog")
            .label("Open T3 Code first")
            .absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .fill(theme.p.canvas.color())
            .modal(false, |app: &mut AppState| {
                app.t3_gate = app.t3_gate.passed();
            })
            .child(words),
    )
}

impl AppState {
    /// Looks for T3 Code now and every few seconds from here on. The demo has no T3 to open.
    pub fn watch_t3(&self) {
        let Some(handle) = self.handle.clone() else {
            return;
        };
        if self.place.is_demo() {
            return;
        }
        let look = self.outside.t3;
        let news = Arc::new(Mutex::new(News::default()));
        let tell = move || {
            let found = look();
            let is_news = news
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .is_news(found);
            if is_news {
                handle.update(move |app, _| app.t3_gate = app.t3_gate.found(found));
            }
        };
        let tell = Arc::new(tell);
        let first = Arc::clone(&tell);
        if let Err(why) = (self.background)(Box::new(move || first())) {
            eprintln!("can't look for T3 Code: {why}");
        }
        let again = repeat(&self.care(), "looking for T3 Code", LOOK_EVERY, move || {
            tell()
        });
        if let Err(why) = again {
            eprintln!("can't keep looking for T3 Code: {why}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use T3Presence::{Closed, NotInstalled, Running};

    fn after(looks: &[T3Presence]) -> T3Gate {
        looks
            .iter()
            .fold(T3Gate::default(), |gate, found| gate.found(*found))
    }

    #[test]
    fn a_start_without_t3_code_asks_for_it_at_once() {
        assert_eq!(after(&[Closed]), T3Gate::Waiting);
        assert_eq!(after(&[NotInstalled]), T3Gate::Clear);
    }

    #[test]
    fn one_missed_look_is_no_closed_app() {
        assert_eq!(after(&[Running, Closed]), T3Gate::Missed);
        assert_eq!(after(&[Running, Closed, Running]), T3Gate::Clear);
        assert_eq!(after(&[Running, Closed, Closed]), T3Gate::Waiting);
    }

    #[test]
    fn who_went_on_is_asked_again_only_after_it_ran() {
        let passed = after(&[Closed]).passed();
        assert_eq!(passed.found(Closed), T3Gate::Passed);
        let ran = passed.found(Running);
        assert_eq!(ran.found(Closed).found(Closed), T3Gate::Waiting);
    }

    #[test]
    fn a_change_is_told_twice_and_then_no_more() {
        let mut news = News::default();
        let told = [Running, Running, Running, Closed, Closed, Closed].map(|p| news.is_news(p));
        assert_eq!(told, [true, true, false, true, true, false]);
    }
}
