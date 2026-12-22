//! Where the card is and how its agent does, and its title.

use clawban_domain::card::Priority;
use clawban_domain::card::agent::CardAgent;
use clawban_engine::query::CardDetail;
use clawban_kit::board as kit;
use clawban_kit::theme::{Theme, ThemeColor};
use clawban_kit::tokens::{SEMIBOLD, TypeRole, radius};
use clawban_kit::ui::icons::{self, glyph};
use clawban_kit::ui::{Button, Chip, Pill, status_dot};
use rune::{El, Tx, col, el, row, text_input};

use super::menu;
use super::parts::{key, saver};
use super::state::Draft;
use crate::screens::board::{columns, face};
use crate::shell::state::AppState;
use crate::shell::views::ring;

pub fn view(app: &AppState, theme: &Theme, detail: &CardDetail<'_>, is_turn: bool) -> El {
    let id = detail.card.id;
    col()
        .w_full()
        .gap(6.0)
        .child(breadcrumb(app, theme, detail, is_turn))
        .child(title(app, theme, detail))
        .children(saver(app, id, Draft::Title))
        .children(relations(theme, detail))
}

fn breadcrumb(app: &AppState, theme: &Theme, detail: &CardDetail<'_>, is_turn: bool) -> El {
    let p = &theme.p;
    let card = detail.card;
    let id = card.id;
    let between = || {
        theme
            .text("·", TypeRole::Mono, p.text_faint)
            .shrink_by(0.0)
            .a11y_hidden()
    };
    let mut parts = Vec::new();
    if let Some(issue) = card.linear_issue() {
        let name = &issue.identifier;
        let help = if card.linear.is_none() {
            "Open the ticket. Not synced: edits here stay on this board.".to_owned()
        } else {
            format!("Open {name}")
        };
        parts.push(
            ring(theme, row())
                .key(key("issue", id))
                .role("link")
                .label(format!("Open {name}"))
                .help(help)
                .focusable(true)
                .press_on_return()
                .on_press(move |app: &mut AppState, tx: &mut Tx| app.open_issue(id, tx))
                .center_y()
                .gap(3.0)
                .shrink_by(0.0)
                .radius(radius::SM)
                .child(theme.strong(name, TypeRole::Mono, p.text_dim))
                .child(glyph(
                    theme,
                    &icons::ARROW_UP_RIGHT,
                    TypeRole::Micro,
                    p.text_dim,
                )),
        );
    }
    if let Some(column) = detail.column {
        let color = columns::accent(column, &app.settings().appearance, theme);
        parts.push(
            row()
                .center_y()
                .gap(4.0)
                .shrink()
                .min_w(0.0)
                .child(status_dot(color, 6.0))
                .child(
                    theme
                        .text(&column.name, TypeRole::Mono, p.text_dim)
                        .truncate()
                        .shrink()
                        .min_w(0.0),
                ),
        );
    }
    if card.priority != Priority::None {
        let ink = match card.priority {
            Priority::Urgent => p.red_text,
            Priority::High => p.amber_text,
            _ => p.text_faint,
        };
        parts.push(
            theme
                .text(card.priority.label(), TypeRole::Mono, ink)
                .shrink_by(0.0),
        );
    }
    let mut line = row().w_full().center_y().gap(5.0);
    for (at, part) in parts.into_iter().enumerate() {
        line = line.children((at > 0).then(between)).child(part);
    }
    let more = Button::icon(&icons::ELLIPSIS, "Card actions")
        .key(key("menu", id))
        .help("More: hands-off, settle, detach, PR labels, delete…")
        .on_press(move |app: &mut AppState, tx: &mut Tx| menu::open(app, id, tx));
    line.child(el().grow(1.0).min_w(4.0))
        .children(card.agent.as_ref().map(|a| pill(theme, a, is_turn)))
        .child(more.build(theme))
}

/// What the agent is doing.
fn pill(theme: &Theme, agent: &CardAgent, is_turn: bool) -> El {
    let p = &theme.p;
    let open = agent.open_pr_count() > 0;
    let is_bad = agent.status.is_finished_badly();
    let (icon, look): (_, ThemeColor) = if agent.needs_input() {
        (&icons::BUBBLE_QUESTION_FILL, p.amber_text)
    } else if is_turn {
        (&icons::ARROW_REPLY, p.amber_text)
    } else if agent.status.is_active() {
        (&icons::GEAR, p.blue)
    } else if agent.is_background_working() {
        (&icons::HOURGLASS, p.blue)
    } else if agent.all_prs_done() {
        (&icons::MERGE, p.purple)
    } else if open {
        (&icons::PULL_REQUEST, p.green)
    } else if is_bad {
        (&icons::XMARK_OCTAGON_FILL, p.red_text)
    } else {
        (&icons::CHECK_CIRCLE_FILL, p.text_dim)
    };
    let tint = if is_bad && !agent.needs_input() && !is_turn {
        p.red_text
    } else {
        look
    };
    let help = if is_turn && !agent.needs_input() {
        face::YOUR_TURN
    } else {
        ""
    };
    Pill {
        text: agent.display_state(is_turn),
        tint,
        icon: (!agent.status.is_active()).then_some(icon),
        help: help.to_owned(),
    }
    .build(theme)
    .shrink_by(0.0)
}

fn title(app: &AppState, theme: &Theme, detail: &CardDetail<'_>) -> El {
    let id = detail.card.id;
    let own = rune::TextEdit::new(detail.card.title.clone());
    let typed = app.card_panel(id).and_then(|panel| panel.title.as_ref());
    let edit = typed.unwrap_or(&own);
    let p = &theme.p;
    let end = move |app: &mut AppState, tx: &mut Tx| app.end_card_draft(id, Draft::Title, tx);
    let done = move |app: &mut AppState, tx: &mut Tx| {
        end(app, tx);
        tx.blur();
    };
    let style = theme.t.font_weight(TypeRole::Title, SEMIBOLD);
    let line = style.line_px();
    let field = text_input(edit, style)
        .key(key("title", id))
        .label("Card title")
        .color(p.text.color())
        .placeholder("Title", p.text_faint.color())
        .caret(p.accent.color(), p.accent.faded(0.35))
        .no_focus_ring()
        .w_full()
        .min_w(0.0)
        .min_h(line)
        .max_h(line * 3.0)
        .return_inserts_newline(false)
        .on_edit(move |app: &mut AppState| app.card_draft(id, Draft::Title))
        .on_submit(done)
        .on_escape(done)
        .on_focus_lost(end);
    // Only words until it is being edited.
    let ring = p.focus_ring.faded(if edit.focused { 1.0 } else { 0.0 });
    el().w_full()
        .px(3.0)
        .py(1.0)
        .radius(radius::SM)
        .border(1.0, ring)
        .child(field)
}

/// "↳ PLA-1591" on a subtask, and how far a parent's subtasks are.
fn relations(theme: &Theme, detail: &CardDetail<'_>) -> Option<El> {
    let id = detail.card.id;
    let mut chips = Vec::new();
    if let Some(parent) = &detail.relations.parent {
        let name = parent.identifier().map_or_else(
            || parent.label().chars().take(22).collect::<String>(),
            str::to_owned,
        );
        let chip = Chip::new(format!("↳ {name}"));
        let chip = if parent.identifier().is_some() {
            chip.mono()
        } else {
            chip
        };
        chips.push(match parent {
            clawban_domain::subtask::Parent::Card { id: to, title, .. } => {
                let to = *to;
                ring(theme, row())
                    .key(key("parent", id))
                    .role("button")
                    .label(format!("Subtask of {title}"))
                    .help(format!("Subtask of {title}. Click to select it."))
                    .focusable(true)
                    .press_on_return()
                    .radius(radius::SM)
                    .on_press(move |app: &mut AppState, tx: &mut Tx| app.show_card(to, tx))
                    .child(chip.build(theme).a11y_hidden())
            }
            clawban_domain::subtask::Parent::OffBoard { identifier } => chip.build(theme).help(
                format!("Subtask of {identifier}, which isn't on this board"),
            ),
        });
    }
    let rollup = detail.relations.rollup;
    if !detail.relations.children.is_empty() {
        let tasks = kit::Subtasks {
            total: rollup.total,
            done: rollup.done,
            started: rollup.in_progress,
            canceled: rollup.canceled,
        };
        let help = format!(
            "{} on this board: {} done, {} in progress",
            tasks.summary(),
            tasks.done,
            tasks.started
        );
        let chip = Chip::new(tasks.summary()).icon(&icons::CHECKLIST).mono();
        chips.push(chip.build(theme).help(help));
    }
    (!chips.is_empty()).then(|| row().w_full().flex_wrap().gap(5.0).children(chips))
}
