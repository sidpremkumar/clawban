//! What the plan's reviewer made of it: a verdict, one for each of the five lenses, and where these disagree.

use clawban_domain::mission::Mission;
use clawban_domain::mission::review::{LensVerdict, MissionReview, MissionVerdict, ReviewLens};
use clawban_kit::theme::Theme;
use clawban_kit::tokens::{BOLD, MEDIUM, SEMIBOLD, TypeRole, radius};
use clawban_kit::ui::Button;
use clawban_kit::ui::icons::{self, glyph};
use rune::{El, Icon, col, el, row};

use super::parts::{
    Tone, bullet, label, labelled, pressable, small, small_glyph, strong_tag, tag, tinted,
};
use crate::shell::state::AppState;

const fn verdict_icon(verdict: MissionVerdict) -> &'static Icon {
    match verdict {
        MissionVerdict::Pass => &icons::CHECK_CIRCLE_FILL,
        MissionVerdict::NeedsWork => &icons::WARNING_FILL,
        MissionVerdict::Blocked => &icons::XMARK_OCTAGON_FILL,
    }
}

const fn lens_icon(lens: ReviewLens) -> &'static Icon {
    match lens {
        ReviewLens::Product => &icons::MISSION,
        ReviewLens::Architecture => &icons::STACK,
        ReviewLens::Design => &icons::PALETTE,
        ReviewLens::DevEx => &icons::WRENCH,
        ReviewLens::Security => &icons::SHIELD_FILL,
    }
}

/// The review that counts for the plan as it is now. One of an earlier plan only does while it blocks.
pub fn current(mission: &Mission) -> Option<&MissionReview> {
    let review = mission.review.as_ref()?;
    let counts = mission.is_reviewed() || review.effective_verdict() == MissionVerdict::Blocked;
    counts.then_some(review)
}

pub fn view(app: &AppState, theme: &Theme, mission: &Mission, review: &MissionReview) -> El {
    let p = &theme.p;
    let lenses = review.ordered_lenses();
    let mut title = format!("REVIEW BY THE {}", review.by.shown().to_uppercase());
    if let Some(revision) = review.plan_revision.or(mission.plan_revision) {
        title = format!("{title} · REV {revision}");
    }
    let verdict = review.effective_verdict();
    let rolled_up = (verdict != review.verdict).then(|| {
        let words = format!("rolled up from {}", review.verdict.label());
        tag(theme, words, Tone::verdict(theme, verdict))
    });
    let style = theme.t.font_weight(TypeRole::Body, MEDIUM);
    let summary = theme
        .styled(&review.summary, style, p.text)
        .wrap()
        .selectable(true);
    let by_lens = (!lenses.is_empty()).then(|| by_lens(app, theme, mission, review, &lenses));
    let disagreements =
        (!review.disagreements.is_empty()).then(|| disagreements(theme, &review.disagreements));
    let findings = (!review.findings.is_empty()).then(|| {
        let heading = (!lenses.is_empty()).then(|| label(theme, "GENERAL FINDINGS"));
        let findings = review.findings.iter();
        col()
            .w_full()
            .gap(3.0)
            .children(heading)
            .children(findings.map(|finding| bullet(theme, finding, p.text_dim)))
    });
    col()
        .key("plan-review")
        .role("group")
        .label(format!("Plan review: {}", verdict.label()))
        .w_full()
        .gap(7.0)
        .child(labelled(theme, title, rolled_up))
        .child(summary)
        .children(by_lens)
        .children(disagreements)
        .children(findings)
}

fn by_lens(
    app: &AppState,
    theme: &Theme,
    mission: &Mission,
    review: &MissionReview,
    lenses: &[&LensVerdict],
) -> El {
    let on = app
        .missions()
        .and_then(|missions| missions.lens(mission.id, review));
    let chips = lenses.iter().map(|lens| {
        chip(theme, lens, on == Some(lens.lens), {
            let (id, review, lens) = (mission.id, review.clone(), lens.lens);
            move |app: &mut AppState| app.missions_mut().press_lens(id, &review, lens)
        })
    });
    let shown = lenses.iter().find(|lens| Some(lens.lens) == on);
    let detail = shown.map_or_else(
        || {
            theme.text(
                "Click any lens chip to inspect its summary and findings.",
                TypeRole::Micro,
                theme.p.text_faint,
            )
        },
        |lens| {
            let (id, review, which) = (mission.id, review.clone(), lens.lens);
            let close = move |app: &mut AppState| {
                app.missions_mut().press_lens(id, &review, which);
            };
            details(theme, lens, close)
        },
    );
    col()
        .w_full()
        .gap(6.0)
        .child(row().w_full().gap(4.0).children(chips))
        .child(detail)
}

fn chip(
    theme: &Theme,
    lens: &LensVerdict,
    is_on: bool,
    press: impl Fn(&mut AppState) + 'static,
) -> El {
    let p = &theme.p;
    let tone = Tone::verdict(theme, lens.verdict);
    let weight = if is_on { BOLD } else { SEMIBOLD };
    let style = theme.t.font_weight(TypeRole::Micro, weight);
    let (width, border) = if is_on {
        (1.25, p.selection_border.color())
    } else {
        (0.75, tone.fill.faded(0.32))
    };
    let (name, verdict) = (lens.lens.label(), lens.verdict.label());
    pressable(
        theme,
        format!("lens-{}", lens.lens.as_str()),
        format!("{name}: {verdict}"),
        move |app, _| press(app),
    )
    .a11y_selected(is_on)
    .expanded(is_on)
    .help(format!("{name}: {verdict} — {}", lens.summary))
    .grow(1.0)
    .min_w(0.0)
    .center()
    .gap(3.0)
    .px(4.0)
    .py(4.0)
    .radius(radius::MD)
    .fill(tone.fill.faded(if is_on { 0.20 } else { 0.10 }))
    .border(width, border)
    .child(small_glyph(theme, verdict_icon(lens.verdict), tone.ink))
    .child(
        theme
            .styled(
                lens.lens.short_label(),
                style,
                if is_on { p.text } else { tone.ink },
            )
            .truncate()
            .shrink()
            .min_w(0.0),
    )
}

fn details(theme: &Theme, lens: &LensVerdict, close: impl Fn(&mut AppState) + 'static) -> El {
    let p = &theme.p;
    let tone = Tone::verdict(theme, lens.verdict);
    let close = Button::icon(&icons::XMARK, "Collapse lens findings")
        .key("lens-close")
        .on_press(move |app: &mut AppState, _| close(app));
    let heading = row()
        .w_full()
        .center_y()
        .gap(6.0)
        .child(small_glyph(theme, lens_icon(lens.lens), tone.ink))
        .child(theme.strong(lens.lens.label(), TypeRole::Meta, p.text))
        .child(strong_tag(theme, lens.verdict.label(), tone))
        .child(el().grow(1.0))
        .child(close.build(theme));
    let style = theme.t.font_weight(TypeRole::Meta, MEDIUM);
    let summary = theme
        .styled(&lens.summary, style, p.text)
        .wrap()
        .selectable(true);
    let findings = if lens.findings.is_empty() {
        small(theme, "No issues raised for this lens.", p.text_faint)
    } else {
        let findings = lens.findings.iter();
        col()
            .w_full()
            .gap(3.0)
            .children(findings.map(|finding| bullet(theme, finding, p.text_dim)))
    };
    tinted(tone, 0.08, 0.35)
        .role("group")
        .label(lens.lens.label())
        .child(heading)
        .child(summary)
        .child(findings)
}

fn disagreements(theme: &Theme, all: &[String]) -> El {
    let p = &theme.p;
    let amber = Tone::amber(theme);
    let style = theme.t.font_weight(TypeRole::Micro, BOLD);
    let words = format!("LENS DISAGREEMENTS · {}", all.len());
    let heading = row()
        .center_y()
        .gap(5.0)
        .child(glyph(
            theme,
            &icons::COLUMN_WIDEN,
            TypeRole::Micro,
            amber.ink,
        ))
        .child(theme.styled(words, style, amber.ink));
    tinted(amber, if p.dark { 0.10 } else { 0.08 }, 0.42)
        .gap(4.0)
        .child(heading)
        .children(all.iter().map(|each| bullet(theme, each, p.text)))
}
