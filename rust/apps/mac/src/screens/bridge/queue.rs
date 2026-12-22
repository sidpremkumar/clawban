//! The list of what waits: rows beside the picked item, or in a narrow window the items themselves.

use clawban_domain::board::mission_facts::stage_tag;
use clawban_domain::bridge::{Item, ItemId, ItemKey, ItemKind, Step, Tier};
use clawban_kit::theme::Theme;
use clawban_kit::tokens::{MEDIUM, SEMIBOLD, TypeRole, radius};
use clawban_kit::ui::{rule, status_dot};
use rune::{El, FocusGroupAxis, Key, KeyEvent, ScrollSpec, Tx, col, el, row};

use super::detail;
use crate::shell::state::AppState;
use crate::shell::views::ring;

const LIST: &str = "bridge-list";

/// The key of an item's row.
pub fn row_key(id: &ItemId) -> String {
    format!("bridge-{}", item_key(id))
}

/// Tells an item's controls from another's.
pub fn item_key(id: &ItemId) -> String {
    let what = match &id.key {
        ItemKey::Agent(card) => format!("agent-{card}"),
        ItemKey::Question(question) => format!("question-{question}"),
        ItemKey::Continue(mission, wave) => format!("continue-{mission}-{wave}"),
        ItemKey::Inbox(item) => format!("inbox-{item}"),
        ItemKey::Card(card) => format!("card-{card}"),
    };
    format!("{}-{what}", id.board_id)
}

/// The items under their headings.
fn sections(items: &[Item], is_by_board: bool) -> Vec<(String, Vec<&Item>)> {
    let heading = |item: &Item| {
        if is_by_board {
            item.board_name.clone()
        } else {
            item.tier.title().to_owned()
        }
    };
    let mut out: Vec<(String, Vec<&Item>)> = Vec::new();
    let mut last = None;
    for item in items {
        // Two boards can have one name.
        let group = is_by_board
            .then_some(item.board_id)
            .ok_or(item.tier == Tier::Blocking);
        if last != Some(group) {
            out.push((heading(item), Vec::new()));
            last = Some(group);
        }
        if let Some((_, rows)) = out.last_mut() {
            rows.push(item);
        }
    }
    out
}

fn heading(theme: &Theme, title: &str, count: usize) -> El {
    let faint = theme.p.text_faint;
    row()
        .w_full()
        .gap(5.0)
        .px(8.0)
        .pt(10.0)
        .pb(3.0)
        .role("heading")
        .label(format!("{title}, {count}"))
        .child(
            theme
                .text(title.to_uppercase(), TypeRole::Micro, faint)
                .truncate()
                .a11y_hidden(),
        )
        .child(
            theme
                .text(count.to_string(), TypeRole::Micro, faint)
                .a11y_hidden(),
        )
}

pub fn list(app: &AppState, theme: &Theme, items: &[Item]) -> El {
    let is_by_board = app.ui().bridge.group_by_board;
    let picked = app.picked(items).map(Item::id);
    let mut rows = col().w_full().gap(2.0).px(8.0).pt(6.0).pb(16.0);
    for (title, items) in sections(items, is_by_board) {
        rows = rows.child(heading(theme, &title, items.len()));
        for item in items {
            let is_picked = picked.as_ref() == Some(&item.id());
            rows = rows.child(queue_row(app, theme, item, is_picked, !is_by_board));
        }
    }
    let faint = theme.p.text_faint;
    let keys = theme
        .text(
            "↑↓ select · ⏎ focus form · ⌘⏎ submit",
            TypeRole::Micro,
            faint,
        )
        .truncate();
    col()
        .w_full()
        .h_full()
        .fill(theme.p.canvas.color())
        .child(
            col()
                .key(LIST)
                .role("listbox")
                .label("Waiting on you")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .focus_group()
                .focus_group_axis(FocusGroupAxis::Vertical)
                .focus_group_wrap(false)
                .on_key(list_key)
                .scroll(ScrollSpec::default())
                .child(rows),
        )
        .child(rule(theme))
        .child(el().w_full().px(12.0).py(6.0).child(keys))
}

fn list_key(app: &mut AppState, ev: &KeyEvent, tx: &mut Tx) -> bool {
    match ev.key {
        Key::Down => app.pick_next(Step::Forward, tx),
        Key::Up => app.pick_next(Step::Back, tx),
        Key::Enter if ev.mods.cmd => app.submit_picked(tx),
        Key::Enter => app.focus_form(tx),
        _ => return false,
    }
    true
}

/// What an item is called in the list.
pub fn title(item: &Item) -> String {
    match &item.kind {
        ItemKind::AgentRequest(waiting) => waiting.card_label.clone(),
        ItemKind::MissionQuestion { ask, .. } => ask.question.clone(),
        ItemKind::MissionContinue { mission_title, .. } => mission_title.clone(),
        ItemKind::Inbox(item) => item.display_summary().to_owned(),
        ItemKind::Card { title, .. } => title.clone(),
    }
}

/// What sort of thing waits: "Needs a secret from you", "D2 · Offline mode", "Continue Wave 2".
pub fn what(app: &AppState, item: &Item) -> String {
    match &item.kind {
        ItemKind::AgentRequest(waiting) => waiting
            .kind
            .map_or("Agent waiting", |kind| kind.headline())
            .to_owned(),
        ItemKind::MissionQuestion {
            mission_id,
            mission_title,
            ..
        } => {
            let view = app.view();
            let mission = view.as_ref().and_then(|view| view.mission(*mission_id));
            let number = mission.map_or(1, |(_, mission)| mission.next_decision_number());
            format!("D{number} · {mission_title}")
        }
        ItemKind::MissionContinue { ask, .. } => match &ask.stages[..] {
            [stage] => format!("Continue {}", stage_tag(*stage)),
            _ => format!("Continue Wave {}", ask.wave),
        },
        ItemKind::Inbox(item) => item.kind.label().to_owned(),
        ItemKind::Card { need, .. } => need.headline.clone(),
    }
}

fn has_failed(item: &Item) -> bool {
    matches!(&item.kind, ItemKind::Card { need, .. } if need.failed)
}

/// How long an item has waited: "3h".
pub fn waited(app: &AppState, item: &Item) -> Option<String> {
    Some(app.now().since(item.since?).compact())
}

fn queue_row(app: &AppState, theme: &Theme, item: &Item, is_picked: bool, names_board: bool) -> El {
    let p = &theme.p;
    let id = item.id();
    let (title, what) = (title(item), what(app, item));
    let subtitle = if names_board {
        format!("{} · {what}", item.board_name)
    } else {
        what
    };
    let waited = waited(app, item);
    let spoken = match &waited {
        Some(waited) => format!("{title}, {subtitle}, waiting {waited}"),
        None => format!("{title}, {subtitle}"),
    };
    let weight = if is_picked { SEMIBOLD } else { MEDIUM };
    let style = theme.t.font_weight(TypeRole::Body, weight);
    let color = if has_failed(item) { p.red } else { p.amber };
    let mut face = ring(theme, row())
        .key(row_key(&id))
        .role("option")
        .label(spoken)
        .focusable(true)
        .focus_selected(is_picked)
        .w_full()
        .items_start()
        .gap(8.0)
        .px(9.0)
        .py(7.0)
        .radius(radius::MD)
        .on_press(move |app: &mut AppState, tx: &mut Tx| {
            app.pick_item(id.clone());
            app.focus_queue(tx);
        })
        .child(el().pt(5.0).child(status_dot(color, 7.0)))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(
                    row()
                        .w_full()
                        .center_y()
                        .gap(6.0)
                        .child(
                            theme
                                .styled(title, style, p.text)
                                .truncate()
                                .grow(1.0)
                                .min_w(0.0),
                        )
                        .children(waited.map(|waited| {
                            theme
                                .text(waited, TypeRole::Micro, p.text_faint)
                                .shrink_by(0.0)
                        })),
                )
                .child(theme.text(subtitle, TypeRole::Meta, p.text_dim).truncate()),
        );
    face = if is_picked {
        face.fill(p.selection_fill.color())
            .border(1.0, p.selection_border.color())
    } else {
        face.border(1.0, rune::Color::TRANSPARENT)
            .hover_fill(p.card_hover.faded(0.65))
    };
    face
}

/// A narrow window's list: every item with its form.
pub fn feed(app: &AppState, theme: &Theme, items: &[Item], width: f32) -> El {
    let p = &theme.p;
    let is_by_board = app.ui().bridge.group_by_board;
    let picked = app.picked(items).map(Item::id);
    let mut rows = col()
        .w_full()
        .max_w(780.0)
        .gap(10.0)
        .px(16.0)
        .pt(8.0)
        .pb(24.0);
    for (title, items) in sections(items, is_by_board) {
        rows = rows.child(heading(theme, &title, items.len()));
        for item in items {
            let id = item.id();
            let is_picked = picked.as_ref() == Some(&id);
            let mut face = ring(theme, col())
                .key(row_key(&id))
                .role("group")
                .label(self::title(item))
                .focusable(true)
                .w_full()
                .gap(6.0)
                .px(10.0)
                .py(8.0)
                .radius(radius::LG)
                .on_press(move |app: &mut AppState, _: &mut Tx| app.pick_item(id.clone()))
                .on_key(|app: &mut AppState, ev: &KeyEvent, tx| {
                    // A field inside keeps its keys.
                    let is_on_row = tx.focused().is_some_and(|key| key.starts_with("bridge-"));
                    is_on_row && list_key(app, ev, tx)
                })
                .child(detail::origin(app, theme, item, !is_by_board))
                .child(detail::body(app, theme, item, (width - 52.0).min(728.0)));
            if is_picked {
                face = face
                    .fill(p.selection_fill.color())
                    .border(1.0, p.selection_border.color());
            }
            rows = rows.child(face);
        }
    }
    col()
        .key(LIST)
        .role("region")
        .label("Waiting on you")
        .w_full()
        .h_full()
        .items_center()
        .scroll(ScrollSpec::default())
        .child(rows)
}
