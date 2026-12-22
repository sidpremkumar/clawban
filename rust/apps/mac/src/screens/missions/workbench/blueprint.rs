//! The workbench's left side: what is decided and waits as a strip of pills, over the mission's canvas or its plan as a
//! page.

use clawban_domain::board::Board;
use clawban_domain::mission::decisions::MissionDecision;
use clawban_domain::mission::phase::MissionPhase;
use clawban_domain::mission::plan::stage_tag;
use clawban_domain::mission::{Mission, dag};
use clawban_engine::query::MissionState;
use clawban_kit::theme::Theme;
use clawban_kit::tokens::{SEMIBOLD, TypeRole, radius};
use clawban_kit::ui::{Button, PopoverTrigger, counted, icons, popover, rule, status_dot};
use rune::{Cx, El, col, el, row};

use super::super::parts::{
    Tone, bullet, code, label, pressable, small, small_glyph, tag, tinted_code,
};
use super::super::plan_facts::Tally;
use super::super::state::Peek;
use super::super::{overview, plan_facts, review};
use super::page;
use super::rail::Rail;
use crate::screens::at;
use crate::screens::captain::subject::Subject;
use crate::shell::open;
use crate::shell::route::Route;
use crate::shell::sending::Sending;
use crate::shell::state::AppState;

pub fn view(
    app: &AppState,
    cx: &mut Cx<AppState>,
    theme: &Theme,
    (state, rail): (&MissionState<'_>, Rail),
    chat: &Subject,
    layer: &mut Vec<El>,
) -> El {
    let canvas = canvas_of(state.board, state.mission);
    let below = if canvas {
        el().w_full()
            .grow(1.0)
            .min_h(0.0)
            .child((at(Route::Canvases).view)(app, cx))
    } else {
        page::view(app, theme, (state, rail), layer)
    };
    col()
        .key("blueprint")
        .role("region")
        .label("Blueprint")
        .w_full()
        .h_full()
        .fill(theme.p.canvas.color())
        .child(strip(app, theme, (state, rail), chat, layer))
        .child(rule(theme))
        .child(below)
}

/// Whether the board still has the mission's canvas.
pub fn canvas_of(board: &Board, mission: &Mission) -> bool {
    let id = mission.canvas_id.as_ref();
    id.is_some_and(|id| board.canvases.iter().any(|canvas| canvas.id == *id))
}

fn strip(
    app: &AppState,
    theme: &Theme,
    (state, rail): (&MissionState<'_>, Rail),
    chat: &Subject,
    layer: &mut Vec<El>,
) -> El {
    let p = &theme.p;
    let mission = state.mission;
    let mut pills: Vec<El> = Vec::new();
    for decision in &mission.decisions {
        pills.push(decided(app, theme, mission, decision, layer));
    }
    let next = mission.next_decision_number();
    for (number, question) in (next..).zip(&mission.questions) {
        pills.push(waiting(theme, number, &question.question));
    }
    if pills.is_empty() {
        pills.push(theme.text("No decisions locked yet", TypeRole::Meta, p.text_faint));
    }
    if mission.phase == MissionPhase::Build {
        for (at, stage) in state.stages.iter().enumerate() {
            let Some(diff) = &stage.stale else { continue };
            pills.push(stale(theme, &stage_tag(at), diff));
        }
    }
    // The build's card has it with the same popover.
    if rail != Rail::Build {
        pills.extend(plan_facts::digest_chip(app, theme, mission, layer));
    }
    pills.extend(verdict(theme, state.board, mission));
    pills.extend(criteria(theme, state));
    pills.extend(amendments(theme, mission));
    pills.extend(waves(app, theme, mission));
    pills.extend(assumed(app, theme, mission, layer));
    let pills = pills.into_iter().map(|pill| pill.shrink_by(0.0));
    row()
        .w_full()
        .center_y()
        .gap(8.0)
        .px(12.0)
        .min_h(theme.t.scaled(30.0))
        .fill(p.column.faded(0.65))
        .child(
            row()
                .key("blueprint-pills")
                .grow(1.0)
                .min_w(0.0)
                .center_y()
                .gap(5.0)
                .py(3.0)
                .scroll_x()
                .children(pills),
        )
        .child(
            theme
                .text(progress(state), TypeRole::Mono, p.text_dim)
                .shrink_by(0.0),
        )
        .child(details(app, theme, state, chat, layer))
}

/// "⚠ S1 · 4c1d9e2 → 9f3ab20": the pull request went on after its proof.
pub fn stale(theme: &Theme, name: &str, diff: &str) -> El {
    let amber = Tone::amber(theme);
    let help = format!("Proof stale ({diff}): commits were pushed after proof was recorded.");
    tinted_code(theme, format!("{name} · {diff}"), amber)
        .role("note")
        .label(format!("{name}. {help}"))
        .help(help)
}

/// "2/4 cards", "1/3 decided", or the phase while there is nothing to count.
fn progress(state: &MissionState<'_>) -> String {
    let (cards, mission) = (state.progress, state.mission);
    if cards.total > 0 {
        return format!("{}/{}", cards.done, counted(cards.total, "card"));
    }
    let decided = mission.decisions.len();
    let all = decided + mission.questions.len();
    if all > 0 {
        return format!("{decided}/{all} decided");
    }
    mission.shown_phase().label().to_owned()
}

/// "D1 ✓", which opens what was asked and answered.
fn decided(
    app: &AppState,
    theme: &Theme,
    mission: &Mission,
    decision: &MissionDecision,
    layer: &mut Vec<El>,
) -> El {
    let p = &theme.p;
    let name = decision.tag();
    let peek = Peek::Decision(mission.id, decision.number);
    let is_open = app.peeks(peek);
    let key = format!("decision-{name}");
    let style = theme.t.font_weight(TypeRole::Mono, SEMIBOLD);
    let button = pressable(
        theme,
        format!("{key}-button"),
        format!("{name} decided: {}", decision.answer),
        move |app, _| app.missions_mut().press_peek(peek),
    )
    .expanded(is_open)
    .help(format!("{name}: {}", decision.answer))
    .gap(3.0)
    .px(6.0)
    .py(2.0)
    .radius(radius::SM)
    .fill(p.green.faded(0.12))
    .border(0.75, p.green.faded(0.32))
    .child(theme.styled(name.clone(), style, p.green))
    .child(small_glyph(theme, &icons::CHECKMARK, p.green));
    let content = || {
        let bold = theme.t.font_weight(TypeRole::Body, SEMIBOLD);
        let answer = theme.styled(&decision.answer, bold, p.text);
        note(theme, 340.0)
            .child(theme.text(
                format!("{name} · LOCKED DECISION"),
                TypeRole::Micro,
                p.green,
            ))
            .child(small(theme, &decision.question, p.text_dim))
            .child(answer.wrap().selectable(true))
    };
    peeking(
        theme,
        (peek, &key, "Locked decision", is_open),
        button,
        content,
        layer,
    )
}

fn peeking(
    theme: &Theme,
    (peek, key, label, open): (Peek, &str, &str, bool),
    button: El,
    content: impl FnOnce() -> El,
    layer: &mut Vec<El>,
) -> El {
    let trigger = PopoverTrigger {
        key,
        label,
        open,
        button,
    };
    let close = |app: &mut AppState, _: &mut rune::Tx| app.missions_mut().peek = None;
    popover(theme, trigger, content, close, layer)
        .on_unmount(move |app: &mut AppState, _| app.missions_mut().close_peek(peek))
}

/// What a popover of the strip stands in.
fn note(theme: &Theme, width: f32) -> El {
    col().w(theme.t.scaled(width)).gap(6.0).padding(12.0)
}

/// "D2" with a dashed edge: it waits on the user.
fn waiting(theme: &Theme, number: u32, question: &str) -> El {
    let p = &theme.p;
    let help = format!("Waiting on you: {question}");
    let style = theme.t.font_weight(TypeRole::Mono, SEMIBOLD);
    row()
        .key(format!("waiting-{number}"))
        .role("note")
        .label(format!("D{number}. {help}"))
        .help(help)
        .center_y()
        .gap(4.0)
        .px(6.0)
        .py(2.0)
        .radius(radius::SM)
        .fill(p.amber.faded(if p.dark { 0.12 } else { 0.10 }))
        .border(0.9, p.amber.faded(0.65))
        .border_dash(3.0, 2.0)
        .child(status_dot(p.amber, 5.0))
        .child(theme.styled(format!("D{number}"), style, p.amber_text))
}

fn verdict(theme: &Theme, board: &Board, mission: &Mission) -> Vec<El> {
    let amber = Tone::amber(theme);
    let Some(review) = review::current(mission) else {
        if !mission.awaits_review(board.minion.is_some()) {
            return Vec::new();
        }
        let revision = mission.plan_revision.unwrap_or(1);
        let help =
            format!("Waiting for the minion to complete the 5-lens plan review for rev {revision}");
        return vec![tag(theme, "Awaiting 5-lens review", amber).help(help)];
    };
    let kind = if review.is_five_lens() {
        "5-lens"
    } else {
        "Review"
    };
    let verdict = review.effective_verdict();
    let label = verdict.label();
    let help = format!("Effective review verdict: {label} — {}", review.summary);
    let mut pills = vec![
        tag(
            theme,
            format!("{kind} · {label}"),
            Tone::verdict(theme, verdict),
        )
        .help(help),
    ];
    let apart = &review.disagreements;
    if !apart.is_empty() {
        let words = counted(apart.len(), "disagreement");
        pills.push(tag(theme, words, amber).help(apart.join("\n")));
    }
    pills
}

/// How many of the criteria are met.
fn criteria(theme: &Theme, state: &MissionState<'_>) -> Option<El> {
    let sum = Tally::of(&state.mission.acceptance, &state.stale_criteria)?;
    let words = short(sum);
    let Tally {
        met, stale, active, ..
    } = sum;
    let help = if stale > 0 {
        format!(
            "{met} of {active} active acceptance criteria verified at current HEAD; {stale} stale after new PR commits"
        )
    } else {
        format!("{met} of {active} active acceptance criteria passing")
    };
    let pill = if stale > 0 {
        tinted_code(theme, words, Tone::amber(theme))
    } else if met == active && active > 0 {
        tinted_code(theme, words, Tone::green(theme))
    } else {
        code(theme, words, theme.p.text_dim)
    };
    Some(pill.help(help))
}

/// "AC 3/5 · 1 stale".
fn short(sum: Tally) -> String {
    let Tally {
        met, stale, active, ..
    } = sum;
    if stale > 0 {
        format!("AC {met}/{active} · {stale} stale")
    } else {
        format!("AC {met}/{active}")
    }
}

fn amendments(theme: &Theme, mission: &Mission) -> Option<El> {
    let count = mission.pending_amendments().count();
    (count > 0).then(|| {
        tag(theme, counted(count, "amendment"), Tone::amber(theme))
            .help("Pending plan amendment awaiting your approval in the right rail")
    })
}

fn waves(app: &AppState, theme: &Theme, mission: &Mission) -> Option<El> {
    if !dag::has_parallel_waves(&mission.stages) {
        return None;
    }
    let waves = dag::waves(&mission.stages).len();
    let most = app.settings().missions.max_parallel();
    let help = format!(
        "Stages are grouped into {} (up to {most} non-overlapping stages in parallel)",
        counted(waves, "Wave")
    );
    let words = format!("{} · parallel", counted(waves, "wave"));
    Some(code(theme, words, theme.p.text_dim).help(help))
}

fn assumed(app: &AppState, theme: &Theme, mission: &Mission, layer: &mut Vec<El>) -> Option<El> {
    let p = &theme.p;
    let all = &mission.agent_defaults;
    if all.is_empty() {
        return None;
    }
    let peek = Peek::Assumed(mission.id);
    let is_open = app.peeks(peek);
    let words = format!("{} assumed", all.len());
    let button = pressable(
        theme,
        "assumed-button".to_owned(),
        words.clone(),
        move |app, _| app.missions_mut().press_peek(peek),
    )
    .expanded(is_open)
    .px(6.0)
    .py(2.0)
    .radius(radius::SM)
    .fill(p.card_hover.color())
    .child(theme.text(words, TypeRole::Micro, p.text_dim));
    let content = || {
        note(theme, 320.0)
            .child(label(theme, "ASSUMED BY MATE · NOT YET DECIDED"))
            .children(all.iter().map(|each| bullet(theme, each, p.text)))
    };
    let of = (peek, "assumed", "Assumed by the mate", is_open);
    Some(peeking(theme, of, button, content, layer))
}

/// The mission's goal, how it runs, its sync to Linear, and its canvas.
fn details(
    app: &AppState,
    theme: &Theme,
    state: &MissionState<'_>,
    chat: &Subject,
    layer: &mut Vec<El>,
) -> El {
    let p = &theme.p;
    let mission = state.mission;
    let id = mission.id;
    let peek = Peek::Details(id);
    let is_open = app.peeks(peek);
    let button = Button::icon(&icons::SLIDERS, "Mission details")
        .key("bench-details-button")
        .help("Mission goal, autonomy, Linear sync, external thread, and blueprint refresh")
        .on_press(move |app: &mut AppState, _| app.missions_mut().press_peek(peek))
        .build(theme)
        .expanded(is_open);
    let content = || {
        let words = if canvas_of(state.board, mission) {
            "Refresh blueprint"
        } else {
            "Draw blueprint canvas"
        };
        let draw = Button::secondary(words)
            .leading(&icons::ARROW_CYCLE)
            .key("bench-draw")
            .disabled(app.is_sending(&Sending::PlanCanvas(id)))
            .on_press(move |app: &mut AppState, tx| {
                app.missions_mut().peek = None;
                app.ask_for_plan_canvas(id, tx);
            });
        let subject = chat.clone();
        let open = chat.can_open().then(|| {
            Button::secondary(open::label(chat.runtime))
                .leading(&icons::OPEN_OUT)
                .key("bench-open")
                .on_press(move |app: &mut AppState, tx| {
                    app.missions_mut().peek = None;
                    app.open_in_runtime(&subject, tx);
                })
                .build(theme)
        });
        let goal = theme.text(&mission.goal, TypeRole::Body, p.text);
        note(theme, 360.0)
            .gap(8.0)
            .child(label(theme, "MISSION DETAILS"))
            .child(goal.wrap())
            .child(small(theme, overview::how_it_runs(mission), p.text_dim))
            .children(overview::linear(theme, state.board, mission))
            .child(rule(theme))
            .child(row().gap(8.0).child(draw.build(theme)).children(open))
    };
    let of = (peek, "bench-details", "Mission details", is_open);
    peeking(theme, of, button, content, layer).shrink_by(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn criteria_met_on_an_older_commit_are_counted_apart() {
        let sum = Tally {
            met: 2,
            stale: 0,
            active: 3,
            replaced: 1,
        };
        assert_eq!(short(sum), "AC 2/3");
        let older = Tally {
            met: 1,
            stale: 1,
            ..sum
        };
        assert_eq!(short(older), "AC 1/3 · 1 stale");
    }
}
