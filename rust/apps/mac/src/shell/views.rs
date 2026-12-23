//! The window: the sidebar, the screen beside it with its panel, and what lies over them.

use clawban_engine::command::{PanelEdit, UiCommand};
use clawban_kit::effects::with_native_loops;
use clawban_kit::theme::{Appearance, CLASSIC_ID, Theme, ThemeColor};
use clawban_kit::tokens::{TypeRole, radius};
use clawban_kit::ui::Button;
use clawban_kit::ui::icons;
use clawban_kit::ui::toasts;
use clawban_store::settings::panel_width::Panel;
use clawban_store::settings::{AppearanceMode, SYNC_THEME};
use rune::{ColorScheme, Cursor, Cx, El, Icon, col, el, row};

use super::command::Command;
use super::route::{Area, Route};
use super::state::{AppState, Phase};
use super::{dialogs, sidebar, states, toolbar};
use crate::screens;
use crate::screens::settings::followed;

/// The app's own drawing of an SF Symbol.
pub fn icon(name: &str) -> &'static Icon {
    icons::named(name)
}

/// The keyboard focus ring every control draws.
pub fn ring(theme: &Theme, el: El) -> El {
    el.focus_ring(2.0, 1.0, theme.p.accent.color())
}

/// Light or dark for what macOS draws: menus, the title bar and dialogs.
pub fn color_scheme(app: &AppState) -> ColorScheme {
    let appearance = &app.settings().appearance;
    if app.theme_id(&appearance.theme) == CLASSIC_ID {
        return ColorScheme::Dark;
    }
    let t3 = app.t3_theme();
    if let Some(t3) = t3.as_deref().filter(|_| appearance.theme == SYNC_THEME) {
        let side = |system_dark| followed::followed(t3, system_dark).1;
        return match (side(false), side(true)) {
            (Appearance::Light, Appearance::Dark) => ColorScheme::System,
            (Appearance::Light, _) => ColorScheme::Light,
            (Appearance::Dark, _) => ColorScheme::Dark,
        };
    }
    let theme = super::state::definition(&appearance.theme, t3.as_deref());
    match appearance.mode {
        AppearanceMode::System if app.has_both_appearances(&appearance.theme) => {
            ColorScheme::System
        }
        mode => {
            let preferred = super::state::appearance(mode, true);
            match theme.resolved_appearance(preferred) {
                Appearance::Light => ColorScheme::Light,
                Appearance::Dark => ColorScheme::Dark,
            }
        }
    }
}

/// In the middle of the window, over everything, with the rest dimmed.
pub fn over(panel: El) -> El {
    col()
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .center()
        .fill(ThemeColor::rgba(0.0, 0.0, 0.0, 0.35).color())
        .child(panel)
}

/// Whether something modal is open: a sheet, a dialog, or a popover that takes every press. Rune hides native views
/// behind one, so what moves for hours is drawn by Rune until it closes.
fn is_behind_a_modal(app: &AppState) -> bool {
    app.sheet.is_some()
        || app.dialog.is_some()
        || app.chats().is_some_and(|own| own.picker.is_some())
        || app.canvases().is_some_and(|own| own.deleting.is_some())
        || app.board_screen().is_some_and(|own| own.popover.is_some())
        || app.missions().is_some_and(|own| own.ask.is_some())
        || app.prs().is_some_and(|own| own.picking)
        || app
            .reviews()
            .is_some_and(|own| own.sheets.contains_key(&app.selected))
}

/// The window as a running app shows it: macOS moves what moves for hours. A picture has only what Rune draws.
pub fn on_screen(app: &AppState, cx: &mut Cx<AppState>) -> El {
    with_native_loops(cx, !is_behind_a_modal(app), |cx| window(app, cx))
}

pub fn window(app: &AppState, cx: &mut Cx<AppState>) -> El {
    app.note_system_dark(cx.system_dark());
    let theme = app.theme();
    let p = &theme.p;
    let mut layer = Vec::new();
    let sidebar = app
        .sidebar_shown
        .then(|| sidebar::view(app, &theme, &mut layer));
    let width = cx.window_width() - sidebar_width(app);
    let detail = col()
        .key("detail")
        .role("main")
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .fill(p.canvas.color())
        .child(toolbar::view(app, &theme, width))
        .children(landing(app, &theme))
        .child(content(app, cx, &theme));
    let toasts = toasts(
        &theme,
        &app.toasts,
        |app: &mut AppState| &mut app.toasts,
        |app: &mut AppState, id, _, tx| app.toasts.finish_action(id, true, tx.clock()),
    )
    .pin(None, Some(toolbar::HEIGHT + 10.0), Some(14.0), None);
    let sheet = sheet(app, cx, &theme);
    el().w_full()
        .h_full()
        .fill(p.canvas.color())
        .child(
            row()
                .key("window")
                .w_full()
                .h_full()
                .children(sidebar)
                .child(detail),
        )
        .children(sheet)
        .children(dialogs::view(app, &theme))
        .children(layer)
        .child(toasts)
}

/// The room the sidebar takes.
pub fn sidebar_width(app: &AppState) -> f32 {
    if app.sidebar_shown {
        points(app.ui().panels.width(Panel::Sidebar))
    } else {
        0.0
    }
}

/// The screen on show and the panel at its edge, or what the app is waiting for.
fn content(app: &AppState, cx: &mut Cx<AppState>, theme: &Theme) -> El {
    let area = row().w_full().grow(1.0).min_h(0.0);
    let Phase::Ready(_) = &app.phase else {
        return area.child(states::view(app, theme));
    };
    let Some(route) = app.main_route() else {
        return area.child(states::no_board(app, theme));
    };
    let main = (screens::at(route).view)(app, cx);
    let main = el().grow(1.0).min_w(0.0).h_full().child(main);
    let panel = app.panel_route().map(|route| panel(app, route, cx, theme));
    area.child(main).children(panel)
}

fn panel(app: &AppState, route: Route, cx: &mut Cx<AppState>, theme: &Theme) -> El {
    let p = &theme.p;
    let ui = app.ui();
    let width = if route == Route::Card {
        ui.panels.width(Panel::Card)
    } else {
        app.selected.map_or(0.0, |board| {
            clawban_engine::query::captain_width(&ui, board)
        })
    };
    let screen = screens::at(route);
    let frame = row()
        .key("panel")
        .role("complementary")
        .label(screen.title)
        .w(points(width))
        .shrink_by(0.0)
        .h_full()
        .fill(p.column.color())
        .child(el().w(1.0).h_full().fill(p.hairline.color()));
    if screen.draws_own_bar {
        let body = col().grow(1.0).min_w(0.0).h_full();
        return frame
            .child(body.child((screen.view)(app, cx)))
            .child(resize_handle(width, f64::from(cx.window_width())));
    }
    let title = theme
        .text(screen.title, TypeRole::Meta, p.text_dim)
        .role("heading");
    let close = Button::icon(&icons::XMARK, "Close panel")
        .key("close-panel")
        .on_press(|app: &mut AppState, tx| app.run(Command::ClosePanel, tx));
    let bar = row()
        .w_full()
        .center_y()
        .px(12.0)
        .min_h(theme.t.workspace_header())
        .child(title)
        .child(el().grow(1.0))
        .child(close.build(theme));
    frame.child(
        col().grow(1.0).min_w(0.0).h_full().child(bar).child(
            el().w_full()
                .grow(1.0)
                .min_h(0.0)
                .child((screen.view)(app, cx)),
        ),
    )
}

/// Over the panel's edge, a few points wider than it: drag it to make the captain's panel wider.
fn resize_handle(width: f64, window: f64) -> El {
    el().key("resize-panel")
        .absolute(-4.0, 0.0)
        .w(9.0)
        .h_full()
        .cursor(Cursor::ResizeEw)
        .a11y_hidden()
        .on_drag(move |app: &mut AppState, drag, tx| {
            if drag.phase == rune::Phase::Down {
                drag.data = points(width);
                return;
            }
            let Some(board) = app.selected else { return };
            // The board and this panel share what the sidebar leaves.
            let sidebar = f64::from(sidebar_width(app));
            let (start, moved) = (f64::from(drag.data), f64::from(drag.dx));
            let wide = Panel::Captain
                .limits()
                .dragged(start, moved, window - sidebar);
            let edit = PanelEdit::Width(wide);
            app.apply(UiCommand::Panel { board, edit }, tx);
        })
}

/// A width from the view state, as Rune takes them.
#[expect(clippy::cast_possible_truncation, reason = "a width in points")]
pub fn points(width: f64) -> f32 {
    width as f32
}

fn sheet(app: &AppState, cx: &mut Cx<AppState>, theme: &Theme) -> Option<El> {
    let sheet = app.sheet.as_ref()?;
    debug_assert_eq!(sheet.route.area(), Area::Sheet);
    let screen = screens::at(sheet.route);
    let (width, height) = screen.size;
    let panel = col()
        .key("sheet")
        .role("dialog")
        .label(screen.title)
        .w(width)
        .h(height)
        .radius(radius::LG)
        .fill(theme.p.canvas.color())
        .border(1.0, theme.p.hairline_strong.color())
        .modal(false, |app: &mut AppState| app.sheet = None)
        .child((screen.view)(app, cx));
    Some(over(panel))
}

/// The bar after a click on a notification: what it was and who asked.
fn landing(app: &AppState, theme: &Theme) -> Option<El> {
    let landing = app.landing.as_ref()?;
    let p = &theme.p;
    let agent = landing.origin.card.filter(|id| {
        let view = app.view();
        let card = view.as_ref().and_then(|view| view.card(*id));
        card.and_then(|c| c.agent.as_ref())
            .is_some_and(super::open::can_open)
    });
    let runtime =
        agent.and_then(|id| Some(app.view()?.card(id)?.agent.as_ref()?.effective_runtime()));
    let open = agent.zip(runtime).map(|(card, runtime)| {
        Button::secondary(super::open::label(runtime))
            .key("landing-open")
            .on_press(move |app: &mut AppState, tx| app.run(Command::OpenAgentApp(card), tx))
            .build(theme)
    });
    let close = Button::icon(&icons::XMARK, "Dismiss")
        .key("landing-dismiss")
        .on_press(|app: &mut AppState, _| app.landing = None);
    Some(
        row()
            .key("landing")
            .role("status")
            .label(landing.text())
            .w_full()
            .center_y()
            .gap(8.0)
            .px(12.0)
            .py(6.0)
            .fill(p.selection_fill.color())
            .child(
                theme
                    .text(landing.text(), TypeRole::Body, p.text)
                    .truncate()
                    .a11y_hidden(),
            )
            .child(el().grow(1.0))
            .children(open)
            .child(close.build(theme)),
    )
}
