//! Appearance: the theme, light or dark, and how much colour the boards have.

use std::sync::Arc;

use clawban_domain::board::column::ColumnRole;
use clawban_domain::color::HexColor;
use clawban_integrations::theme_sync::T3Theme;
use clawban_kit::theme::{AppearanceMode, CLASSIC_ID, Palette, Theme, ThemeColor, ThemeDefinition};
use clawban_kit::tokens::{REGULAR, SEMIBOLD, TypeRole, radius};
use clawban_kit::ui::{
    Button, ColorChoice, ColorPickerState, PopoverTrigger, icons, mono_badge, popover, rule,
    segmented, status_color_picker, status_dot,
};
use clawban_store::settings::{self, Appearance, RoleKey, SYNC_THEME};
use rune::{El, Tx, col, el, icon, row};

use super::catalog::Section;
use super::followed;
use super::group::change;
use super::outside::Outside;
use super::{Shown, buttons, card, disclosure, form, look_up, state};
use crate::screens::board::columns::{drawn, role_color};
use crate::shell::command::Command;
use crate::shell::state::{self as shell, AppState};
use crate::shell::views;

/// Tiles in a row.
const COLUMNS: usize = 4;
const TILE: f32 = 40.0;

#[derive(Default)]
pub(super) struct Look {
    /// The demo's theme from T3 Code, which it doesn't follow. Elsewhere it is `AppState::t3_theme`.
    pub t3: Option<Arc<T3Theme>>,
    pub colors_open: bool,
    /// The role whose colour is being picked.
    color: Option<ColumnRole>,
    picker: ColorPickerState,
}

pub(super) fn load(app: &mut AppState, tx: &mut Tx) {
    let outside = Outside::of(app);
    if matches!(outside, Outside::Demo) {
        return;
    }
    let desk = app
        .engine()
        .and_then(clawban_engine::engine::Engine::services);
    // The user's own themes are on offer whichever theme is picked.
    let read = move || {
        if let Some(desk) = &desk {
            desk.theme.refresh();
        }
    };
    look_up(app, tx, read, |_, (), _| {});
}

pub(super) fn section(shown: &Shown<'_>, layer: &mut Vec<El>) -> El {
    let (theme, look) = (shown.theme, &shown.settings.appearance);
    let t3 = shown.app.t3_theme().or_else(|| shown.state.look.t3.clone());
    let options = options(t3.as_deref());
    let menu = form::Menu {
        key: "theme",
        label: "Theme",
        options: options
            .iter()
            .map(|(id, long, _)| (id.clone(), long.clone()))
            .collect(),
        current: &look.theme,
        width: 220.0,
        enabled: true,
    };
    let choose = |app: &mut AppState, id: &str, tx: &mut Tx| {
        app.run(Command::Theme(id.to_owned()), tx);
    };
    let menu = menu.build(shown.app, theme, layer, choose);
    let mut rows = vec![
        form::labelled(theme, "Theme", menu),
        swatches(shown, &options, t3.as_deref()),
    ];
    if look.theme == SYNC_THEME {
        rows.push(following(shown, t3.as_deref()));
    }
    let has_both = shown.app.has_both_appearances(&look.theme);
    if look.theme != SYNC_THEME && has_both {
        rows.push(rule(theme));
        rows.push(form::labelled(theme, "Appearance", mode(shown)));
    }
    rows.push(rule(theme));
    rows.push(
        form::toggle(
            theme,
            "status-colors",
            "Color columns and cards by status",
            look.status_colors,
            |app, tx| change(app, tx, |g: &mut Appearance| g.status_colors = !g.status_colors),
        )
        .help(
            "Tints each column and its cards in the column's color: Backlog, To Do, In Progress and so on.",
        ),
    );
    rows.push(
        form::toggle(
            theme,
            "sync-status-colors",
            "Sync status colors from Linear",
            look.sync_linear_status_colors,
            |app, tx| {
                change(app, tx, |g: &mut Appearance| {
                    g.sync_linear_status_colors = !g.sync_linear_status_colors;
                });
            },
        )
        .help(
            "Uses each workflow state's color from Linear when available. Columns you customize keep their own color.",
        ),
    );
    rows.extend(role_colors(shown, layer));
    rows.push(rule(theme));
    rows.push(
        form::toggle(
            theme,
            "loud-working-cards",
            "Animated border while an agent is working",
            look.loud_working_cards,
            |app, tx| {
                change(app, tx, |g: &mut Appearance| {
                    g.loud_working_cards = !g.loud_working_cards;
                });
            },
        )
        .help("A light circles the border of a card an agent is working on."),
    );
    let footer = "Sync with T3 Code follows your active T3 theme, light/dark appearance, split light/dark halves, and \
                  custom themes in ~/.t3/userdata/themes.";
    card(shown, Section::Appearance, Some(footer), rows)
}

/// Each theme's id, its name in the menu and its name under its tile.
fn options(t3: Option<&T3Theme>) -> Vec<(String, String, String)> {
    let option =
        |id: &str, long: &str, short: &str| (id.to_owned(), long.to_owned(), short.to_owned());
    let mut all = vec![
        option(SYNC_THEME, "Sync with T3 Code", "Sync with T3"),
        option(CLASSIC_ID, "Clawban Classic", "Classic"),
    ];
    let made = t3.into_iter().flat_map(|t3| &t3.custom);
    let themes = ThemeDefinition::built_in();
    let themes = themes.into_iter().chain(made.map(followed::custom));
    all.extend(themes.map(|t| option(&t.id, &t.name, &t.name)));
    all
}

fn swatches(shown: &Shown<'_>, options: &[(String, String, String)], t3: Option<&T3Theme>) -> El {
    let mode = shown.settings.appearance.mode;
    let system_dark = shown.app.is_system_dark();
    let side = shell::appearance(mode, system_dark);
    let colors = |id: &str| shell::palette(shown.app.theme_id(id), t3, side, system_dark);
    let rows = options.chunks(COLUMNS).map(|line| {
        let tiles = line
            .iter()
            .map(|(id, long, short)| tile(shown, (id, long, short), &colors(id)));
        let rest = (line.len()..COLUMNS).map(|_| el().grow(1.0).flex_basis(0.0));
        row()
            .w_full()
            .gap(8.0)
            .children(tiles.map(|tile| tile.grow(1.0).flex_basis(0.0).min_w(0.0)))
            .children(rest)
    });
    col()
        .key("theme-tiles")
        .role("group")
        .label("Themes")
        .w_full()
        .gap(8.0)
        .py(2.0)
        .children(rows)
}

/// A small board in the theme's own colours: the sidebar, an accent and two cards.
fn tile(shown: &Shown<'_>, (id, long, short): (&str, &str, &str), look: &Palette) -> El {
    let theme = shown.theme;
    let p = &theme.p;
    let is_on = shown.settings.appearance.theme == id;
    let bar = |height: f32| {
        el().w_full()
            .h(height)
            .radius(2.0)
            .fill(look.card.color())
            .border(0.5, look.hairline.color())
    };
    let board = col()
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .gap(3.0)
        .padding(3.0)
        .radius(3.0)
        .fill(look.column.color())
        .child(el().size(24.0, 4.0).radius(1.5).fill(look.accent.color()))
        .child(bar(10.0))
        .child(bar(8.0));
    let (ring, width) = if is_on {
        (p.focus_ring, 1.75)
    } else {
        (look.hairline_strong, 1.0)
    };
    let picture = row()
        .w_full()
        .h(TILE)
        .gap(3.0)
        .padding(4.0)
        .radius(radius::MD)
        .fill(look.canvas.color())
        .border(width, ring.color())
        .child(el().w(14.0).h_full().radius(2.0).fill(look.sidebar.color()))
        .child(board);
    let (ink, weight) = if is_on {
        (p.text, SEMIBOLD)
    } else {
        (p.text_dim, REGULAR)
    };
    let mark = (id == SYNC_THEME).then(|| {
        let mark = icons::named("arrow.triangle.2.circlepath");
        icon(mark, theme.t.icon_size(TypeRole::Micro)).color(ink.color())
    });
    let name = theme.styled(short, theme.t.font_weight(TypeRole::Meta, weight), ink);
    let id = id.to_owned();
    let face = col()
        .key(format!("theme-{id}"))
        .gap(4.0)
        .radius(radius::MD)
        .role("button")
        .label(long)
        .a11y_selected(is_on)
        .focusable(true)
        .press_on_return()
        .on_press(move |app: &mut AppState, tx: &mut Tx| app.run(Command::Theme(id.clone()), tx))
        .child(picture)
        .child(
            row()
                .center_y()
                .gap(3.0)
                .children(mark)
                .child(name.max_lines(1).truncate()),
        );
    views::ring(theme, face)
}

fn following(shown: &Shown<'_>, t3: Option<&T3Theme>) -> El {
    let theme = shown.theme;
    let said = match t3 {
        Some(t3) => {
            let (followed, side) = followed::followed(t3, shown.app.is_system_dark());
            format!("Following T3 Code: {} ({})", followed.name, side.label())
        }
        None if shown.app.theme_id(SYNC_THEME) == CLASSIC_ID => {
            "T3 Code theme not detected — using Clawban Classic".to_owned()
        }
        None => "T3 Code theme not detected — using T3 Code's default theme".to_owned(),
    };
    let refresh = Button::secondary("Refresh")
        .key("refresh-theme")
        .on_press(load);
    buttons([
        status_dot(theme.p.accent, 7.0),
        form::note(theme, said)
            .key("followed-theme")
            .role("status")
            .shrink()
            .grow(1.0),
        refresh.build(theme),
    ])
}

fn mode(shown: &Shown<'_>) -> El {
    let modes = AppearanceMode::ALL;
    let labels = modes.map(AppearanceMode::label);
    let current = match shown.settings.appearance.mode {
        settings::AppearanceMode::System => AppearanceMode::System,
        settings::AppearanceMode::Dark => AppearanceMode::Dark,
        settings::AppearanceMode::Light => AppearanceMode::Light,
    };
    let at = modes.iter().position(|mode| *mode == current).unwrap_or(0);
    segmented(
        shown.theme,
        "Appearance",
        &labels,
        at,
        |app: &mut AppState, at, tx| {
            let mode = match AppearanceMode::ALL.get(at) {
                Some(AppearanceMode::Dark) => settings::AppearanceMode::Dark,
                Some(AppearanceMode::Light) => settings::AppearanceMode::Light,
                _ => settings::AppearanceMode::System,
            };
            app.run(Command::Appearance(mode), tx);
        },
    )
    .key("appearance-mode")
}

/// The colour a kind of column has: the user's own, else the theme's.
fn shown_color(theme: &Theme, look: &Appearance, role: ColumnRole) -> ThemeColor {
    let own = look.role_colors.get(&RoleKey(role)).copied();
    own.map_or(role_color(role, theme), drawn)
}

fn role_colors(shown: &Shown<'_>, layer: &mut Vec<El>) -> Vec<El> {
    let (theme, look) = (shown.theme, &shown.settings.appearance);
    let is_open = shown.state.look.colors_open;
    let dots = ColumnRole::ALL.map(|role| status_dot(shown_color(theme, look, role), 8.0));
    let mut rows = vec![disclosure(
        theme,
        ("role-colors", "Default status colors"),
        is_open,
        Some(row().center_y().gap(5.0).children(dots).a11y_hidden()),
        |app, _| {
            let look = &mut state(app).look;
            look.colors_open = !look.colors_open;
        },
    )];
    if !is_open {
        return rows;
    }
    for role in ColumnRole::ALL {
        let own = look.role_colors.get(&RoleKey(role)).copied();
        let badge = own.map(|own| mono_badge(theme, own.to_string(), None));
        rows.push(
            row()
                .key(format!("role-{}", role.label()))
                .w_full()
                .center_y()
                .gap(8.0)
                .child(theme.text(role.label(), TypeRole::Body, theme.p.text))
                .child(el().grow(1.0).min_w(4.0))
                .children(badge)
                .child(picker(shown, role, own, layer)),
        );
    }
    if !look.role_colors.is_empty() {
        let reset = Button::secondary("Reset All to Theme Defaults")
            .key("reset-role-colors")
            .on_press(|app: &mut AppState, tx| {
                change(app, tx, |g: &mut Appearance| g.role_colors.clear());
            });
        rows.push(buttons([el().grow(1.0), reset.build(theme)]).key("reset-colors"));
    }
    rows
}

fn picker(shown: &Shown<'_>, role: ColumnRole, own: Option<HexColor>, layer: &mut Vec<El>) -> El {
    let theme = shown.theme;
    let open = &shown.state.look;
    let label = role.label();
    let color = shown_color(theme, &shown.settings.appearance, role);
    let subtitle = if own.is_some() {
        "Custom default"
    } else {
        "Theme default"
    };
    let face = el()
        .key(format!("role-color-{label}"))
        .padding(5.0)
        .radius(radius::SM)
        .hover_fill(theme.p.ink().faded(0.06))
        .role("button")
        .label(format!("Color of {label}, {subtitle}"))
        .help(subtitle)
        .focusable(true)
        .press_on_return()
        .on_press(move |app: &mut AppState, _: &mut Tx| {
            let look = &mut state(app).look;
            look.color = (look.color != Some(role)).then_some(role);
            look.picker = ColorPickerState::new(color);
        })
        .child(status_dot(color, 11.0));
    let id = format!("color-of-role-{label}");
    let trigger = PopoverTrigger {
        key: &id,
        label: &format!("Color of {label}"),
        open: open.color == Some(role),
        button: views::ring(theme, face),
    };
    let content = || {
        let choice = ColorChoice {
            title: label,
            subtitle: Some(subtitle),
            color,
            custom: own.map(drawn),
            fallback: role_color(role, theme),
            reset_label: "Reset to theme default",
        };
        let pick = move |app: &mut AppState, color: Option<ThemeColor>, tx: &mut Tx| {
            let color = color.and_then(|color| HexColor::parse(&color.hex()));
            change(app, tx, |g: &mut Appearance| match color {
                Some(color) => {
                    g.role_colors.insert(RoleKey(role), color);
                }
                None => {
                    g.role_colors.remove(&RoleKey(role));
                }
            });
        };
        status_color_picker(theme, &open.picker, &choice, typed_color, pick)
    };
    let close = |app: &mut AppState, _: &mut Tx| state(app).look.color = None;
    popover(theme, trigger, content, close, layer)
}

fn typed_color(app: &mut AppState) -> &mut ColorPickerState {
    &mut state(app).look.picker
}
