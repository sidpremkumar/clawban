//! The board's columns: their names, what each means, their colours and their order.

use clawban_domain::board::column::ColumnRole;
use clawban_domain::color::HexColor;
use clawban_kit::theme::{Palette, ThemeColor};
use clawban_kit::tokens::radius;
use clawban_kit::ui::{
    Button, ColorChoice, ColorPickerState, Field, PopoverTrigger, icons, popover,
    status_color_picker, status_dot,
};
use clawban_store::settings::{Appearance, RoleKey};
use rune::{El, Tx, el, row};

use super::draft::{ColumnDraft, Kind};
use super::{Sheet, drawn, state};
use crate::screens::settings::form;
use crate::shell::state::AppState;
use crate::shell::views;

/// The column whose colour is being picked, by its key.
#[derive(Default)]
pub(super) struct OpenColor {
    column: Option<usize>,
    picker: ColorPickerState,
}

/// The theme's own colour for a kind of column. Never amber, orange or red: those mean "you're needed".
pub fn role_color(p: &Palette, role: ColumnRole) -> ThemeColor {
    match role {
        ColumnRole::Triage => p.cyan,
        ColumnRole::Backlog => p.ink().with_alpha(0.35),
        ColumnRole::Todo => p.ink().with_alpha(0.55),
        ColumnRole::InProgress => p.purple,
        ColumnRole::Review => p.blue,
        ColumnRole::Done => p.green,
        ColumnRole::Canceled => p.ink().with_alpha(0.3),
    }
}

/// A column's colour, the one it has without its own, and where that comes from.
struct Colors {
    shown: ThemeColor,
    fallback: ThemeColor,
    subtitle: String,
    reset: &'static str,
}

impl Colors {
    fn of(p: &Palette, look: &Appearance, column: &ColumnDraft) -> Self {
        let synced = column.synced().filter(|_| look.sync_linear_status_colors);
        let own = look.role_colors.get(&RoleKey(column.role)).copied();
        let fallback = synced.or(own).map_or(role_color(p, column.role), drawn);
        let subtitle = match (column.custom, synced) {
            (Some(_), Some(linear)) => format!("Custom (Linear: {linear})"),
            (Some(_), None) => "Custom color".to_owned(),
            (None, Some(linear)) => format!("Synced from Linear ({linear})"),
            (None, None) => format!("Default {} color", column.role.label()),
        };
        Self {
            shown: column.custom.map_or(fallback, drawn),
            fallback,
            subtitle,
            reset: if synced.is_some() {
                "Reset to Linear color"
            } else {
                "Reset to default"
            },
        }
    }
}

pub(super) fn card(sheet: &Sheet<'_>, layer: &mut Vec<El>) -> Option<El> {
    let (theme, draft) = (sheet.theme, &sheet.state.draft);
    let is_plain = draft.kind == Kind::Personal;
    // A new Linear or day board gets its columns from Linear.
    if !is_plain && draft.is_new() {
        return None;
    }
    let count = draft.columns.len();
    let columns = draft.columns.iter().enumerate();
    let mut rows: Vec<_> = columns
        .map(|(at, column)| line(sheet, (at, count), column, layer))
        .collect();
    if !is_plain {
        let footer = "Reorder with the arrows. Click a column's color dot to customize it locally; order and custom \
                      colors are kept on this Mac only.";
        return Some(form::card(
            theme,
            "Columns (from Linear)",
            Some(footer),
            rows,
        ));
    }
    let add = Button::secondary("Add Column")
        .key("add-column")
        .leading(icons::named("plus"))
        .on_press(|app: &mut AppState, _| state(app).draft.add_column());
    rows.push(row().w_full().child(add.build(theme)));
    let footer = "The role tells agents which column means In Progress, In Review and Done. Click a column's color dot \
                  to customize it.";
    Some(form::card(theme, "Columns", Some(footer), rows))
}

fn line(
    sheet: &Sheet<'_>,
    (at, count): (usize, usize),
    column: &ColumnDraft,
    layer: &mut Vec<El>,
) -> El {
    let theme = sheet.theme;
    let key = column.key;
    let called = match column.name.text.trim() {
        "" => column.role.label(),
        name => name,
    };
    let is_plain = sheet.state.draft.kind == Kind::Personal;
    let arrow = |id: &str, symbol, words: &str, step: isize, enabled: bool| {
        Button::icon(icons::named(symbol), format!("Move {called} {words}"))
            .key(format!("{id}-column-{key}"))
            .disabled(!enabled)
            .on_press(move |app: &mut AppState, _| state(app).draft.move_column(at, step))
            .build(theme)
    };
    let buttons = row()
        .gap(2.0)
        .shrink_by(0.0)
        .child(arrow("raise", "chevron.up", "up", -1, at > 0))
        .child(arrow("lower", "chevron.down", "down", 1, at + 1 < count))
        .children(is_plain.then(|| {
            Button::icon(icons::named("minus"), format!("Remove {called}"))
                .key(format!("remove-column-{key}"))
                .tint(theme.p.red_text)
                .disabled(count <= 1)
                .on_press(move |app: &mut AppState, _| {
                    let columns = &mut state(app).draft.columns;
                    if columns.len() > 1 {
                        columns.retain(|column| column.key != key);
                    }
                })
                .build(theme)
        }));
    let row = row()
        .key(format!("column-{key}"))
        .w_full()
        .center_y()
        .gap(8.0)
        .child(dot(sheet, column, called, layer));
    let row = if is_plain {
        let name = Field::new(format!("Name of {called}"), &column.name)
            .placeholder("Name")
            .padding(8.0, 4.0)
            .key(format!("column-name-{key}"))
            .invalid(column.name.text.trim().is_empty())
            .on_edit(move |app: &mut AppState| {
                let columns = &mut state(app).draft.columns;
                // There is always a column left.
                let at = at.min(columns.len() - 1);
                &mut columns[at].name
            });
        let roles = ColumnRole::ALL.iter().map(|role| {
            let name = role.label().to_owned();
            (name.clone(), name)
        });
        let menu = form::Menu {
            key: &format!("column-role-{key}"),
            label: &format!("Role of {called}"),
            options: roles.collect(),
            current: column.role.label(),
            width: 124.0,
            enabled: true,
        };
        let choose = move |app: &mut AppState, id: &str, _: &mut Tx| {
            let role = ColumnRole::ALL.iter().find(|role| role.label() == id);
            let mut columns = state(app).draft.columns.iter_mut();
            if let Some((column, role)) = columns.find(|c| c.key == key).zip(role) {
                column.role = *role;
            }
        };
        let menu = menu.build(sheet.app, theme, layer, choose);
        row.child(el().grow(1.0).min_w(0.0).child(name.build(theme)))
            .child(menu)
    } else {
        let hidden = column.hidden;
        let flip = move |app: &mut AppState, _: &mut Tx| {
            let mut columns = state(app).draft.columns.iter_mut();
            if let Some(column) = columns.find(|column| column.key == key) {
                column.hidden = !hidden;
            }
        };
        let id = format!("show-column-{key}");
        row.child(form::toggle(theme, &id, called, !hidden, flip))
            .child(el().grow(1.0).min_w(4.0))
    };
    row.child(buttons)
}

fn dot(sheet: &Sheet<'_>, column: &ColumnDraft, called: &str, layer: &mut Vec<El>) -> El {
    let theme = sheet.theme;
    let key = column.key;
    let look = &sheet.app.settings().appearance;
    let colors = Colors::of(&theme.p, look, column);
    let open = &sheet.state.color;
    let shown = colors.shown;
    let face = el()
        .key(format!("column-color-{key}"))
        .padding(5.0)
        .radius(radius::SM)
        .hover_fill(theme.p.ink().with_alpha(0.06).color())
        .role("button")
        .label(format!("Color of {called}, {}", colors.subtitle))
        .help(&colors.subtitle)
        .focusable(true)
        .press_on_return()
        .on_press(move |app: &mut AppState, _: &mut Tx| {
            let open = &mut state(app).color;
            let is_open = open.column == Some(key);
            *open = OpenColor {
                column: (!is_open).then_some(key),
                picker: ColorPickerState::new(shown),
            };
        })
        .child(status_dot(shown, 11.0));
    let id = format!("color-of-{key}");
    let trigger = PopoverTrigger {
        key: &id,
        label: &format!("Color of {called}"),
        open: open.column == Some(key),
        button: views::ring(theme, face),
    };
    let content = || {
        let choice = ColorChoice {
            title: called,
            subtitle: Some(&colors.subtitle),
            color: colors.shown,
            custom: column.custom.map(drawn),
            fallback: colors.fallback,
            reset_label: colors.reset,
        };
        let pick = move |app: &mut AppState, color: Option<ThemeColor>, _: &mut Tx| {
            let mut columns = state(app).draft.columns.iter_mut();
            if let Some(column) = columns.find(|column| column.key == key) {
                column.custom = color.and_then(|color| HexColor::parse(&color.hex()));
            }
        };
        status_color_picker(theme, &open.picker, &choice, picker, pick)
    };
    let close = |app: &mut AppState, _: &mut Tx| state(app).color.column = None;
    popover(theme, trigger, content, close, layer)
}

fn picker(app: &mut AppState) -> &mut ColorPickerState {
    &mut state(app).color.picker
}
