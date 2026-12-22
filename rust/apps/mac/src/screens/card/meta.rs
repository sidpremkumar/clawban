//! The card's facts: its column, priority, due date, who has it, and where its agent runs.

use clawban_domain::agent_runtime::{RexCli, RuntimeKind};
use clawban_domain::card::agent::CardAgent;
use clawban_domain::card::{Assignee, Priority};
use clawban_domain::ids::CardId;
use clawban_kit::tokens::{SEMIBOLD, TypeRole};
use clawban_kit::ui::icons::{self, glyph};
use clawban_kit::ui::{mono_badge, status_dot};
use rune::{El, Icon, Tx, el, row};

use super::Shown;
use super::cta::is_pane_gone;
use super::due;
use super::parts::{hairline, key, picker, well};
use crate::screens::board::columns;
use crate::screens::board::menus::{Menu, Pick};
use crate::shell::state::AppState;

/// The most of a pane's id that is shown.
const PANE: usize = 12;

pub fn view(shown: &Shown<'_>, layer: &mut Vec<El>) -> El {
    let theme = shown.theme;
    let card = shown.detail.card;
    let issue = card.linear_issue();
    let due = due::control(shown, layer);
    let who = issue.map(|issue| assignee(shown, issue.assignee.as_ref()));
    let gap = who.is_some().then(|| el().grow(1.0).min_w(4.0));
    let label = if issue.is_some() { "Due / Who" } else { "Due" };
    let status = vec![column(shown), priority(shown)];
    let mut facts = well(theme)
        .child(line(shown, "Status", status))
        .child(hairline(theme))
        .child(line(
            shown,
            label,
            due.into_iter().chain(gap).chain(who).collect(),
        ));
    if let Some(agent) = &card.agent {
        facts = facts
            .child(hairline(theme))
            .child(line(shown, "Runtime", runtime(shown, agent)));
    }
    facts
}

fn line(shown: &Shown<'_>, label: &str, value: Vec<El>) -> El {
    let theme = shown.theme;
    row()
        .w_full()
        .center_y()
        .gap(8.0)
        .px(10.0)
        .py(6.0)
        .child(
            theme
                .text(label, TypeRole::Meta, theme.p.text_faint)
                .w(theme.t.scaled(64.0))
                .shrink_by(0.0),
        )
        .child(
            row()
                .grow(1.0)
                .min_w(0.0)
                .center_y()
                .gap(6.0)
                .children(value),
        )
}

fn column(shown: &Shown<'_>) -> El {
    let (theme, id) = (shown.theme, shown.detail.card.id);
    let column = shown.detail.column;
    let color = column.map_or(theme.p.text_faint, |column| {
        columns::accent(column, &shown.app.settings().appearance, theme)
    });
    let name = column.map_or_else(|| "None".to_owned(), |column| column.name.clone());
    let lead = status_dot(color, 7.0);
    picker(theme, key("column", id), "Card column", name, lead).on_press(
        move |app: &mut AppState, tx: &mut Tx| {
            if let Some(menu) = columns_menu(app, id) {
                menu.open(Some(id), key("column", id), tx);
            }
        },
    )
}

pub fn columns_menu(app: &AppState, id: CardId) -> Option<Menu> {
    let view = app.view()?;
    let card = view.card(id)?;
    let mut menu = Menu::default();
    for column in &view.board(card.board_id)?.columns {
        let is_it = column.id == card.column_id;
        menu.add_with(&column.name, Pick::MoveTo(column.id), |item| {
            item.checked(is_it)
        });
    }
    Some(menu)
}

const fn priority_icon(priority: Priority) -> &'static Icon {
    match priority {
        Priority::None => &icons::MINUS,
        Priority::Urgent => &icons::PRIORITY_URGENT,
        Priority::High => &icons::PRIORITY_HIGH,
        Priority::Medium => &icons::PRIORITY_MEDIUM,
        Priority::Low => &icons::PRIORITY_LOW,
    }
}

fn priority(shown: &Shown<'_>) -> El {
    let (theme, id) = (shown.theme, shown.detail.card.id);
    let p = &theme.p;
    let now = shown.detail.card.priority;
    let ink = match now {
        Priority::Urgent => p.red_text,
        Priority::High => p.amber_text,
        _ => p.text_faint,
    };
    let name = match now {
        Priority::None => "Priority",
        other => other.label(),
    };
    let lead = glyph(theme, priority_icon(now), TypeRole::Meta, ink);
    picker(
        theme,
        key("priority", id),
        "Card priority",
        name.to_owned(),
        lead,
    )
    .description(now.label())
    .on_press(move |app: &mut AppState, tx: &mut Tx| {
        if let Some(menu) = priorities_menu(app, id) {
            menu.open(Some(id), key("priority", id), tx);
        }
    })
}

pub fn priorities_menu(app: &AppState, id: CardId) -> Option<Menu> {
    let now = app.view()?.card(id)?.priority;
    let mut menu = Menu::default();
    for priority in Priority::ALL {
        menu.add_with(priority.label(), Pick::Priority(priority), |item| {
            item.checked(priority == now)
        });
    }
    Some(menu)
}

fn assignee(shown: &Shown<'_>, who: Option<&Assignee>) -> El {
    let theme = shown.theme;
    let p = &theme.p;
    let (icon, name, ink, help) = match who {
        Some(who) => (
            &icons::PERSON,
            if who.is_you {
                format!("{} (you)", who.name)
            } else {
                who.name.clone()
            },
            p.text_dim,
            format!("Assigned to {} in Linear", who.name),
        ),
        None => (
            &icons::PERSON_DASHED,
            "Unassigned".to_owned(),
            p.text_faint,
            "No one is assigned in Linear".to_owned(),
        ),
    };
    row()
        .center_y()
        .gap(4.0)
        .shrink()
        .min_w(0.0)
        .help(help)
        .child(glyph(theme, icon, TypeRole::Meta, ink).shrink_by(0.0))
        .child(
            theme
                .text(name, TypeRole::Meta, ink)
                .truncate()
                .shrink()
                .min_w(0.0),
        )
}

/// The command that runs in the pane.
const fn cli(cli: RexCli) -> &'static str {
    match cli {
        RexCli::Claude => "claude",
        RexCli::Codex => "codex",
        RexCli::Agy => "agy",
    }
}

fn runtime(shown: &Shown<'_>, agent: &CardAgent) -> Vec<El> {
    let theme = shown.theme;
    let p = &theme.p;
    let now = shown.now;
    let mono = |text: String, ink| {
        theme
            .text(text, TypeRole::Mono, ink)
            .truncate()
            .shrink()
            .min_w(0.0)
    };
    let gap = || el().grow(1.0).min_w(2.0);
    let when = |text: String| {
        theme
            .text(text, TypeRole::Mono, p.text_faint)
            .shrink_by(0.0)
    };
    if let Some(rex) = &agent.rex {
        let block = rex.block_id.as_str();
        let short = block.chars().take(PANE).collect();
        let mut parts = vec![
            mono_badge(theme, cli(rex.cli), None).shrink_by(0.0),
            mono(short, p.text_dim).help(block),
        ];
        if let Some(panes) = rex.pane_count.filter(|panes| *panes > 1) {
            let badge = mono_badge(theme, format!("{panes} panes"), Some(p.amber_text));
            let label = format!("{panes} panes in this Rex window");
            parts.push(badge.shrink_by(0.0).label(label));
        }
        parts.push(gap());
        let updated = agent.updated_at.filter(|_| !is_pane_gone(agent));
        parts.extend(updated.map(|at| {
            let said = if now.at.since(at).as_seconds() < 60 {
                "<1m ago".to_owned()
            } else {
                now.ago(at)
            };
            when(said).help("Live status updated")
        }));
        return parts;
    }
    let name = match agent.effective_runtime() {
        RuntimeKind::Rex => "Rex",
        RuntimeKind::T3 => "T3",
    };
    let style = theme.t.font_weight(TypeRole::Mono, SEMIBOLD);
    let mut parts = vec![theme.styled(name, style, p.text_dim).shrink_by(0.0)];
    if let Some(branch) = agent.branch.as_ref().filter(|branch| !branch.is_empty()) {
        parts.push(
            theme
                .text("·", TypeRole::Mono, p.text_faint)
                .a11y_hidden()
                .shrink_by(0.0),
        );
        parts.push(mono(branch.clone(), p.text_faint).help(branch));
    }
    parts.push(gap());
    if agent.status.is_active() {
        parts.push(when(now.at.since(agent.started_at).compact()));
    } else {
        parts.extend(agent.updated_at.map(|at| when(now.ago(at))));
    }
    parts
}
