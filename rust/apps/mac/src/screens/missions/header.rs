//! A mission in one line, over what is folded under it: its phase, its cards that are done, whether it waits on the
//! user, and who has it.

use clawban_domain::mission::build::NextWave;
use clawban_domain::mission::phase::MissionPhase;
use clawban_domain::mission::plan::stage_tag;
use clawban_domain::mission::step::MissionEvent;
use clawban_domain::mission::strings::mates as notes;
use clawban_engine::query::MissionState;
use clawban_kit::theme::Theme;
use clawban_kit::tokens::{TypeRole, radius};
use clawban_kit::ui::{Button, counted, icons};
use rune::{El, HasPopup, el, row};

use super::parts::{Tone, fold, pressable};
use crate::screens::captain;
use crate::shell::sending::Sending;
use crate::shell::state::AppState;

/// In a narrower panel the Workbench button is an icon, to leave the title some room.
const ROOMY: f32 = 460.0;

/// The words in the header's one yellow button.
fn needs_you(questions: usize) -> String {
    match questions {
        1 => "needs you".to_owned(),
        many => format!("{many} need you"),
    }
}

pub fn view(
    app: &AppState,
    theme: &Theme,
    of: &MissionState<'_>,
    (is_folded, in_yard): (bool, bool),
) -> El {
    let p = &theme.p;
    let mission = of.mission;
    let (board, id) = (of.board.id, mission.id);
    let progress = of.progress;
    let phase = theme
        .text(mission.shown_phase().label(), TypeRole::Micro, p.text)
        .shrink_by(0.0)
        .px(6.0)
        .py(1.5)
        .radius(radius::SM)
        .fill(p.selection_fill.color())
        .border(1.0, p.selection_border.color());
    let done = (progress.total > 0).then(|| {
        let (done, total) = (progress.done, progress.total);
        theme
            .text(format!("{done}/{total}"), TypeRole::Mono, p.text_dim)
            .shrink_by(0.0)
            .help(format!("{done} of {} done", counted(total, "card")))
    });
    let title = format!("{}: {}", mission.shown_phase().label(), mission.title);
    let name = fold(
        theme,
        ("mission-fold".to_owned(), title),
        !is_folded,
        move |app, tx| app.fold_mission(board, !is_folded, tx),
    )
    .help(if is_folded {
        "Show the mission"
    } else {
        "Fold the mission away"
    })
    .gap(7.0)
    .shrink()
    .min_w(0.0)
    .child(phase)
    .child(
        theme
            .strong(&mission.title, TypeRole::Body, p.text)
            .truncate()
            .min_w(0.0)
            .shrink(),
    )
    .children(done);
    let waits = (!mission.questions.is_empty()).then(|| {
        let amber = Tone::amber(theme);
        let words = needs_you(mission.questions.len());
        pressable(theme, "mission-needs-you".to_owned(), words.clone(), {
            move |app, tx| app.fold_mission(board, false, tx)
        })
        .help("The mate is waiting on a decision from you")
        .shrink_by(0.0)
        .px(6.0)
        .py(1.5)
        .fill(amber.fill.faded(if p.dark { 0.14 } else { 0.11 }))
        .border(0.75, amber.fill.faded(0.32))
        .child(theme.text(words, TypeRole::Micro, amber.ink))
    });
    let note = app.route_of(mission).note().map(|note| {
        let help = if note == notes::HANDING_OFF {
            "This mission is getting its own mate, briefed from its plan and decisions. Until then the board's captain \
             has it."
        } else {
            "This mission has no mate of its own yet, so the board's captain runs it. Opening its tab again tries in a \
             few minutes."
        };
        theme
            .text(note, TypeRole::Micro, p.text_faint)
            .truncate()
            .shrink_by(1000.0)
            .min_w(0.0)
            .help(help)
    });
    let menu = Button::icon(&icons::ELLIPSIS, "Mission actions")
        .key("mission-actions")
        .help("More: cancel mission…")
        .on_press(move |app: &mut AppState, tx| app.mission_menu(id, "mission-actions", tx));
    row()
        .w_full()
        .center_y()
        .gap(7.0)
        .px(12.0)
        .py(7.0)
        .role("group")
        .label(format!("Mission: {}", mission.title))
        .child(name)
        .children(waits)
        .children(note)
        .child(el().grow(1.0).min_w(4.0))
        .children(is_folded.then(|| folded_act(theme, of)).flatten())
        .children((!in_yard).then(|| workbench(app, theme, of, captain::panel_width(app))))
        .child(show_on_board(app, theme, of, in_yard))
        .child(menu.build(theme).has_popup(HasPopup::Menu))
}

/// Folded, the one thing the mission needs from the user stays in reach.
fn folded_act(theme: &Theme, of: &MissionState<'_>) -> Option<El> {
    let mission = of.mission;
    let (board, id) = (of.board.id, mission.id);
    if mission.phase == MissionPhase::Approve {
        let review = Button::primary("Review plan")
            .key("review-plan")
            .on_press(move |app: &mut AppState, tx| app.fold_mission(board, false, tx));
        return Some(review.build(theme).shrink_by(0.0));
    }
    let wave = of.waits_on_continue.as_ref()?;
    let go_on = Button::primary(continue_label(wave))
        .key("continue-folded")
        .on_press(move |app: &mut AppState, tx| {
            let event = MissionEvent::ContinuePressed { target: None };
            app.step_a_mission((board, id), event, tx);
        });
    Some(go_on.build(theme).shrink_by(0.0))
}

/// "Continue W2", or "Continue S3".
fn continue_label(wave: &NextWave) -> String {
    match wave.stages.first() {
        Some(stage) if !wave.is_shared() => format!("Continue {}", stage_tag(*stage)),
        _ => format!("Continue W{}", wave.number),
    }
}

/// Opens the mission's canvas beside its decisions, or asks for one.
fn workbench(app: &AppState, theme: &Theme, of: &MissionState<'_>, width: f32) -> El {
    let mission = of.mission;
    let id = mission.id;
    let canvas = mission.canvas_id.as_ref();
    let canvas = canvas.and_then(|id| of.board.canvases.iter().find(|c| c.id == *id));
    let button = match canvas {
        Some(canvas) => {
            let title = &canvas.title;
            let button = if width < theme.t.scaled(ROOMY) {
                Button::icon(&icons::SPLIT, "Workbench")
            } else {
                Button::secondary("Workbench").leading(&icons::SPLIT)
            };
            button
                .key("workbench")
                .help(format!(
                    "Open its workbench in the Shipping Yard: \"{title}\" and decisions side by side"
                ))
                .on_press(move |app: &mut AppState, tx| app.open_workbench(id, tx))
        }
        None => Button::icon(&icons::PLUS, "Make plan canvas")
            .key("make-plan-canvas")
            .help("Ask the mate to draw this mission's plan on a canvas")
            .disabled(app.is_sending(&Sending::PlanCanvas(id)))
            .on_press(move |app: &mut AppState, tx| app.ask_for_plan_canvas(id, tx)),
    };
    button.build(theme).shrink_by(0.0)
}

pub fn show_on_board(app: &AppState, theme: &Theme, of: &MissionState<'_>, in_yard: bool) -> El {
    let (board, id) = (of.board.id, of.mission.id);
    let is_on = captain::subject::panel(app, board).filter_mission == Some(id);
    let (label, help) = if in_yard {
        (
            "Show on board",
            "Back to the board, showing only this mission's cards",
        )
    } else if is_on {
        (
            "Showing on board",
            "The board shows only this mission's cards. Click to show them all.",
        )
    } else {
        (
            "Show on board",
            "Show only this mission's cards on the board",
        )
    };
    let mut button = Button::icon(&icons::FILTER, label)
        .key("show-on-board")
        .help(help)
        .selected(is_on)
        .on_press(move |app: &mut AppState, tx| app.show_mission_on_board(board, id, tx));
    if is_on {
        button = button.tint(theme.p.green);
    }
    button.build(theme)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_says_how_many_decisions_wait() {
        assert_eq!(needs_you(1), "needs you");
        assert_eq!(needs_you(3), "3 need you");
    }

    #[test]
    fn a_folded_mission_goes_on_to_its_wave_or_its_stage() {
        let wave = |size, stages| NextWave {
            number: 2,
            stages,
            size,
            prerequisites: vec![0],
            is_unblocked: true,
            needs_continue: true,
        };
        assert_eq!(continue_label(&wave(2, vec![1, 2])), "Continue W2");
        assert_eq!(continue_label(&wave(1, vec![2])), "Continue S3");
    }
}
