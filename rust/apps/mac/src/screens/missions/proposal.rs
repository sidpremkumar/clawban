//! "Start planning a mission?": nothing exists until the user says so.

use clawban_domain::ids::BoardId;
use clawban_domain::mission::Mission;
use clawban_domain::mission::phase::MissionAutonomy;
use clawban_domain::mission::step::MissionEvent;
use clawban_kit::theme::Theme;
use clawban_kit::tokens::{MEDIUM, SEMIBOLD, TypeRole};
use clawban_kit::ui::{Button, segmented};
use rune::{El, col, row};

use super::parts::{card, label, small};
use crate::shell::state::AppState;

const STEPS: [(&str, &str); 4] = [
    ("Plan", "I ask you one decision at a time. No cards yet."),
    ("Approve", "You approve the plan; then the cards appear."),
    ("Build", "One PR per card, each proven first."),
    ("Closing checks", "Performance and bug sweeps must pass."),
];

pub fn view(app: &AppState, theme: &Theme, board: BoardId, mission: &Mission) -> El {
    let p = &theme.p;
    let style = theme.t.font_weight(TypeRole::Body, MEDIUM);
    let number = theme.t.font_weight(TypeRole::Mono, SEMIBOLD);
    let steps = STEPS.iter().enumerate().map(|(at, (title, detail))| {
        row()
            .w_full()
            .items_baseline()
            .gap(6.0)
            .child(
                theme
                    .styled((at + 1).to_string(), number, p.text_dim)
                    .w(12.0)
                    .shrink_by(0.0),
            )
            .child(theme.styled(*title, style, p.text).shrink_by(0.0))
            .child(small(theme, *detail, p.text_dim).shrink().min_w(0.0))
    });
    let milestone = mission.milestone.as_ref().map(|milestone| {
        col()
            .w_full()
            .gap(4.0)
            .child(label(theme, "LINEAR"))
            .child(theme.text(milestone, TypeRole::Body, p.text_dim).wrap())
    });
    let picked = app
        .missions()
        .map_or(mission.autonomy, |missions| missions.autonomy(mission));
    let labels: Vec<_> = MissionAutonomy::ALL.iter().map(|a| a.label()).collect();
    let selected = MissionAutonomy::ALL.iter().position(|a| *a == picked);
    let id = mission.id;
    let autonomy = segmented(
        theme,
        "Autonomy",
        &labels,
        selected.unwrap_or(0),
        move |app: &mut AppState, at: usize, _| {
            if let Some(autonomy) = MissionAutonomy::ALL.get(at) {
                app.missions_mut().pick_autonomy(id, *autonomy);
            }
        },
    )
    .key(format!("autonomy-{id}"));
    let start = Button::primary("Start planning")
        .key(format!("start-{id}"))
        .on_press(move |app: &mut AppState, tx| {
            app.step_a_mission(
                (board, id),
                MissionEvent::PlanningStarted { autonomy: picked },
                tx,
            );
        });
    let decline = Button::secondary("Not now")
        .key(format!("decline-{id}"))
        .on_press(move |app: &mut AppState, tx| {
            app.step_a_mission((board, id), MissionEvent::Cancelled, tx);
        });
    card(theme)
        .key(format!("proposal-{id}"))
        .role("group")
        .label(format!("Proposed mission: {}", mission.title))
        .child(
            theme
                .text("Start planning a mission?", TypeRole::Title, p.text)
                .role("heading"),
        )
        .child(
            col().w_full().gap(4.0).child(label(theme, "GOAL")).child(
                theme
                    .styled(&mission.goal, style, p.text)
                    .wrap()
                    .selectable(true),
            ),
        )
        .children(milestone)
        .child(label(theme, "HOW IT RUNS"))
        .child(col().w_full().gap(3.0).children(steps))
        .child(label(theme, "AUTONOMY"))
        .child(autonomy)
        .child(small(
            theme,
            "Merging is always your call, whichever you pick.",
            p.text_dim,
        ))
        .child(
            row()
                .gap(8.0)
                .child(start.build(theme))
                .child(decline.build(theme)),
        )
}
