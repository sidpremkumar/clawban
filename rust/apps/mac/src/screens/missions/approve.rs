//! The plan the user is asked to approve: its stages in waves, what its reviewer made of it, and the checks that close
//! the mission. Approving makes one card for each stage.

use std::collections::BTreeMap;

use clawban_domain::board::Board;
use clawban_domain::mission::plan::stage_tag as stage_name;
use clawban_domain::mission::review::MissionVerdict;
use clawban_domain::mission::step::MissionEvent;
use clawban_domain::mission::{Mission, dag};
use clawban_kit::theme::Theme;
use clawban_kit::tokens::{SEMIBOLD, TypeRole};
use clawban_kit::ui::{Button, Field, icons};
use rune::{El, TextEdit, Tx, col, el, row};

use super::parts::{
    Tone, card, code, label, small, small_glyph, stage_tag, strong_tag, tag, text_button, tinted,
};
use super::state::{Ask, flip};
use super::{plan_facts, review, stages};
use crate::shell::state::AppState;

/// What the minion is waited for, or did.
struct Standing {
    has_minion: bool,
    can_approve: bool,
    /// Only its review is missing.
    waits: bool,
    verdict: Option<MissionVerdict>,
    is_running: bool,
    revision: u32,
}

impl Standing {
    fn of(board: &Board, mission: &Mission) -> Self {
        let has_minion = board.minion.is_some();
        let verdict = mission.review.as_ref().map(|r| r.effective_verdict());
        let counts = |v: &MissionVerdict| mission.is_reviewed() || *v == MissionVerdict::Blocked;
        Self {
            has_minion,
            can_approve: mission.check_approval(has_minion, false).is_ok(),
            waits: mission.awaits_review(has_minion),
            verdict: verdict.filter(counts),
            is_running: mission.review_requested_at.is_some(),
            revision: mission.plan_revision.unwrap_or(1),
        }
    }

    fn is_blocked(&self) -> bool {
        self.verdict == Some(MissionVerdict::Blocked)
    }

    fn chip(&self, theme: &Theme) -> El {
        if let Some(verdict) = self.verdict {
            return strong_tag(theme, verdict.label(), Tone::verdict(theme, verdict));
        }
        let words = match (self.is_running, self.waits) {
            (true, _) => "Review running…",
            (false, true) => "Awaiting review",
            (false, false) => "Not reviewed",
        };
        if self.waits {
            tag(theme, words, Tone::amber(theme))
        } else {
            label(theme, words)
        }
    }

    fn footnote(&self, is_linear: bool) -> &'static str {
        if self.is_blocked() {
            "The review blocked this plan. Keep planning to fix it."
        } else if self.waits {
            "Waiting for the minion's 5-lens review to unlock Approve, or use Approve anyway to proceed now."
        } else if is_linear {
            "The cards sync to Linear as issues. Merging stays your call."
        } else {
            "Merging stays your call."
        }
    }
}

pub fn view(
    app: &AppState,
    theme: &Theme,
    board: &Board,
    mission: &Mission,
    has_canvas_beside: bool,
    layer: &mut Vec<El>,
) -> El {
    let p = &theme.p;
    let standing = Standing::of(board, mission);
    let revision = mission.plan_revision;
    let revision = revision.map(|n| code(theme, format!("rev {n}"), p.text_faint));
    let heading = row()
        .w_full()
        .center_y()
        .gap(6.0)
        .child(
            theme
                .text("Approve the plan?", TypeRole::Title, p.text)
                .role("heading"),
        )
        .children(revision)
        .child(el().grow(1.0))
        .child(standing.chip(theme));
    let reviewed = mission
        .review
        .as_ref()
        .filter(|_| standing.verdict.is_some());
    let review = match reviewed {
        Some(found) => Some(review::view(app, theme, mission, found)),
        None => standing.waits.then(|| pending(theme, &standing)),
    };
    let assumed = mission.agent_defaults.len();
    let assumed = (assumed > 0).then(|| {
        let are = if assumed == 1 { " is" } else { "s are" };
        let words =
            format!("{assumed} thing{are} still assumed, not decided. Approving accepts them.");
        small(theme, words, p.amber_text)
    });
    card(theme)
        .key("approve-plan")
        .role("group")
        .label(format!("Approve the plan of {}", mission.title))
        .child(heading)
        .children(plan(app, theme, board, mission, has_canvas_beside))
        .children(review)
        .child(label(theme, stages_title(app, mission)))
        .child(stages::waves(theme, mission, 4.0, |at, stage, wave| {
            let wave_badge = wave.map(|wave| stages::wave_badge(theme, wave));
            let line = row()
                .w_full()
                .items_start()
                .gap(6.0)
                .children(wave_badge)
                .child(stage_tag(theme, stage_name(at)).mt(1.0))
                .child(
                    theme
                        .text(&stage.title, TypeRole::Body, p.text)
                        .wrap()
                        .grow(1.0)
                        .min_w(0.0),
                )
                .children(stages::size_badge(theme, stage));
            let needs = stages::dependencies(theme, mission, at, stage, wave);
            col().w_full().gap(3.0).child(line).children(needs)
        }))
        .children(plan_facts::scoping(app, theme, mission, layer))
        .children(plan_facts::acceptance(
            theme,
            &mission.acceptance,
            &BTreeMap::new(),
        ))
        .child(
            col()
                .w_full()
                .gap(4.0)
                .child(label(theme, "THEN CLOSING CHECKS"))
                .child(small(theme, closing_checks(), p.text_dim)),
        )
        .children(assumed)
        .child(note(app, theme, board, mission))
        .child(acts(theme, board, mission, &standing))
        .child(small(
            theme,
            standing.footnote(board.linear.is_some()),
            p.text_dim,
        ))
}

/// "Performance sweep · Bug sweep".
fn closing_checks() -> String {
    use clawban_domain::mission::checks::CheckKind;
    let names: Vec<_> = CheckKind::ALL.iter().map(|kind| kind.label()).collect();
    names.join(" · ")
}

fn stages_title(app: &AppState, mission: &Mission) -> String {
    if !dag::has_parallel_waves(&mission.stages) {
        return "STAGES · ONE CARD AND ONE PR EACH".to_owned();
    }
    let waves = dag::waves(&mission.stages).len();
    let most = app.settings().missions.max_parallel();
    format!("STAGES · {waves} WAVES · UP TO {most} IN PARALLEL")
}

/// The plan in a few lines, and all of it when asked.
fn plan(
    app: &AppState,
    theme: &Theme,
    board: &Board,
    mission: &Mission,
    has_canvas_beside: bool,
) -> Option<El> {
    let p = &theme.p;
    let plan = mission.plan.as_ref().filter(|plan| !plan.is_empty())?;
    let id = mission.id;
    let is_whole = app
        .missions()
        .is_some_and(|missions| missions.whole_plans.contains(&id));
    let text = theme
        .text(plan, TypeRole::Body, p.text_dim)
        .wrap()
        .selectable(true);
    let text = if is_whole { text } else { text.max_lines(3) };
    let canvas = mission.canvas_id.as_ref();
    let canvas = canvas.and_then(|id| board.canvases.iter().find(|c| c.id == *id));
    let open = canvas.filter(|_| !has_canvas_beside).map(|canvas| {
        text_button(
            theme,
            ("open-workbench".to_owned(), "Open Workbench"),
            p.accent,
            move |app, tx| app.open_workbench(id, tx),
        )
        .help(format!("Open \"{}\" in Mission Workbench", canvas.title))
    });
    let more = if is_whole { "Less" } else { "Show all" };
    let more = text_button(
        theme,
        ("whole-plan".to_owned(), more),
        p.text_faint,
        move |app, _| flip(&mut app.missions_mut().whole_plans, id),
    )
    .expanded(is_whole);
    let links = row().gap(10.0).children(open).child(more);
    Some(col().w_full().gap(6.0).child(text).child(links))
}

/// The review hasn't come yet.
fn pending(theme: &Theme, standing: &Standing) -> El {
    let p = &theme.p;
    let revision = standing.revision;
    let (icon, words) = if standing.is_running {
        (
            &icons::HOURGLASS,
            format!("Waiting for the minion's 5-lens review (rev {revision})…"),
        )
    } else {
        (
            &icons::CLOCK,
            format!("Minion review pending for rev {revision}"),
        )
    };
    let style = theme.t.font_weight(TypeRole::Meta, SEMIBOLD);
    let heading = row()
        .w_full()
        .gap(6.0)
        .child(small_glyph(theme, icon, p.amber_text).mt(2.0))
        .child(
            theme
                .styled(words, style, p.amber_text)
                .wrap()
                .shrink()
                .min_w(0.0),
        );
    let about = "Primary Approve unlocks automatically once Product, Arch, Design, DevEx, and Security report. Use \
                 Approve anyway below if you want to skip waiting.";
    let fill = if p.dark { 0.09 } else { 0.07 };
    tinted(Tone::amber(theme), fill, 0.35)
        .role("status")
        .child(heading)
        .child(small(theme, about, p.text_dim))
}

fn note(app: &AppState, theme: &Theme, board: &Board, mission: &Mission) -> El {
    let blank = TextEdit::default();
    let typed = app
        .missions()
        .and_then(|missions| missions.notes.get(&mission.id));
    let (id, at) = (mission.id, (board.id, mission.id));
    Field::new("What's missing", typed.unwrap_or(&blank))
        .placeholder("What's missing? (for Keep planning)")
        .key("plan-note")
        .on_edit(move |app: &mut AppState| app.missions_mut().notes.entry(id).or_default())
        .on_submit(move |app: &mut AppState, tx| app.keep_planning(at, tx))
        .build(theme)
}

fn acts(theme: &Theme, board: &Board, mission: &Mission, standing: &Standing) -> El {
    let count = mission.stages.len();
    let s = if count == 1 { "" } else { "s" };
    let title = format!("Approve and make {count} card{s}");
    let help = if standing.is_blocked() {
        "Blocked by plan review. Keep planning to resolve.".to_owned()
    } else if standing.waits {
        let revision = standing.revision;
        format!("Waiting for the minion's 5-lens review on rev {revision}.")
    } else {
        title.clone()
    };
    let at = (board.id, mission.id);
    let approve = Button::primary(title)
        .key("approve")
        .disabled(!standing.can_approve)
        .help(help)
        .on_press(move |app: &mut AppState, tx: &mut Tx| {
            app.step_a_mission(at, MissionEvent::Approved { skip_review: false }, tx);
        });
    let keep = Button::secondary("Keep planning")
        .key("keep-planning")
        .on_press(move |app: &mut AppState, tx| app.keep_planning(at, tx));
    let can_skip = standing.waits && mission.check_approval(standing.has_minion, true).is_ok();
    let anyway = can_skip.then(|| {
        let id = mission.id;
        let skip = Button::secondary("Approve anyway")
            .key("approve-anyway")
            .on_press(move |app: &mut AppState, _| {
                app.missions_mut().ask = Some(Ask::ApproveAnyway(id));
            });
        let words = format!("Skip waiting for rev {} review", standing.revision);
        row()
            .center_y()
            .gap(8.0)
            .child(skip.build(theme))
            .child(label_meta(theme, words))
    });
    col()
        .w_full()
        .gap(6.0)
        .child(
            row()
                .w_full()
                .flex_wrap()
                .gap(8.0)
                .child(approve.build(theme))
                .child(keep.build(theme)),
        )
        .children(anyway)
}

fn label_meta(theme: &Theme, words: String) -> El {
    small(theme, words, theme.p.text_faint).shrink().min_w(0.0)
}
