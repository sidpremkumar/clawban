//! A mission without a canvas, as a page: its goal, what was decided, its review and its stages.

use clawban_domain::mission::dag;
use clawban_domain::mission::plan::stage_tag as stage_name;
use clawban_domain::mission::review::MissionVerdict;
use clawban_engine::query::MissionState;
use clawban_kit::theme::Theme;
use clawban_kit::tokens::{MEDIUM, SEMIBOLD, TypeRole, radius};
use clawban_kit::ui::{Button, icons};
use rune::{El, ScrollSpec, col, row};

use super::super::parts::{label, small, stage_tag};
use super::super::{plan_facts, review, stages};
use super::blueprint::stale;
use super::rail::Rail;
use crate::shell::state::AppState;

fn block(theme: &Theme, padding: f32) -> El {
    col()
        .w_full()
        .padding(padding)
        .radius(radius::LG)
        .fill(theme.p.card.color())
        .border(1.0, theme.p.hairline.color())
}

/// What the card in the `rail` says already is left out here.
pub fn view(
    app: &AppState,
    theme: &Theme,
    (state, rail): (&MissionState<'_>, Rail),
    layer: &mut Vec<El>,
) -> El {
    let p = &theme.p;
    let mission = state.mission;
    let goal = theme.text(&mission.goal, TypeRole::Title, p.text);
    let goal = block(theme, 14.0)
        .gap(5.0)
        .child(label(theme, "GOAL"))
        .child(goal.wrap().selectable(true));
    let has_plan = matches!(rail, Rail::Approve | Rail::Build);
    let found = mission.review.as_ref().filter(|_| rail != Rail::Approve);
    let found = found.filter(|review| {
        mission.is_reviewed() || review.effective_verdict() == MissionVerdict::Blocked
    });
    let review =
        found.map(|found| block(theme, 12.0).child(review::view(app, theme, mission, found)));
    let scoping = (!has_plan).then(|| plan_facts::scoping(app, theme, mission, layer));
    let scoping = scoping.flatten();
    let scoping = scoping.map(|scoping| block(theme, 12.0).child(scoping));
    let criteria = (!has_plan)
        .then(|| plan_facts::acceptance(theme, &mission.acceptance, &state.stale_criteria));
    let criteria = criteria.flatten();
    let criteria = criteria.map(|criteria| block(theme, 12.0).child(criteria));
    col()
        .key("blueprint-page")
        .role("region")
        .label("The plan")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .padding(18.0)
        .gap(14.0)
        .child(goal)
        .children(decisions(theme, state))
        .children(review)
        .children(scoping)
        .children(criteria)
        .children(all_stages(theme, state))
        .child(no_canvas(theme, state))
}

fn decisions(theme: &Theme, state: &MissionState<'_>) -> Option<El> {
    let p = &theme.p;
    let all = &state.mission.decisions;
    let name = theme.t.font_weight(TypeRole::Mono, SEMIBOLD);
    let answer = theme.t.font_weight(TypeRole::Body, MEDIUM);
    let rows = all.iter().map(|decision| {
        let asked = theme.text(&decision.question, TypeRole::Meta, p.text_dim);
        block(theme, 10.0)
            .key(format!("locked-{}", decision.number))
            .gap(3.0)
            .child(
                row()
                    .w_full()
                    .center_y()
                    .gap(6.0)
                    .child(theme.styled(decision.tag(), name, p.green).shrink_by(0.0))
                    .child(asked.truncate().shrink().min_w(0.0)),
            )
            .child(
                theme
                    .styled(&decision.answer, answer, p.text)
                    .wrap()
                    .selectable(true),
            )
    });
    (!all.is_empty()).then(|| {
        col()
            .w_full()
            .gap(8.0)
            .child(label(theme, "LOCKED DECISIONS"))
            .children(rows)
    })
}

fn all_stages(theme: &Theme, state: &MissionState<'_>) -> Option<El> {
    let p = &theme.p;
    let mission = state.mission;
    if mission.stages.is_empty() {
        return None;
    }
    let title = if dag::has_parallel_waves(&mission.stages) {
        let waves = dag::waves(&mission.stages).len();
        format!("STAGES · {waves} WAVES")
    } else {
        "STAGES".to_owned()
    };
    let rows = stages::waves(theme, mission, 6.0, |at, stage, wave| {
        let name = stage_name(at);
        let old = state.stages[at].stale.as_deref();
        let old = old.map(|diff| stale(theme, &name, diff));
        let title = theme.text(&stage.title, TypeRole::Body, p.text);
        let line = row()
            .w_full()
            .center_y()
            .gap(8.0)
            .children(wave.map(|wave| stages::wave_badge(theme, wave)))
            .child(stage_tag(theme, &name))
            .child(title.wrap().grow(1.0).min_w(0.0))
            .children(stages::size_badge(theme, stage))
            .children(old);
        let needs = stages::dependencies(theme, mission, at, stage, wave);
        block(theme, 0.0)
            .px(10.0)
            .py(7.0)
            .gap(4.0)
            .child(line)
            .children(needs)
    });
    let title = label(theme, title);
    Some(col().w_full().gap(8.0).child(title).child(rows))
}

fn no_canvas(theme: &Theme, state: &MissionState<'_>) -> El {
    let p = &theme.p;
    let id = state.mission.id;
    let draw = Button::secondary("Draw Blueprint Canvas")
        .leading(&icons::PLUS)
        .key("draw-blueprint")
        .on_press(move |app: &mut AppState, tx| app.ask_for_plan_canvas(id, tx));
    let about = "Ask the mission mate to publish a live HTML diagram of the system boundary, decisions, and stages here.";
    col()
        .w_full()
        .items_start()
        .gap(8.0)
        .padding(14.0)
        .radius(radius::LG)
        .fill(p.card.faded(0.6))
        .border(1.0, p.hairline_strong.color())
        .border_dash(4.0, 3.0)
        .child(theme.strong("No visual blueprint canvas yet", TypeRole::Body, p.text))
        .child(small(theme, about, p.text_dim))
        .child(draw.build(theme))
}
