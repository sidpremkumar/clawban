//! Over a mission's chat: how far it is and what it is for, with its stages and decisions a press away.

use clawban_domain::mission::phase::MissionPhase;
use clawban_kit::theme::ThemeColor;
use clawban_kit::tokens::{BOLD, TypeRole, radius};
use clawban_kit::ui::icons::{self, glyph};
use rune::{El, Icon, ScrollSpec, col, el, row};

use super::Ui;
use super::parts::SIDE;
use super::work::{phase, stage_bar};
use crate::state::model::{
    Column, Decision, Mission, WorkItem, autonomy_label, phase_label, phase_tint,
};
use crate::theme::{ACCENT_TEXT, WORKING_TEXT};

/// How much of the screen the unfolded plan takes at most, so its chat stays in sight.
const MOST: f32 = 0.5;

pub fn plan(ui: &Ui<'_>, mission: &Mission) -> El {
    let p = &ui.theme.p;
    let open = ui.app.plan_open;
    let cards = ui.app.store.cards_of(mission);
    let more = match (open, cards.is_empty()) {
        (true, _) => "Hide",
        (false, true) => "Plan",
        (false, false) => "Stages",
    };
    let chevron = if open {
        &icons::CHEVRON_UP
    } else {
        &icons::CHEVRON_DOWN
    };
    let goal = ui.dim(&mission.goal);
    let goal = if open { goal } else { goal.max_lines(1) };
    // Together, so they go to the next line together.
    let more_or_less = row()
        .shrink_by(0.0)
        .center_y()
        .gap(6.0)
        .child(ui.strong_small(more, ACCENT_TEXT))
        .child(glyph(&ui.theme, chevron, TypeRole::Meta, ACCENT_TEXT));
    let summary = col()
        .w_full()
        .gap(8.0)
        .child(
            row()
                .w_full()
                .flex_wrap()
                .center_y()
                .gap(6.0)
                .child(phase(ui, mission, &cards))
                .child(el().grow(1.0))
                .child(more_or_less),
        )
        .child(goal)
        .children((!cards.is_empty()).then(|| stage_bar(ui, &cards)));
    let label = format!("{}: {more}", mission.title);
    let summary = ui
        .tap(summary, "plan-toggle", label, |app, _| {
            app.plan_open = !app.plan_open;
        })
        .expanded(open);
    let details = open.then(|| {
        let stages = (!cards.is_empty()).then(|| {
            let rows = cards.iter().enumerate().map(|(i, card)| {
                let rule = (i > 0).then(|| ui.rule());
                col().w_full().children(rule).child(stage(ui, i + 1, card))
            });
            col()
                .w_full()
                .shrink_by(0.0)
                .radius(radius::LG)
                .clip_soft(0.0)
                .fill(p.card.color())
                .border(1.0, p.card_border.color())
                .children(rows)
        });
        let decisions = (!mission.decisions.is_empty()).then(|| {
            let rows = mission.decisions.iter().map(|each| decision(ui, each));
            col().w_full().gap(8.0).children(rows)
        });
        let autonomy = row()
            .center_y()
            .gap(6.0)
            .child(glyph(
                &ui.theme,
                &icons::STOP_CIRCLE,
                TypeRole::Meta,
                p.text_faint,
            ))
            .child(
                ui.small(autonomy_label(mission.autonomy), p.text_faint)
                    .shrink()
                    .min_w(0.0)
                    .wrap(),
            );
        col()
            .w_full()
            .gap(10.0)
            .child(steps(ui, mission.phase))
            .children(stages)
            .children(decisions)
            .child(autonomy)
    });
    let body = col()
        .w_full()
        .gap(10.0)
        .px(SIDE)
        .py(12.0)
        .child(summary)
        .children(details);
    col()
        .key(format!("plan-{}", mission.id))
        .w_full()
        // On a phone on its side there isn't room for that much: it gives way to the chat and the message box.
        .shrink_by(1.0)
        .min_h(0.0)
        .fill(p.sidebar.color())
        .child(
            col()
                .key("plan-scroll")
                .w_full()
                .max_h(ui.height * MOST)
                .shrink_by(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec::default())
                .child(body),
        )
        .child(ui.rule())
}

/// Plan, Approve, Build, Checks, with the one it is at lit up.
fn steps(ui: &Ui<'_>, current: MissionPhase) -> El {
    let p = &ui.theme.p;
    let steps = MissionPhase::STEPS;
    let at = steps
        .iter()
        .position(|step| *step == current)
        .unwrap_or(steps.len());
    let parts = steps.iter().enumerate().flat_map(|(i, step)| {
        let (icon, ink, weight): (&'static Icon, ThemeColor, _) = if i < at {
            (&icons::CHECK_CIRCLE_FILL, p.text_dim, None)
        } else if i == at {
            (&icons::CIRCLE_DOT, phase_tint(*step), Some(BOLD))
        } else {
            (&icons::CIRCLE, p.text_faint, None)
        };
        let style = match weight {
            Some(weight) => ui.theme.t.font_weight(TypeRole::Meta, weight),
            None => ui.theme.t.font(TypeRole::Meta),
        };
        let line = (i > 0).then(|| {
            // It takes what is left, so the steps go to a second line only when they don't fit without it.
            el().w(0.0)
                .grow(1.0)
                .max_w(12.0)
                .h(1.0)
                .fill(p.hairline.color())
                .a11y_hidden()
        });
        let step = row()
            .shrink_by(0.0)
            .center_y()
            .gap(4.0)
            .child(glyph(&ui.theme, icon, TypeRole::Meta, ink))
            .child(ui.theme.styled(phase_label(*step), style, ink));
        line.into_iter().chain([step])
    });
    row()
        .role("group")
        .label(format!("At {}", phase_label(current)))
        .w_full()
        .flex_wrap()
        .center_y()
        .gap(6.0)
        .children(parts)
}

/// "S2 · Add review step to the ship flow", where it is, and what it needs if it waits for you.
fn stage(ui: &Ui<'_>, number: usize, card: &WorkItem) -> El {
    /// How far under the title everything is set in.
    const INSET: f32 = 34.0;
    let p = &ui.theme.p;
    let waiting = card.is_waiting();
    let (icon, says, tint): (&'static Icon, String, ThemeColor) = match card.column {
        Column::Done => {
            let merged = card
                .pr
                .as_ref()
                .map(|pr| format!("Merged · PR #{}", pr.number));
            let says = merged.unwrap_or_else(|| "Done".to_owned());
            (&icons::CHECK_CIRCLE_FILL, says, p.green)
        }
        Column::Review => (
            &icons::PULL_REQUEST,
            "Ready for your review".into(),
            ACCENT_TEXT,
        ),
        Column::NeedsYou => (
            &icons::QUESTION,
            "Agent has a question for you".into(),
            p.amber,
        ),
        Column::Working => (&icons::CIRCLE_DASHED, "Agent working".into(), WORKING_TEXT),
        Column::Backlog => (&icons::CIRCLE, "Not started".into(), p.text_faint),
    };
    let title = format!("S{number} · {}", card.title);
    let ink = if card.column == Column::Backlog {
        p.text_dim
    } else {
        p.text
    };
    let state = if waiting {
        ui.strong_small(&says, tint)
    } else {
        ui.small(&says, tint)
    };
    let mark = rune::icon(icon, ui.theme.t.scaled(18.0))
        .color(tint.color())
        .a11y_hidden();
    let head = row()
        .w_full()
        .center_y()
        .gap(12.0)
        .child(el().w(22.0).shrink_by(0.0).center().child(mark))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(ui.theme.strong(&*title, TypeRole::Body, ink).wrap())
                .child(state.wrap()),
        )
        .child(ui.chevron());
    let id = card.id.clone();
    let key = format!("stage-{}", card.id);
    let head = ui.tap(
        head,
        key.clone(),
        format!("{title}, {says}"),
        move |app, _| app.open_card(&id),
    );
    let needs = if let Some(question) = card.open_question() {
        let id = card.id.clone();
        let answers = ui.answers(&key, &question.options, move |app, choice, tx| {
            app.answer(&id, choice, tx);
        });
        Some(
            col()
                .gap(10.0)
                .child(ui.body(&question.prompt))
                .child(answers),
        )
    } else if card.column == Column::Review {
        Some(
            col()
                .gap(8.0)
                .children(card.pr.as_ref().map(|pr| ui.pull_request(pr)))
                .child(row().w_full().child(ui.approve(&key, &card.id))),
        )
    } else {
        None
    };
    let face = col()
        .w_full()
        .gap(10.0)
        .px(14.0)
        .py(12.0)
        .child(head)
        .children(needs.map(|needs| needs.w_full().pl(INSET)));
    if waiting {
        face.fill(p.amber.faded(0.05))
    } else {
        face
    }
}

fn decision(ui: &Ui<'_>, decision: &Decision) -> El {
    let p = &ui.theme.p;
    let (whose, ink) = if decision.by_owner {
        ("yours", ACCENT_TEXT)
    } else {
        ("default", p.amber)
    };
    row()
        .w_full()
        .items_start()
        .gap(8.0)
        .child(
            ui.theme
                .text(&*decision.id, TypeRole::Mono, p.text_faint)
                .shrink_by(0.0)
                .pt(3.0),
        )
        .child(ui.body(&decision.text).grow(1.0).min_w(0.0))
        .child(
            ui.theme
                .text(whose, TypeRole::Micro, ink)
                .shrink_by(0.0)
                .pt(3.0),
        )
}
