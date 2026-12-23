//! Getting Started: ten steps with a moving picture over each. `steps` has the words, `scenes` and `mock` the pictures, and
//! the setup steps are the Settings window's own controls. `rust/scripts/render-tour-video.sh` films this view.

mod mock;
mod scenes;
mod steps;
#[cfg(test)]
mod tests;

use std::cell::Cell;

use clawban_integrations::http::status::Service;
use clawban_kit::theme::Theme;
use clawban_kit::tokens::{SEMIBOLD, TypeRole};
use clawban_kit::ui::{Button, rule};
use rune::{Cx, El, Key, ScrollSpec, Tx, col, el, row};

use self::steps::TourStep;
use super::Screen;
use super::settings::form;
use super::settings::setup;
use crate::shell::command::Command;
use crate::shell::route::Route;
use crate::shell::state::{AppState, Phase};
use crate::shell::views;

pub const SCREEN: Screen = Screen {
    size: (600.0, 620.0),
    scenes: SCENES,
    poll,
    on_change: |app, _, tx| {
        if tour(app).owes_seen && app.engine().is_some() {
            tour(app).owes_seen = false;
            setup::keep_seen(app, tx);
        }
    },
    ..Screen::new(Route::Tour, ("tour", "Getting Started"), view)
};

/// As often as a display draws.
const FRAME: f64 = 1.0 / 60.0;
const NEXT: &str = "tour-next";

/// What the tour keeps while it is up.
#[derive(Default)]
struct Tour {
    is_open: bool,
    step: TourStep,
    /// When this step came up, and the time now, in the window's seconds.
    since: f64,
    now: f64,
    /// Held at the clearest moment, for pictures.
    is_held: bool,
    /// Reduce Motion is on, as the last frame found it.
    is_still: Cell<bool>,
    /// It was shown while there were no settings to save that in.
    owes_seen: bool,
}

impl Tour {
    /// Where in its loop the picture is, from 0 to 1.
    fn moment(&self) -> f64 {
        let scene = self.step.scene();
        if self.is_held || self.is_still.get() {
            return scene.still();
        }
        ((self.now - self.since).max(0.0) / scene.period()).fract()
    }

    fn is_moving(&self) -> bool {
        self.is_open && !self.is_held && !self.is_still.get()
    }
}

fn tour(app: &mut AppState) -> &mut Tour {
    form::kept(app)
}

/// Opens the tour the first time the app starts, and never by itself again.
pub fn greet(app: &mut AppState, tx: &mut Tx) {
    let (is_demo, is_testing) = (app.place.is_demo(), app.handle.is_none());
    greet_in(app, is_demo, is_testing, tx);
}

fn greet_in(app: &mut AppState, is_demo: bool, is_testing: bool, tx: &mut Tx) {
    let seen = app.settings().app.tour_seen;
    let is_ready = matches!(app.phase, Phase::Ready(_) | Phase::FirstLaunch { .. });
    if is_ready && app.dialog.is_none() && steps::should_greet(seen, is_demo, is_testing) {
        app.run(Command::GettingStarted, tx);
    }
}

fn poll(app: &mut AppState, now: f64, tx: &mut Tx) -> bool {
    if !app.screens.get::<Tour>().is_some_and(Tour::is_moving) {
        return false;
    }
    tour(app).now = now;
    // The picture is where its moment says, not on its way there.
    tx.instant();
    tx.wake_at(now + FRAME);
    true
}

fn go(app: &mut AppState, to: TourStep, tx: &mut Tx) {
    let now = tx.clock();
    let tour = tour(app);
    if tour.step == to {
        return;
    }
    tour.step = to;
    (tour.since, tour.now) = (now, now);
    tx.wake_at(now + FRAME);
}

/// One step on or back; nothing at the ends.
fn move_by(app: &mut AppState, by: isize, tx: &mut Tx) {
    let index = tour(app).step.index().checked_add_signed(by);
    if let Some(step) = index.and_then(|index| TourStep::ALL.get(index)) {
        go(app, *step, tx);
    }
}

fn opened(app: &mut AppState, tx: &mut Tx) {
    let now = tx.clock();
    if !tour(app).is_open {
        setup::open(app, tx);
        let tour = tour(app);
        (tour.is_open, tour.step) = (true, TourStep::default());
        (tour.since, tour.now) = (now, now);
    }
    tx.focus(NEXT, false);
    tx.wake_at(now + FRAME);
}

fn closed(app: &mut AppState, tx: &mut Tx) {
    let has_settings = app.engine().is_some();
    let tour = tour(app);
    (tour.is_open, tour.is_held) = (false, false);
    tour.owes_seen = !has_settings;
    if has_settings {
        setup::keep_seen(app, tx);
    }
    // The Settings window keeps its own once it is up.
    let is_in_settings = app
        .sheet
        .as_ref()
        .is_some_and(|s| s.route == Route::Settings);
    if !is_in_settings {
        setup::close(app, tx);
    }
}

/// Leaves the tour for something else.
fn leave_for(app: &mut AppState, command: Command, tx: &mut Tx) {
    setup::close(app, tx);
    app.sheet = None;
    app.run(command, tx);
}

fn view(app: &AppState, cx: &mut Cx<AppState>) -> El {
    let theme = app.theme();
    let kept = app.screens.get::<Tour>();
    let shown = kept.filter(|tour| tour.is_open).map(|tour| {
        tour.is_still.set(cx.is_reduced_motion());
        [
            scenes::stage(&theme, tour.step, tour.moment()),
            rule(&theme),
            words(app, &theme, tour.step),
            rule(&theme),
            footer(&theme, tour.step),
        ]
    });
    col()
        .key("tour")
        .w_full()
        .h_full()
        .clip_corners([clawban_kit::tokens::radius::LG; 4])
        .children(shown.into_iter().flatten())
        .on_key(|app: &mut AppState, key, tx| {
            let by = match key.key {
                Key::Left => -1,
                Key::Right => 1,
                _ => return false,
            };
            move_by(app, by, tx);
            true
        })
        .on_mount(opened)
        .on_unmount(closed)
}

fn words(app: &AppState, theme: &Theme, step: TourStep) -> El {
    let p = &theme.p;
    let title = theme
        .styled(step.title(), theme.t.sized(20.0, SEMIBOLD), p.text)
        .role("heading");
    let lines = step
        .lines()
        .into_iter()
        .map(|line| theme.text(line, TypeRole::Body, p.text_dim).wrap().w_full());
    let actions = col()
        .w_full()
        .gap(8.0)
        .pt(4.0)
        .children(actions(app, theme, step));
    col()
        .key(format!("tour-words-{}", step.index()))
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .child(
            col()
                .w_full()
                .px(24.0)
                .pt(18.0)
                .pb(10.0)
                .gap(10.0)
                .child(title)
                .children(lines)
                .child(actions),
        )
}

fn actions(app: &AppState, theme: &Theme, step: TourStep) -> Vec<El> {
    let settings = |label: &str, part: Option<Service>| {
        Button::secondary(label)
            .key("tour-settings")
            .on_press(move |app: &mut AppState, tx| leave_for(app, Command::Settings(part), tx))
            .build(theme)
    };
    if step == TourStep::Finish {
        let make = Button::primary("Make my first board")
            .key("tour-new-board")
            .on_press(|app: &mut AppState, tx| leave_for(app, Command::NewBoard, tx));
        let buttons = [make.build(theme), settings("Open Settings…", None)];
        return vec![row().w_full().gap(8.0).children(buttons)];
    }
    let Some(section) = step.sets_up() else {
        return Vec::new();
    };
    let skip = Button::secondary("Skip for now")
        .key("tour-skip-step")
        .on_press(|app: &mut AppState, tx| move_by(app, 1, tx));
    let mut rows = setup::rows(app, theme, section, skip.build(theme));
    if step == TourStep::Agents {
        rows.push(row().child(settings("Agent settings…", Some(Service::T3))));
    }
    rows
}

fn footer(theme: &Theme, step: TourStep) -> El {
    let p = &theme.p;
    let index = step.index();
    let is_last = index + 1 == TourStep::ALL.len();
    let close = |app: &mut AppState, _: &mut Tx| app.sheet = None;
    let skip = Button::secondary("Skip")
        .key("close-sheet")
        .disabled(is_last)
        .on_press(close)
        .build(theme)
        .opacity(if is_last { 0.0 } else { 1.0 });
    let dots = TourStep::ALL.map(|dot| {
        let is_on = dot == step;
        let ink = if is_on { p.accent } else { p.hairline_strong };
        let face = el()
            .key(format!("tour-step-{}", dot.index()))
            .size(14.0, 20.0)
            .center()
            .role("tab")
            .label(dot.title())
            .a11y_selected(is_on)
            .focusable(true)
            .press_on_return()
            .on_press(move |app: &mut AppState, tx: &mut Tx| go(app, dot, tx))
            .child(el().size(7.0, 7.0).radius(3.5).fill(ink.color()));
        views::ring(theme, face)
    });
    let dots = row().role("tablist").label("Steps").children(dots);
    let back = Button::secondary("Back")
        .key("tour-back")
        .disabled(index == 0)
        .on_press(|app: &mut AppState, tx| move_by(app, -1, tx));
    let next = Button::primary(if is_last { "Done" } else { "Next" })
        .key(NEXT)
        .on_press(move |app: &mut AppState, tx| {
            if is_last {
                app.sheet = None;
            } else {
                move_by(app, 1, tx);
            }
        });
    row()
        .w_full()
        .shrink_by(0.0)
        .center_y()
        .gap(12.0)
        .px(16.0)
        .min_h(theme.t.sheet_bar())
        .fill(p.toolbar.color())
        .child(skip)
        .child(el().grow(1.0))
        .child(dots)
        .child(el().grow(1.0))
        .child(back.build(theme))
        .child(next.build(theme))
}

/// Puts the tour on show at a step. `is_held` keeps the picture at its clearest moment.
fn show(app: &mut AppState, step: TourStep, is_held: bool, is_done: bool) {
    app.show_route(Route::Tour);
    setup::pretend(app, is_done);
    app.screens.insert(Tour {
        is_open: true,
        step,
        is_held,
        ..Tour::default()
    });
}

/// Each step held still, each setup step with nothing left to do, and each step as it is filmed.
const SCENES: &[super::Scene] = &[
    ("tour/welcome", |app| {
        show(app, TourStep::Welcome, true, false)
    }),
    ("tour/board", |app| show(app, TourStep::Board, true, false)),
    ("tour/captain", |app| {
        show(app, TourStep::Captain, true, false)
    }),
    ("tour/minion", |app| {
        show(app, TourStep::Minion, true, false)
    }),
    ("tour/mission", |app| {
        show(app, TourStep::Mission, true, false)
    }),
    ("tour/linear", |app| {
        show(app, TourStep::Linear, true, false)
    }),
    ("tour/agents", |app| {
        show(app, TourStep::Agents, true, false)
    }),
    ("tour/notifications", |app| {
        show(app, TourStep::Notifications, true, false);
    }),
    ("tour/updates", |app| {
        show(app, TourStep::Updates, true, false)
    }),
    ("tour/finish", |app| {
        show(app, TourStep::Finish, true, false)
    }),
    ("tour/linear-done", |app| {
        show(app, TourStep::Linear, true, true);
    }),
    ("tour/agents-done", |app| {
        show(app, TourStep::Agents, true, true);
    }),
    ("tour/notifications-done", |app| {
        show(app, TourStep::Notifications, true, true);
    }),
    ("tour/updates-released", |app| {
        show(app, TourStep::Updates, true, true);
    }),
    ("tour/film-0", |app| film(app, 0)),
    ("tour/film-1", |app| film(app, 1)),
    ("tour/film-2", |app| film(app, 2)),
    ("tour/film-3", |app| film(app, 3)),
    ("tour/film-4", |app| film(app, 4)),
    ("tour/film-5", |app| film(app, 5)),
    ("tour/film-6", |app| film(app, 6)),
    ("tour/film-7", |app| film(app, 7)),
    ("tour/film-8", |app| film(app, 8)),
    ("tour/film-9", |app| film(app, 9)),
];

/// A step as `render-tour-video.sh` films it: moving, for a new user whose tools are there.
fn film(app: &mut AppState, index: usize) {
    let step = TourStep::ALL.get(index).copied().unwrap_or_default();
    let is_done = matches!(step, TourStep::Agents | TourStep::Updates);
    show(app, step, false, is_done);
}
