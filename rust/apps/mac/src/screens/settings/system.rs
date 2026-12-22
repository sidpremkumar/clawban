//! System: updates, the tour, and what helps to find out why something is slow or broken.

use clawban_engine::engine::Engine;
use clawban_kit::theme::Theme;
use clawban_kit::tokens::TypeRole;
use clawban_kit::ui::{Button, ErrorState, mono_badge, rule};
use clawban_store::settings::AppSettings;
use rune::{El, Tx, el};

use super::catalog::Section;
use super::group::change;
use super::outside::Refused;
use super::{Shown, buttons, card, form, in_card, look_up, state};
use crate::shell::command::Command;
use crate::shell::state::AppState;
use crate::update::{Track, Updates};

const LOCAL_BUILD: &str =
    "This is a local build, so it doesn't update itself. Releases published from GitHub do.";

/// The updater as the section shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Updater {
    pub is_automatic: bool,
    pub installs_by_itself: bool,
    pub is_beta: bool,
    /// What it does now, in its own words.
    pub line: String,
}

impl Updater {
    fn of(updates: &Updates) -> Self {
        Self {
            is_automatic: updates.checks_by_itself(),
            installs_by_itself: updates.installs_by_itself(),
            is_beta: updates.track() == Track::Beta,
            line: updates.line(),
        }
    }

    /// The version that is ready to install.
    fn waiting(&self) -> Option<&str> {
        self.line.strip_prefix("Update ready: ")
    }
}

#[derive(Default)]
pub(super) struct System {
    /// For scenes and tests, whose builds have no updater.
    pub updater: Option<Updater>,
    refused: Option<Refused>,
    /// What is wrong with Clawban's own files.
    pub troubles: Vec<String>,
}

pub(super) fn load(app: &mut AppState, tx: &mut Tx) {
    let Some(desk) = app.engine().and_then(Engine::services) else {
        return;
    };
    look_up(
        app,
        tx,
        move || desk.troubles(),
        |app, troubles, _| {
            state(app).system.troubles = troubles;
        },
    );
}

/// Changes something about the updates, which only a live app does.
fn update(app: &mut AppState, would_have: &str, tx: &mut Tx, act: fn(&mut AppState, &mut Tx)) {
    let is_live = app.is_live();
    state(app).system.refused = (!is_live).then(|| Refused::dry_run(would_have));
    if is_live {
        act(app, tx);
    }
}

pub(super) fn updates(shown: &Shown<'_>) -> El {
    let (theme, p) = (shown.theme, &shown.theme.p);
    let system = &shown.state.system;
    let version = match &shown.app.build.identity {
        Ok(identity) => format!("{} ({})", identity.version, identity.build),
        Err(_) => "Unknown".to_owned(),
    };
    let mut rows = vec![form::labelled(
        theme,
        "Version",
        mono_badge(theme, version, None),
    )];
    let Some(updater) = updater(shown) else {
        rows.push(form::note(theme, LOCAL_BUILD));
        return card(shown, Section::Updates, None, rows);
    };
    rows.push(rule(theme));
    rows.push(automatic(theme, &updater));
    rows.push(installs(theme, &updater));
    rows.push(beta(theme, "Beta updates", &updater));
    rows.push(form::note(
        theme,
        if updater.is_beta {
            "You get every build as soon as it's merged. Turning this off keeps this build until a release passes it."
        } else {
            "You get releases. Turn on to get every build as soon as it's merged, before it's released."
        },
    ));
    let check = Button::secondary("Check for Updates…")
        .key("check-updates")
        .on_press(|app: &mut AppState, tx| {
            update(app, "look for an update", tx, |app, tx| {
                app.run(Command::CheckForUpdates, tx);
            });
        });
    let restart = updater.waiting().map(|version| {
        let ready = format!("Clawban {version} ready");
        let restart = Button::primary("Restart to Update")
            .key("install-update")
            .on_press(|app: &mut AppState, tx| {
                update(app, "restart into the update", tx, |app, tx| {
                    app.run(Command::InstallUpdate, tx);
                });
            });
        [
            el().grow(1.0),
            theme.text(ready, TypeRole::Meta, p.green),
            restart.build(theme),
        ]
    });
    let restart = restart.into_iter().flatten();
    rows.push(buttons(std::iter::once(check.build(theme)).chain(restart)));
    let line = match updater.waiting() {
        Some(_) if updater.installs_by_itself => {
            "It installs by itself after 10 minutes without keyboard or mouse input, or when you quit."
        }
        Some(_) => "It waits until you restart.",
        None => &updater.line,
    };
    rows.push(form::note(theme, line).key("update-status").role("status"));
    rows.extend(
        (system.refused.as_ref()).map(|why| form::refusal(theme, why).key("updates-refused")),
    );
    card(shown, Section::Updates, None, rows)
}

fn updater(shown: &Shown<'_>) -> Option<Updater> {
    let real = shown.app.build.updates.as_ref().ok().map(Updater::of);
    shown.state.system.updater.clone().or(real)
}

fn automatic(theme: &Theme, updater: &Updater) -> El {
    let (key, label) = ("automatic-updates", "Check for updates automatically");
    form::toggle(theme, key, label, updater.is_automatic, |app, tx| {
        let would_have = "change whether Clawban looks for updates";
        update(app, would_have, tx, |app, _| {
            if let Ok(updates) = &mut app.build.updates {
                updates.check_by_itself(!updates.checks_by_itself());
            }
        });
    })
}

fn installs(theme: &Theme, updater: &Updater) -> El {
    let (key, label) = ("install-automatically", "Install updates automatically");
    form::toggle(theme, key, label, updater.installs_by_itself, |app, tx| {
        let would_have = "change whether updates install by themselves";
        update(app, would_have, tx, |app, _| {
            if let Ok(updates) = &mut app.build.updates {
                updates.install_by_itself(!updates.installs_by_itself());
            }
        });
    })
}

fn beta(theme: &Theme, label: &str, updater: &Updater) -> El {
    form::toggle(theme, "beta-updates", label, updater.is_beta, |app, tx| {
        update(app, "change which updates Clawban gets", tx, |app, tx| {
            app.run(Command::SwitchUpdateTrack, tx);
        });
    })
}

/// What the tour shows of the updates.
pub(super) fn setup(shown: &Shown<'_>) -> Vec<El> {
    let theme = shown.theme;
    let Some(updater) = updater(shown) else {
        return vec![form::note(theme, LOCAL_BUILD)];
    };
    let mut rows = vec![
        automatic(theme, &updater),
        beta(theme, "Join the beta (every merged build)", &updater),
        form::note(
            theme,
            "You can change either one later in Settings → Updates.",
        ),
    ];
    let refused = shown.state.system.refused.as_ref();
    rows.extend(refused.map(|why| form::refusal(theme, why).key("updates-refused")));
    rows
}

pub(super) fn getting_started(shown: &Shown<'_>) -> El {
    let show = Button::secondary("Show Getting Started…")
        .key("show-tour")
        .on_press(|app: &mut AppState, tx| app.run(Command::GettingStarted, tx));
    let footer = "The tour explains boards, the captain, the minion and missions. It only opens by itself the first time.";
    let rows = [buttons([show.build(shown.theme)])];
    card(shown, Section::GettingStarted, Some(footer), rows)
}

pub(super) fn diagnostics(shown: &Shown<'_>) -> El {
    let theme = shown.theme;
    let mut rows = vec![form::toggle(
        theme,
        "perf-timings",
        "Log performance timings",
        shown.settings.app.perf_timings,
        |app, tx| {
            change(app, tx, |g: &mut AppSettings| {
                g.perf_timings = !g.perf_timings
            })
        },
    )];
    if !shown.state.system.troubles.is_empty() {
        let again = Button::secondary("Check Again")
            .key("check-files")
            .on_press(load);
        rows.push(rule(theme));
        let troubles = &shown.state.system.troubles;
        let state = ErrorState::new("Some of Clawban's files need you")
            .reason(troubles.join("\n"))
            .retry(again)
            .build(theme);
        rows.push(in_card(theme, state, troubles.len()).key("file-troubles"));
    }
    let footer = "Times board switches and the captain panel. Written to logs/perf.log in Clawban's data folder: \
                  timings and card counts only, no card text.";
    card(shown, Section::Diagnostics, Some(footer), rows)
}
