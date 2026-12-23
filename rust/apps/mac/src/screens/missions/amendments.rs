//! Changes to an approved plan, which only the user can approve or reject, and only here; and what the planning missed.

use clawban_domain::ids::BoardId;
use clawban_domain::mission::Mission;
use clawban_domain::mission::amendment::{
    AmendmentStatus, EscapeKind, MissionAmendment, MissionEscape,
};
use clawban_domain::mission::step::MissionEvent;
use clawban_kit::theme::Theme;
use clawban_kit::tokens::{BOLD, MEDIUM, SEMIBOLD, TypeRole, radius};
use clawban_kit::ui::Button;
use rune::{El, col, el, row};

use super::parts::{Tone, code, fold, label, small, strong_tag};
use crate::shell::state::AppState;

/// `None` while the plan was never amended and nothing escaped it.
pub fn drawer(app: &AppState, theme: &Theme, board: BoardId, mission: &Mission) -> Option<El> {
    let mut title = Vec::new();
    for (name, count) in [
        ("AMENDMENTS", mission.amendments.len()),
        ("ESCAPES", mission.escapes.len()),
    ] {
        if count > 0 {
            title.push(format!("{name} ({count})"));
        }
    }
    if title.is_empty() {
        return None;
    }
    let title = title.join(" · ");
    let missions = app.missions();
    let is_open = missions.is_some_and(|missions| missions.shows_amendments(mission));
    let waiting = mission.pending_amendments().count();
    let pending = (waiting > 0)
        .then(|| strong_tag(theme, format!("{waiting} PENDING"), Tone::amber(theme)).py(1.0));
    let id = mission.id;
    let heading = fold(
        theme,
        ("amendments".to_owned(), title.clone()),
        is_open,
        move |app, _| {
            let view = app.view();
            if let Some((_, mission)) = view.as_ref().and_then(|view| view.mission(id)) {
                app.missions_mut().flip_amendments(mission);
            }
        },
    )
    .w_full()
    .child(theme.text(title, TypeRole::Micro, theme.p.text_dim))
    .children(pending);
    let first = mission.pending_amendments().next().map(|a| a.seq);
    let all = mission.amendments.iter().filter(|_| is_open);
    let all = all.map(|each| amendment(theme, (board, mission), each, first == Some(each.seq)));
    let escapes = (is_open && !mission.escapes.is_empty()).then(|| {
        col()
            .w_full()
            .gap(4.0)
            .child(label(theme, "ESCAPES"))
            .children(mission.escapes.iter().map(|each| escape(theme, each)))
    });
    Some(
        col()
            .w_full()
            .gap(6.0)
            .child(heading)
            .children(all)
            .children(escapes),
    )
}

fn amendment(
    theme: &Theme,
    (board, mission): (BoardId, &Mission),
    of: &MissionAmendment,
    is_first: bool,
) -> El {
    let p = &theme.p;
    let is_waiting = of.status == AmendmentStatus::Pending;
    let tone = match of.status {
        AmendmentStatus::Pending => Tone::amber(theme),
        AmendmentStatus::Approved => Tone::green(theme),
        AmendmentStatus::Rejected => Tone::red(theme),
    };
    let mono = theme.t.font_weight(TypeRole::Mono, SEMIBOLD);
    let heading = row()
        .w_full()
        .center_y()
        .gap(5.0)
        .child(theme.styled(format!("AMENDMENT #{}", of.seq), mono, tone.ink))
        .children(
            of.affected_stages
                .iter()
                .map(|tag| code(theme, tag, p.text_dim)),
        )
        .child(el().grow(1.0))
        .child(strong_tag(theme, of.status.label().to_uppercase(), tone));
    let replaced = (!of.supersedes.is_empty()).then(|| {
        let rows = of.supersedes.iter().map(|each| {
            let ids = format!("{} → {}", each.id, each.replacement_id);
            let words = format!("({}) {}", each.stage_tag, each.replacement_text);
            row()
                .w_full()
                .gap(4.0)
                .child(theme.styled(ids, mono, p.accent).shrink_by(0.0))
                .child(small(theme, words, p.text_dim).shrink().min_w(0.0))
        });
        col()
            .w_full()
            .gap(3.0)
            .px(6.0)
            .py(4.0)
            .radius(radius::MD)
            .fill(p.card_hover.faded(0.7))
            .children(rows)
    });
    let briefs = (!of.updated_briefs.is_empty()).then(|| {
        let tags: Vec<_> = of.updated_briefs.iter().map(|b| &*b.stage_tag).collect();
        let words = format!("Updates frozen brief for: {}", tags.join(", "));
        let style = theme.t.font_weight(TypeRole::Meta, MEDIUM);
        theme.styled(words, style, p.text_dim).wrap()
    });
    let acts = is_waiting.then(|| {
        let press = |button: Button, key: &str, approved: bool| {
            let (id, seq) = (mission.id, of.seq);
            button
                .key(format!("{key}-amendment-{seq}"))
                .on_press(move |app: &mut AppState, tx| {
                    let event = MissionEvent::AmendmentResolved { seq, approved };
                    app.step_a_mission((board, id), event, tx);
                })
                .build(theme)
        };
        let approve = "Approve Amendment";
        let approve = if is_first {
            Button::primary(approve)
        } else {
            Button::secondary(approve)
        };
        row()
            .gap(6.0)
            .pt(2.0)
            .child(press(approve, "approve", true))
            .child(press(Button::secondary("Reject"), "reject", false))
    });
    let (fill, border) = if is_waiting {
        (0.08, 0.42)
    } else {
        (0.05, 0.25)
    };
    col()
        .key(format!("amendment-{}", of.seq))
        .role("group")
        .label(format!(
            "Amendment {}, {}: {}",
            of.seq,
            of.status.label(),
            of.summary
        ))
        .w_full()
        .gap(5.0)
        .padding(8.0)
        .radius(radius::LG)
        .fill(tone.fill.faded(fill))
        .border(1.0, tone.fill.faded(border))
        .child(heading)
        .child(theme.strong(&of.summary, TypeRole::Body, p.text).wrap())
        .child(small(theme, &of.reason, p.text_dim))
        .children(replaced)
        .children(briefs)
        .children(acts)
}

fn escape(theme: &Theme, of: &MissionEscape) -> El {
    let p = &theme.p;
    let tone = match of.kind {
        EscapeKind::Scope => Tone::amber(theme),
        EscapeKind::Design => Tone::plain(p.accent),
        EscapeKind::Plan => Tone::red(theme),
    };
    let tag = theme.t.font_weight(TypeRole::Mono, BOLD);
    row()
        .key(format!("escape-{}", of.id))
        .w_full()
        .gap(5.0)
        .px(7.0)
        .py(4.0)
        .radius(radius::MD)
        .fill(p.column.faded(0.5))
        .child(theme.styled(&of.stage_tag, tag, p.text_dim))
        .child(strong_tag(theme, of.kind.label().to_uppercase(), tone))
        .child(
            small(theme, &of.description, p.text_dim)
                .shrink()
                .min_w(0.0),
        )
}
