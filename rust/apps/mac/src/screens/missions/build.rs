//! The plan being built: where each stage's card, pull request and proof stand, and the Continue a paused mission waits
//! for. Merging stays with the user.

use std::collections::BTreeMap;

use clawban_domain::board::Board;
use clawban_domain::mission::build::{NextWave, StageStatus, next_wave, pull_request, statuses};
use clawban_domain::mission::dispatch::MaxParallel;
use clawban_domain::mission::plan::{MissionStage, stage_tag as stage_name};
use clawban_domain::mission::proof::{open_head, short_sha, stale_acceptance};
use clawban_domain::mission::site::Site;
use clawban_domain::mission::step::MissionEvent;
use clawban_domain::mission::validator::NoRepo;
use clawban_domain::mission::{Mission, build, dag};
use clawban_domain::pr::PullRequestRef;
use clawban_engine::query::{Seen, View};
use clawban_kit::theme::Theme;
use clawban_kit::tokens::{MEDIUM, SEMIBOLD, TypeRole, radius};
use clawban_kit::ui::{Button, PopoverTrigger, icons, popover};
use rune::{El, ScrollSpec, col, el, row};

use super::parts::{Tone, card, pressable, small, small_glyph, stage_tag, tag, tinted};
use super::state::Peek;
use super::{amendments, plan_facts, stages};
use crate::shell::state::AppState;

/// The tallest a stage's proof gets before it scrolls.
const PROOF_HEIGHT: f32 = 260.0;

/// What a mission's rules look at on its board. Nothing is started from it.
fn site<'a>(view: &'a View, board: &'a Board, seen: Seen<'a>) -> Site<'a> {
    Site {
        board,
        cards: view.all_cards().on(board.id),
        pulls: seen.pulls,
        starting: seen.starting,
        max_parallel: MaxParallel::default(),
        repo: &NoRepo,
        now: seen.now,
        seed: [0; 16],
    }
}

/// How far each stage of a mission is, and which proof is out of date.
pub struct Standing<'a> {
    statuses: Vec<StageStatus>,
    pulls: Vec<Option<&'a PullRequestRef>>,
    /// "abc1234 → def5678" for each stage with commits newer than its proof.
    pub stale: Vec<Option<String>>,
    /// The same for the criteria, by id in capitals.
    pub stale_criteria: BTreeMap<String, String>,
}

impl<'a> Standing<'a> {
    pub fn of(view: &'a View, board: &'a Board, mission: &Mission, seen: Seen<'a>) -> Self {
        let site = site(view, board, seen);
        let card_of = |stage: &MissionStage| build::stage_card(stage, &site);
        let stages = mission.stages.iter();
        let stale = stages.map(|stage| stage.stale_diff(open_head(stage, card_of(stage), &site)));
        let pulls = mission.stages.iter().map(|s| pull_request(card_of(s)));
        Self {
            statuses: statuses(mission, &site),
            pulls: pulls.collect(),
            stale: stale.collect(),
            stale_criteria: stale_acceptance(mission, &site),
        }
    }
}

pub fn view(
    app: &AppState,
    theme: &Theme,
    (on, board, mission): (&View, &Board, &Mission),
    layer: &mut Vec<El>,
) -> El {
    let p = &theme.p;
    let standing = Standing::of(on, board, mission, app.seen_here());
    let waiting = mission.pending_amendments().count();
    let pending = (waiting > 0).then(|| {
        let s = if waiting == 1 { "" } else { "s" };
        tag(
            theme,
            format!("{waiting} amendment{s} pending"),
            Tone::amber(theme),
        )
    });
    let frozen = plan_facts::digest_chip(app, theme, mission, layer).map(|chip| {
        row()
            .w_full()
            .center_y()
            .gap(6.0)
            .child(chip)
            .child(el().grow(1.0).min_w(4.0))
            .children(pending)
    });
    let scoping = plan_facts::scoping(app, theme, mission, layer);
    let waves = stages::waves(theme, mission, 5.0, |at, stage, wave| {
        line(app, theme, mission, (at, stage, wave), &standing, layer)
    });
    let next = if mission.is_replanning() {
        let style = theme.t.font_weight(TypeRole::Meta, MEDIUM);
        Some(
            row()
                .center_y()
                .gap(5.0)
                .child(small_glyph(
                    theme,
                    &icons::BUBBLE_QUESTION_FILL,
                    p.amber_text,
                ))
                .child(theme.styled("Waiting on your decision", style, p.amber_text)),
        )
    } else {
        next_wave(mission, &standing.statuses).map(|wave| {
            let most = app.settings().missions.max_parallel().to_string();
            continue_row(theme, (board, mission), &wave, &standing.statuses, &most)
        })
    };
    card(theme)
        .key("build")
        .role("group")
        .label(format!("Building {}", mission.title))
        .gap(8.0)
        .padding(10.0)
        .children(frozen)
        .children(scoping)
        .child(waves)
        .children(plan_facts::acceptance(
            theme,
            &mission.acceptance,
            &standing.stale_criteria,
        ))
        .children(amendments::drawer(app, theme, board.id, mission))
        .children(next)
}

const fn status_tone(theme: &Theme, status: StageStatus) -> Tone {
    match status {
        StageStatus::Merged => Tone::green(theme),
        StageStatus::PrOpen => Tone::plain(theme.p.accent),
        StageStatus::Working => Tone::amber(theme),
        StageStatus::NotStarted => Tone::faint(theme),
    }
}

fn line(
    app: &AppState,
    theme: &Theme,
    mission: &Mission,
    (at, stage, wave): (usize, &MissionStage, Option<usize>),
    standing: &Standing<'_>,
    layer: &mut Vec<El>,
) -> El {
    let p = &theme.p;
    let status = standing.statuses[at];
    let stale = standing.stale[at].as_deref();
    let name = stage_name(at);
    let mut proof = stage
        .shown_proof()
        .map(|_| proof_badge(app, theme, (&name, stage), stale, layer));
    let beside = if proof.is_none() && status.has_delivered() {
        Some(theme.text("no proof", TypeRole::Micro, p.red_text))
    } else if stale.is_none() {
        proof.take()
    } else {
        None
    };
    let title = theme
        .text(&stage.title, TypeRole::Body, p.text)
        .truncate()
        .help_when_truncated(&stage.title)
        .grow(1.0)
        .min_w(0.0);
    let face = row()
        .w_full()
        .center_y()
        .gap(6.0)
        .children(wave.map(|wave| stages::wave_badge(theme, wave)))
        .child(stage_tag(theme, &name))
        .child(title)
        .children(stages::size_badge(theme, stage))
        .children(standing.pulls[at].map(|pull| pull_link(theme, pull)))
        .children(beside)
        .child(tag(theme, status.label(), status_tone(theme, status)));
    col()
        .w_full()
        .gap(3.0)
        .role("group")
        .label(format!("{name}, {}: {}", status.label(), stage.title))
        .child(face)
        .children(stages::dependencies(theme, mission, at, stage, wave))
        .children(proof.map(|badge| row().pl(stages::inset(wave)).child(badge)))
}

/// "#482 ↗".
fn pull_link(theme: &Theme, pull: &PullRequestRef) -> El {
    let url = pull.url.clone();
    let label = format!("Open PR #{}", pull.number);
    pressable(theme, format!("stage-pr-{url}"), label.clone(), {
        let url = url.clone();
        move |app, tx| app.open_pull_request_by_settings(&url, tx)
    })
    .help(format!("{label}\n{url}"))
    .gap(2.0)
    .shrink_by(0.0)
    .child(theme.text(format!("#{}", pull.number), TypeRole::Mono, theme.p.accent))
    .child(small_glyph(theme, &icons::ARROW_UP_RIGHT, theme.p.accent))
}

/// "✓ proof", or how far the pull request went on after it. Pressing it shows what was proven.
pub fn proof_badge(
    app: &AppState,
    theme: &Theme,
    (name, stage): (&str, &MissionStage),
    stale: Option<&str>,
    layer: &mut Vec<El>,
) -> El {
    let Some(proof) = stage.shown_proof() else {
        return el();
    };
    let text = &proof.text;
    let help = match stale {
        Some(diff) => {
            format!("Proof stale ({diff}): commits were pushed after proof was recorded. {text}")
        }
        None if stage.proof_from_pr() => format!("From the PR description. {text}"),
        None => format!("Recorded by the mate. {text}"),
    };
    let tone = if stale.is_some() {
        Tone::amber(theme)
    } else {
        Tone::green(theme)
    };
    let (icon, word) = if stale.is_some() {
        (&icons::WARNING_FILL, "Proof stale")
    } else {
        (&icons::CHECKMARK, "proof")
    };
    let label = stale.map_or_else(
        || format!("{name} proof"),
        |diff| format!("{name} proof stale, {diff}"),
    );
    let peek = Peek::Proof(stage.id);
    let key = format!("proof-{}", stage.id);
    let is_open = app.peeks(peek);
    let button = pressable(theme, format!("{key}-button"), label, move |app, _| {
        app.missions_mut().press_peek(peek);
    })
    .expanded(is_open)
    .help(help)
    .gap(4.0)
    .shrink_by(0.0)
    .child(small_glyph(theme, icon, tone.ink))
    .child(theme.text(word, TypeRole::Micro, tone.ink));
    let button = match stale {
        Some(diff) => button
            .px(6.0)
            .py(2.0)
            .fill(tone.fill.faded(if theme.p.dark { 0.14 } else { 0.11 }))
            .border(0.75, tone.fill.faded(0.42))
            .child(theme.text(diff, TypeRole::Mono, tone.ink)),
        None => button,
    };
    let content = || proof_card(theme, (name, stage), stale);
    popover(
        theme,
        PopoverTrigger {
            key: &key,
            label: "Proof",
            open: is_open,
            button,
        },
        content,
        |app: &mut AppState, _| app.missions_mut().peek = None,
        layer,
    )
    .shrink_by(0.0)
}

fn proof_card(theme: &Theme, (name, stage): (&str, &MissionStage), stale: Option<&str>) -> El {
    let p = &theme.p;
    let from = if stage.proof_from_pr() {
        "from the PR description"
    } else {
        "recorded by the mate"
    };
    let sha = stage.proof_sha().filter(|sha| !sha.is_empty());
    let sha = sha.map(|sha| format!(" · {}", short_sha(sha)));
    let title = format!("{name} proof · {from}{}", sha.unwrap_or_default());
    let style = theme.t.font_weight(TypeRole::Meta, SEMIBOLD);
    let warning = stale.map(|diff| {
        let amber = Tone::amber(theme);
        let words = format!("Proof stale ({diff}) — commits pushed after proof was recorded.");
        let line = row()
            .w_full()
            .gap(5.0)
            .child(small_glyph(theme, &icons::WARNING_FILL, amber.ink).mt(2.0))
            .child(small(theme, words, amber.ink).shrink().min_w(0.0));
        tinted(amber, if p.dark { 0.12 } else { 0.09 }, 0.35)
            .py(5.0)
            .child(line)
    });
    let text = stage.shown_proof().map_or("", |proof| &proof.text);
    let text = theme
        .text(text, TypeRole::Body, p.text)
        .wrap()
        .selectable(true);
    col()
        .w(360.0)
        .gap(6.0)
        .padding(12.0)
        .radius(radius::LG)
        .child(theme.styled(title, style, p.text_dim).wrap())
        .children(warning)
        .child(
            col()
                .key("proof-text")
                .w_full()
                .max_h(PROOF_HEIGHT)
                .scroll(ScrollSpec::default())
                .child(text),
        )
}

/// "S1, S2".
fn tags(stages: impl IntoIterator<Item = usize>) -> String {
    let tags: Vec<_> = stages.into_iter().map(stage_name).collect();
    tags.join(", ")
}

/// What a wave waits for, as its line says it.
struct Waits {
    /// What it builds on that hasn't merged.
    unmerged: String,
    is_many: bool,
    /// The stages of it that wait for nothing, and the others.
    ready: String,
    rest: String,
}

impl Waits {
    fn of(mission: &Mission, wave: &NextWave, statuses: &[StageStatus]) -> Self {
        let is_merged = |at: &usize| statuses[*at] == StageStatus::Merged;
        let before: Vec<_> = wave
            .prerequisites
            .iter()
            .filter(|at| !is_merged(at))
            .collect();
        let (ready, rest): (Vec<_>, Vec<_>) = wave.stages.iter().partition(|at| {
            dag::prerequisites(&mission.stages, **at)
                .iter()
                .all(is_merged)
        });
        Self {
            is_many: before.len() > 1,
            unmerged: tags(before.into_iter().copied()),
            ready: tags(ready),
            rest: tags(rest),
        }
    }

    const fn merge(&self) -> &'static str {
        if self.is_many { "merge" } else { "merges" }
    }
}

/// The user pressed Continue for this wave already.
fn authorized(wave: &NextWave, waits: &Waits, most: &str) -> String {
    let label = tags(wave.stages.iter().copied());
    let (unmerged, merge) = (&waits.unmerged, waits.merge());
    if !wave.is_shared() {
        let asked = format!("Asked the mate to start {label}");
        return if unmerged.is_empty() {
            format!("{asked}.")
        } else {
            format!("{asked}; it starts after {unmerged} {merge}.")
        };
    }
    let wave = format!("Authorized Wave {} ({label})", wave.number);
    if unmerged.is_empty() {
        format!("{wave} — up to {most} run in parallel; remaining slots refill as siblings merge.")
    } else if waits.ready.is_empty() {
        format!("{wave}; starts after {unmerged} {merge}.")
    } else {
        let ready = &waits.ready;
        format!("{wave} — {ready} can start now; remaining stages wait on {unmerged} to merge.")
    }
}

/// What pressing Continue starts at once, and what of it waits. `None` when all of it starts.
fn starts(wave: &NextWave, waits: &Waits) -> Option<String> {
    let (unmerged, merge) = (&waits.unmerged, waits.merge());
    if unmerged.is_empty() {
        return None;
    }
    let label = tags(wave.stages.iter().copied());
    Some(if !wave.is_shared() {
        let once = if waits.is_many {
            "those PRs merge"
        } else {
            "that PR is merged"
        };
        format!("{label} builds on {unmerged}, so it starts once {once}.")
    } else if waits.ready.is_empty() {
        let number = wave.number;
        format!(
            "One Continue authorizes all of Wave {number} ({label}); starts once {unmerged} {merge}."
        )
    } else {
        format!(
            "One Continue authorizes all of Wave {}: {} starts immediately; {} starts once {unmerged} {merge}.",
            wave.number, waits.ready, waits.rest
        )
    })
}

fn continue_row(
    theme: &Theme,
    (board, mission): (&Board, &Mission),
    wave: &NextWave,
    statuses: &[StageStatus],
    most: &str,
) -> El {
    let p = &theme.p;
    let waits = Waits::of(mission, wave, statuses);
    if !wave.needs_continue {
        return small(theme, authorized(wave, &waits, most), p.text_dim);
    }
    let label = tags(wave.stages.iter().copied());
    let title = if wave.is_shared() {
        format!("Continue to Wave {} ({label})", wave.number)
    } else {
        format!("Continue to {label}")
    };
    // A change to the plan is settled first.
    let button = if mission.pending_amendments().next().is_some() {
        Button::secondary(title)
    } else {
        Button::primary(title)
    };
    let at = (board.id, mission.id);
    let button = button
        .key("continue-build")
        .on_press(move |app: &mut AppState, tx| {
            app.step_a_mission(at, MissionEvent::ContinuePressed { target: None }, tx);
        });
    let about = starts(wave, &waits).map(|words| small(theme, words, p.text_dim));
    col()
        .w_full()
        .gap(4.0)
        .child(row().child(button.build(theme)))
        .children(about)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wave(stages: &[usize]) -> NextWave {
        NextWave {
            number: 2,
            stages: stages.to_vec(),
            size: stages.len(),
            prerequisites: Vec::new(),
            is_unblocked: false,
            needs_continue: true,
        }
    }

    fn waits(unmerged: &str, is_many: bool, ready: &str, rest: &str) -> Waits {
        Waits {
            unmerged: unmerged.to_owned(),
            is_many,
            ready: ready.to_owned(),
            rest: rest.to_owned(),
        }
    }

    #[test]
    fn a_wave_says_what_starts_and_what_waits() {
        let (both, one) = (wave(&[1, 2]), wave(&[1]));
        assert_eq!(
            authorized(&both, &waits("", false, "S2, S3", ""), "3"),
            "Authorized Wave 2 (S2, S3) — up to 3 run in parallel; remaining slots refill as siblings merge."
        );
        assert_eq!(
            authorized(&both, &waits("S1", false, "S2", "S3"), "3"),
            "Authorized Wave 2 (S2, S3) — S2 can start now; remaining stages wait on S1 to merge."
        );
        assert_eq!(
            authorized(&both, &waits("S1, S4", true, "", "S2, S3"), "3"),
            "Authorized Wave 2 (S2, S3); starts after S1, S4 merge."
        );
        assert_eq!(
            authorized(&one, &waits("S1", false, "", "S2"), "3"),
            "Asked the mate to start S2; it starts after S1 merges."
        );
        assert_eq!(starts(&both, &waits("", false, "S2, S3", "")), None);
        assert_eq!(
            starts(&both, &waits("S1", false, "S2", "S3")).as_deref(),
            Some(
                "One Continue authorizes all of Wave 2: S2 starts immediately; S3 starts once S1 merges."
            )
        );
        assert_eq!(
            starts(&both, &waits("S1", false, "", "S2, S3")).as_deref(),
            Some("One Continue authorizes all of Wave 2 (S2, S3); starts once S1 merges.")
        );
        assert_eq!(
            starts(&one, &waits("S1", false, "", "S2")).as_deref(),
            Some("S2 builds on S1, so it starts once that PR is merged.")
        );
    }
}
