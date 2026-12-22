//! Captain & Daily: what every captain is told, how many stages build at once, and the board of the day's tickets.

use clawban_domain::mission::plan::MAX_STAGES;
use clawban_engine::engine::Engine;
use clawban_engine::sync::due_today::Ask;
use clawban_kit::tokens::TypeRole;
use clawban_kit::ui::{Button, icons};
use clawban_store::settings::{DueToday, MissionSettings};
use rune::{El, Tx, el, row};

use super::catalog::Section;
use super::group::change;
use super::outside::Refused;
use super::{Shown, buttons, card, form, look_up, outcome, state, texts, titled_card};
use crate::shell::state::AppState;

/// How building today's board goes.
#[derive(Default)]
pub(super) struct Building {
    is_running: bool,
    pub result: Option<Result<String, Refused>>,
}

pub(super) fn instructions(shown: &Shown<'_>) -> El {
    let edit = &shown.state.texts.captain.edit;
    let field = form::area(
        shown.theme,
        ("captain-instructions", "Captain instructions"),
        edit,
        5,
        |app| &mut state(app).texts.captain.edit,
    );
    let footer = "Standing instructions every board's captain follows, e.g. \"Once an agent is done and has a PR, \
                  make sure it is green, my PR bot has commented and no comments are left open.\" Each board can add \
                  its own in Board Settings. The captain re-reads them with every status check.";
    let about = (
        Section::CaptainInstructions,
        "Captain instructions (all boards)",
    );
    let rows = [field, texts::watch("captain-instructions", edit)];
    titled_card(shown, about, Some(footer), rows)
}

pub(super) fn missions(shown: &Shown<'_>) -> El {
    let theme = shown.theme;
    let count = shown.settings.missions.max_parallel().get();
    let step = |key: &str, mark: &'static rune::Icon, name: &str, to: Option<usize>| {
        Button::icon(mark, name)
            .key(key)
            .disabled(to.is_none())
            .on_press(move |app: &mut AppState, tx| {
                if let Some(to) = to.and_then(|to| u32::try_from(to).ok()) {
                    change(app, tx, |g: &mut MissionSettings| {
                        g.max_parallel_stages = to
                    });
                }
            })
            .build(theme)
    };
    let fewer = count.checked_sub(1).filter(|count| *count >= 1);
    let more = Some(count + 1).filter(|count| *count <= MAX_STAGES);
    let number = theme
        .text(count.to_string(), TypeRole::Body, theme.p.text)
        .key("stages-in-parallel")
        .role("status")
        .label(format!("Stages in parallel: {count}"));
    let stepper = row()
        .center_y()
        .gap(6.0)
        .child(step(
            "fewer-stages",
            &icons::MINUS,
            "Fewer stages in parallel",
            fewer,
        ))
        .child(el().min_w(18.0).center().child(number))
        .child(step(
            "more-stages",
            &icons::PLUS,
            "More stages in parallel",
            more,
        ));
    let footer = "How many of a mission's stages can build at the same time, each in its own worktree. Stages only run \
                  together when the plan says they write different files. Applies to the next stage that starts.";
    let rows = [form::labelled(theme, "Stages in parallel", stepper)];
    card(shown, Section::Missions, Some(footer), rows)
}

pub(super) fn due_today(shown: &Shown<'_>) -> El {
    let (theme, due) = (shown.theme, &shown.settings.due_today);
    let edit = &shown.state.texts.due_today.edit;
    let building = &shown.state.due_today;
    let desk = shown.app.engine().and_then(Engine::services);
    let is_running =
        building.is_running || desk.as_ref().is_some_and(|d| d.due_today.is_building());
    let build = Button::secondary(if is_running {
        "Building…"
    } else {
        "Build Today's Board Now"
    });
    let build = build
        .key("build-due-today")
        .busy(is_running)
        .disabled(is_running)
        .on_press(build_now);
    // The engine makes one by itself too, so its last report counts when nothing was asked for here.
    let last = desk.map(|desk| desk.due_today.report());
    let last = last.and_then(|r| {
        r.error
            .map(|e| Err(Refused::Because(e)))
            .or(r.outcome.map(Ok))
    });
    let result = building.result.as_ref().or(last.as_ref());
    let workspace = if shown.settings.rex.enabled {
        "It inherits the agent workspace"
    } else {
        "It takes the T3 project"
    };
    let footer = format!(
        "A board of the open Linear tickets assigned to you that are due today, made new each day and topped up as \
         tickets come due. The instructions tell its captain how to triage and run the day. {workspace} of your last \
         Due Today board (or your Misc board) so the captain can start."
    );
    let rows = [
        form::toggle(
            theme,
            "due-today-auto",
            "Build it automatically each day",
            due.auto,
            |app, tx| change(app, tx, |g: &mut DueToday| g.auto = !g.auto),
        ),
        form::toggle(
            theme,
            "due-today-overdue",
            "Include overdue tickets",
            due.include_overdue,
            |app, tx| {
                change(app, tx, |g: &mut DueToday| {
                    g.include_overdue = !g.include_overdue;
                });
            },
        ),
        form::toggle(
            theme,
            "due-today-captain",
            "Start a captain on it (when instructions are set)",
            due.start_captain,
            |app, tx| {
                change(app, tx, |g: &mut DueToday| {
                    g.start_captain = !g.start_captain;
                });
            },
        ),
        form::area(
            theme,
            ("due-today-instructions", "Due Today instructions"),
            edit,
            4,
            |app| &mut state(app).texts.due_today.edit,
        ),
        texts::watch("due-today-instructions", edit),
        buttons([build.build(theme)]),
    ];
    let said = result.map(|result| outcome(theme, result));
    card(
        shown,
        Section::DueToday,
        Some(&footer),
        rows.into_iter().chain(said),
    )
}

fn build_now(app: &mut AppState, tx: &mut Tx) {
    // The instructions count, so what was just typed has to be saved.
    texts::save(app, tx);
    let desk = app.engine().and_then(Engine::services);
    let building = &mut state(app).due_today;
    let Some(desk) = desk else {
        let would_have = "build a board of your Linear tickets due today";
        building.result = Some(Err(Refused::dry_run(would_have)));
        return;
    };
    building.is_running = true;
    building.result = None;
    let done = |app: &mut AppState, made: Result<String, Refused>, _: &mut Tx| {
        state(app).due_today = Building {
            is_running: false,
            result: Some(made),
        };
    };
    let run = move || {
        let made = desk.due_today.run(Ask::default());
        made.map(|made| made.summary).map_err(Refused::because)
    };
    look_up(app, tx, run, done);
}
