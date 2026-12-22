//! What stands under a plan's stages: how far the planner looked, the criteria it is held to, and its frozen digest.

use std::collections::BTreeMap;

use clawban_domain::mission::acceptance::{AcceptanceItem, AcceptanceStatus};
use clawban_domain::mission::proof::short_sha;
use clawban_domain::mission::scoping::{ScopeCoverage, ScopeLens, ScopeStatus, by_lens};
use clawban_domain::mission::strings::scoping_summary;
use clawban_domain::mission::{Mission, digest};
use clawban_kit::theme::Theme;
use clawban_kit::tokens::{MEDIUM, SEMIBOLD, TypeRole, radius};
use clawban_kit::ui::icons::{self, glyph};
use clawban_kit::ui::{PopoverTrigger, counted, popover};
use rune::{El, Icon, col, el, row};

use super::parts::{
    Tone, code, label, labelled, pressable, small, small_glyph, strong_tag, tinted_code,
};
use super::state::Peek;
use crate::screens::board::words::Now;
use crate::shell::state::AppState;

const fn lens_icon(lens: ScopeLens) -> &'static Icon {
    match lens {
        ScopeLens::Code => &icons::CODE,
        ScopeLens::ProductSurfaces => &icons::BOARD,
        ScopeLens::RelatedFeatures => &icons::BRANCH,
        ScopeLens::History => &icons::CLOCK,
    }
}

const fn coverage_look(theme: &Theme, status: ScopeStatus) -> (&'static Icon, Tone) {
    match status {
        ScopeStatus::Covered => (&icons::CHECK_CIRCLE_FILL, Tone::green(theme)),
        ScopeStatus::NothingFound => (&icons::MINUS, Tone::plain(theme.p.text_dim)),
        ScopeStatus::NotSearched => (&icons::WARNING_FILL, Tone::amber(theme)),
    }
}

/// Where the planner looked, one button for each of the four lenses. `None` when it said nothing about any.
pub fn scoping(
    app: &AppState,
    theme: &Theme,
    mission: &Mission,
    layer: &mut Vec<El>,
) -> Option<El> {
    let covered = by_lens(&mission.scoping);
    if covered.is_empty() {
        return None;
    }
    let mut pills = ScopeLens::ALL.iter().map(|lens| {
        let coverage = covered.iter().find(|c| c.lens == *lens).copied();
        lens_pill(app, theme, mission, (*lens, coverage), layer)
    });
    let mut line = || {
        row()
            .w_full()
            .equal_columns(2)
            .gap(5.0)
            .children(pills.by_ref().take(2))
    };
    let (top, bottom) = (line(), line());
    let sum = theme.text(
        scoping_summary(&mission.scoping),
        TypeRole::Micro,
        theme.p.text_dim,
    );
    Some(
        col()
            .w_full()
            .gap(5.0)
            .child(labelled(theme, "SCOPING · 4 LENSES", Some(sum)))
            .child(top)
            .child(bottom),
    )
}

fn lens_pill(
    app: &AppState,
    theme: &Theme,
    mission: &Mission,
    (lens, coverage): (ScopeLens, Option<&ScopeCoverage>),
    layer: &mut Vec<El>,
) -> El {
    let p = &theme.p;
    let (icon, tone) = coverage.map_or((&icons::CIRCLE_DASHED, Tone::faint(theme)), |c| {
        coverage_look(theme, c.status)
    });
    let (end, says) = match coverage {
        None => ("—".to_owned(), "nothing said".to_owned()),
        Some(c) => match c.status {
            ScopeStatus::Covered => {
                let count = c.citations.len();
                (
                    count.to_string(),
                    format!("Covered, {}", counted(count, "citation")),
                )
            }
            ScopeStatus::NothingFound => ("none".to_owned(), c.status.label().to_owned()),
            ScopeStatus::NotSearched => ("gap".to_owned(), c.status.label().to_owned()),
        },
    };
    let (fill, border) = if coverage.is_some() {
        (0.10, 0.30)
    } else {
        (0.05, 0.18)
    };
    let peek = Peek::Scope(mission.id, lens);
    let key = format!("scope-{}", lens.as_str());
    let face = row()
        .w_full()
        .center_y()
        .gap(5.0)
        .px(7.0)
        .py(4.0)
        .radius(radius::MD)
        .fill(tone.fill.faded(fill))
        .border(0.75, tone.fill.faded(border))
        .child(small_glyph(theme, icon, tone.ink))
        .child(
            theme
                .text(
                    lens.short_label(),
                    TypeRole::Meta,
                    if coverage.is_some() {
                        p.text
                    } else {
                        p.text_faint
                    },
                )
                .truncate()
                .grow(1.0)
                .min_w(0.0),
        )
        .child(theme.text(end, TypeRole::Mono, tone.ink));
    let spoken = format!("{}: {says}", lens.label());
    let Some(coverage) = coverage else {
        return face.role("note").label(spoken);
    };
    let is_open = app.peeks(peek);
    let button = pressable(theme, format!("{key}-button"), spoken, move |app, _| {
        app.missions_mut().press_peek(peek);
    })
    .w_full()
    .expanded(is_open)
    .child(face);
    popover(
        theme,
        PopoverTrigger {
            key: &key,
            label: lens.label(),
            open: is_open,
            button,
        },
        || coverage_card(theme, coverage),
        |app: &mut AppState, _| app.missions_mut().peek = None,
        layer,
    )
    .on_unmount(move |app: &mut AppState, _| app.missions_mut().close_peek(peek))
    .w_full()
}

fn coverage_card(theme: &Theme, of: &ScopeCoverage) -> El {
    let p = &theme.p;
    let (_, tone) = coverage_look(theme, of.status);
    let heading = row()
        .w_full()
        .center_y()
        .gap(6.0)
        .child(glyph(theme, lens_icon(of.lens), TypeRole::Meta, tone.ink))
        .child(theme.strong(of.lens.label(), TypeRole::Body, p.text))
        .child(el().grow(1.0))
        .child(strong_tag(theme, of.status.label(), tone));
    let reason = of.limit_reason.as_ref().filter(|why| !why.is_empty());
    let reason = reason.map(|why| small(theme, why, p.amber_text));
    let found = if !of.citations.is_empty() {
        let lines = of.citations.iter().map(|cite| {
            theme
                .text(format!("•  {cite}"), TypeRole::Mono, p.text)
                .wrap()
                .selectable(true)
        });
        vec![
            col()
                .w_full()
                .gap(4.0)
                .child(label(theme, "CITATIONS"))
                .children(lines),
        ]
    } else if of.status == ScopeStatus::NothingFound {
        vec![small(
            theme,
            "Searched with no affected items found.",
            p.text_dim,
        )]
    } else {
        Vec::new()
    };
    col()
        .w(340.0)
        .gap(6.0)
        .padding(12.0)
        .child(heading)
        .children(reason)
        .children(found)
}

/// The commit a criterion was met on that is no longer the newest. `stale` has these by id in capitals.
fn stale_of<'s>(item: &AcceptanceItem, stale: &'s BTreeMap<String, String>) -> Option<&'s String> {
    let is_met = item.status == AcceptanceStatus::Passing;
    stale.get(&item.id.to_uppercase()).filter(|_| is_met)
}

/// How a mission's criteria stand. Replaced ones aren't active.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tally {
    pub met: usize,
    /// Met on an older commit.
    pub stale: usize,
    pub active: usize,
    pub replaced: usize,
}

impl Tally {
    /// `None` when there are no criteria.
    pub fn of(items: &[AcceptanceItem], stale: &BTreeMap<String, String>) -> Option<Self> {
        if items.is_empty() {
            return None;
        }
        let count = |status| items.iter().filter(|item| item.status == status).count();
        let old = items.iter().filter(|item| stale_of(item, stale).is_some());
        let old = old.count();
        let replaced = count(AcceptanceStatus::Superseded);
        Some(Self {
            met: count(AcceptanceStatus::Passing) - old,
            stale: old,
            active: items.len() - replaced,
            replaced,
        })
    }
}

/// The criteria the mission is held to, each met, open or replaced. `stale` has the ones met on an older commit, by id in
/// capitals. `None` when the plan has none.
pub fn acceptance(
    theme: &Theme,
    items: &[AcceptanceItem],
    stale: &BTreeMap<String, String>,
) -> Option<El> {
    let Tally {
        met,
        stale: old,
        active,
        replaced,
    } = Tally::of(items, stale)?;
    let p = &theme.p;
    let mut sum = format!("{met}/{active} passing");
    if old > 0 {
        sum = format!("{sum} · {old} stale");
    }
    if replaced > 0 {
        sum = format!("{sum} · {replaced} superseded");
    }
    let ink = if old > 0 {
        p.amber_text
    } else if met == active && active > 0 {
        p.green
    } else {
        p.text_dim
    };
    let sum = theme.styled(sum, theme.t.font_weight(TypeRole::Mono, SEMIBOLD), ink);
    let rows = items
        .iter()
        .map(|item| criterion(theme, item, stale_of(item, stale)));
    Some(
        col()
            .w_full()
            .gap(5.0)
            .role("group")
            .label("Acceptance chain")
            .child(labelled(theme, "ACCEPTANCE CHAIN", Some(sum)))
            .children(rows),
    )
}

fn criterion(theme: &Theme, item: &AcceptanceItem, stale: Option<&String>) -> El {
    let p = &theme.p;
    let (icon, tone, status) = match item.status {
        AcceptanceStatus::Passing if stale.is_some() => {
            (&icons::WARNING_FILL, Tone::amber(theme), "Stale")
        }
        AcceptanceStatus::Passing => (
            &icons::CHECK_CIRCLE_FILL,
            Tone::green(theme),
            item.status.label(),
        ),
        AcceptanceStatus::Failing => (&icons::CIRCLE, Tone::amber(theme), item.status.label()),
        AcceptanceStatus::Superseded => (
            &icons::ARROW_TURN_DOWN_RIGHT,
            Tone::faint(theme),
            item.status.label(),
        ),
    };
    let sha = item.proof_head_sha.as_deref().filter(|sha| !sha.is_empty());
    let end = match (item.status, stale) {
        (_, Some(diff)) => {
            let help = format!(
                "PR HEAD advanced past verified proof SHA ({diff}) — re-verify {}",
                item.id
            );
            Some(tinted_code(theme, format!("Stale · {diff}"), tone).help(help))
        }
        (AcceptanceStatus::Passing, None) => sha.map(|sha| {
            tinted_code(theme, short_sha(sha), tone).help(format!("Verified at commit {sha}"))
        }),
        (AcceptanceStatus::Superseded, None) => {
            let by = item.superseded_by.as_ref();
            by.map(|by| code(theme, format!("→ {by}"), p.text_faint))
        }
        (AcceptanceStatus::Failing, None) => None,
    };
    let is_replaced = item.status == AcceptanceStatus::Superseded;
    let words = small(
        theme,
        &item.text,
        if is_replaced { p.text_faint } else { p.text },
    );
    let words = if is_replaced {
        words.strike(0, item.text.len(), None)
    } else {
        words
    };
    let id = theme.t.font_weight(TypeRole::Mono, SEMIBOLD);
    let line = row()
        .w_full()
        .gap(5.0)
        .child(small_glyph(theme, icon, tone.ink).mt(2.0))
        .child(theme.styled(&item.id, id, tone.ink).shrink_by(0.0).mt(1.0))
        .child(code(theme, &item.stage_tag, p.text_dim))
        .child(words.grow(1.0).min_w(0.0));
    let evidence = item.evidence.as_ref().filter(|e| !e.is_empty());
    let under = match (item.status, evidence) {
        (AcceptanceStatus::Passing, Some(evidence)) if stale.is_some() => {
            Some(small(theme, format!("Stale proof: {evidence}"), tone.ink))
        }
        (AcceptanceStatus::Passing, Some(evidence)) => Some(small(theme, evidence, tone.ink)),
        (AcceptanceStatus::Failing, _) => Some(small(
            theme,
            format!("Proof: {}", item.proof_signal),
            p.text_faint,
        )),
        _ => None,
    };
    let (fill, border) = if stale.is_some() {
        (p.amber.faded(0.06), tone.fill.faded(0.42))
    } else if item.status == AcceptanceStatus::Passing {
        (p.column.faded(0.55), p.green.faded(0.25))
    } else {
        (p.column.faded(0.55), p.hairline.color())
    };
    let under = (under.is_some() || end.is_some()).then(|| {
        row()
            .w_full()
            .items_start()
            .gap(6.0)
            .pl(18.0)
            .children(under.map(|text| text.max_lines(2).shrink().min_w(0.0)))
            .child(el().grow(1.0))
            .children(end)
    });
    col()
        .key(format!("criterion-{}", item.id))
        .role("group")
        .label(format!("{}, {status}: {}", item.id, item.text))
        .w_full()
        .gap(3.0)
        .px(7.0)
        .py(5.0)
        .radius(radius::MD)
        .fill(fill)
        .border(0.75, border)
        .child(line)
        .children(under)
}

/// "🔒 frozen 9f3ab201": the digest of the plan the user approved. `None` before that.
pub fn digest_chip(
    app: &AppState,
    theme: &Theme,
    mission: &Mission,
    layer: &mut Vec<El>,
) -> Option<El> {
    let original = mission.original_plan_digest.as_ref()?;
    let effective = mission.effective_plan_digest.as_ref().unwrap_or(original);
    let is_amended = effective != original;
    let (word, tone) = if is_amended {
        ("amended", Tone::plain(theme.p.accent))
    } else {
        ("frozen", Tone::green(theme))
    };
    let peek = Peek::Digest(mission.id);
    let is_open = app.peeks(peek);
    let short = digest::short(effective);
    let style = theme.t.font_weight(TypeRole::Mono, SEMIBOLD);
    let button = pressable(
        theme,
        "plan-digest-button".to_owned(),
        format!("Plan {word}, digest {short}"),
        move |app, _| app.missions_mut().press_peek(peek),
    )
    .expanded(is_open)
    .help("Plan frozen at approval. Click to inspect original and effective SHA-256 digests.")
    .gap(4.0)
    .px(6.0)
    .py(2.0)
    .fill(tone.fill.faded(0.12))
    .border(0.75, tone.fill.faded(0.32))
    .child(small_glyph(theme, &icons::LOCK_FILL, tone.ink))
    .child(theme.text(word, TypeRole::Micro, tone.ink))
    .child(theme.styled(short, style, tone.ink));
    let content = || digests(app, theme, mission, (original, effective), tone);
    let button = popover(
        theme,
        PopoverTrigger {
            key: "plan-digest",
            label: "Frozen plan digests",
            open: is_open,
            button,
        },
        content,
        |app: &mut AppState, _| app.missions_mut().peek = None,
        layer,
    );
    Some(button.on_unmount(move |app: &mut AppState, _| app.missions_mut().close_peek(peek)))
}

fn digests(
    app: &AppState,
    theme: &Theme,
    mission: &Mission,
    (original, effective): (&str, &str),
    tone: Tone,
) -> El {
    let p = &theme.p;
    let entry = |name: String, ink, digest: &str| {
        let digest = theme
            .text(digest, TypeRole::Mono, p.text)
            .wrap()
            .selectable(true);
        col()
            .w_full()
            .gap(2.0)
            .child(theme.text(name, TypeRole::Micro, ink))
            .child(digest)
    };
    let how = if effective == original {
        "matches original".to_owned()
    } else {
        let count = mission.approved_amendments().len();
        let s = if count == 1 { "" } else { "s" };
        format!("{count} approved amendment{s}")
    };
    let frozen = mission.frozen_at.map(|at| {
        let words = format!("Frozen {}", Now::of(app).ago(at));
        theme.styled(
            words,
            theme.t.font_weight(TypeRole::Meta, MEDIUM),
            p.text_faint,
        )
    });
    col()
        .w(380.0)
        .gap(8.0)
        .padding(12.0)
        .child(label(
            theme,
            format!("FROZEN PLAN DIGESTS (v{})", digest::VERSION),
        ))
        .child(entry(
            "Original (immutable)".to_owned(),
            p.text_dim,
            original,
        ))
        .child(entry(format!("Effective ({how})"), tone.ink, effective))
        .children(frozen)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replaced_criteria_dont_count_and_those_met_on_an_older_commit_count_apart() {
        use AcceptanceStatus::{Failing, Passing, Superseded};
        let item = |id: &str, status| AcceptanceItem {
            status,
            ..AcceptanceItem::new(id, "text", "S1", "a test")
        };
        let items = [
            item("AC-1", Passing),
            item("ac-2", Passing),
            item("AC-3", Failing),
            item("AC-4", Superseded),
        ];
        let of = |stale: &str| {
            let stale = BTreeMap::from([(stale.to_owned(), "4c1d9e2".to_owned())]);
            Tally::of(&items, &stale).unwrap()
        };
        let all = Tally {
            met: 2,
            stale: 0,
            active: 3,
            replaced: 1,
        };
        assert_eq!(of(""), all);
        let one_old = Tally {
            met: 1,
            stale: 1,
            ..all
        };
        assert_eq!(of("AC-2"), one_old);
        assert_eq!(of("AC-3"), all, "it was never met");
        assert_eq!(Tally::of(&[], &BTreeMap::new()), None);
    }
}
