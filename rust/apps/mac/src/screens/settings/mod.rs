//! Settings: a rail of categories with a search over it, and the chosen category's sections beside it. The rows the
//! sections share with the other sheets are in `form`. A change counts at once; there is no Save.

mod appearance;
mod ask;
mod captain;
pub mod catalog;
mod finder;
pub mod fixtures;
pub mod followed;
pub mod form;
mod grafana;
mod group;
mod hex;
#[cfg(test)]
mod hex_tests;
pub mod label_picker;
mod linear;
mod links;
mod mcp;
mod models;
mod notifications;
pub mod outside;
mod readiness;
pub mod repos;
pub(in crate::screens) mod reviews;
mod rex;
mod scenes;
pub mod services;
pub mod setup;
mod system;
mod t3;
#[cfg(test)]
pub mod testing;
#[cfg(test)]
mod tests;
mod texts;

use clawban_engine::events::Change;
use clawban_kit::theme::Theme;
use clawban_kit::tokens::{REGULAR, SEMIBOLD, TypeRole, radius};
use clawban_kit::ui::{Button, ErrorState, icons, rule, workspace_header};
use clawban_store::settings::Settings;
use rune::{Cx, El, ScrollSpec, Tx, col, el, icon, row};

use self::catalog::{Category, Section, section_of};
use super::Screen;
use crate::shell::after_panic::AfterPanic;
use crate::shell::route::{About, Route, Sheet};
use crate::shell::state::AppState;
use crate::shell::views;

pub const SCREEN: Screen = Screen {
    init: |states| states.insert(form::OpenMenu::default()),
    scenes: scenes::ALL,
    poll,
    size: (760.0, 620.0),
    has_draft: |app| app.screens.get::<Window>().is_some_and(Window::has_draft),
    on_change: |app, change, tx| {
        // What macOS draws follows T3 Code too.
        if *change == Change::ThemeChanged {
            tx.set_color_scheme(views::color_scheme(app));
        }
        let shown = app.screens.get::<Window>().filter(|w| w.of.is_some());
        let shows_t3 = shown.is_some_and(|w| w.category == Category::T3);
        if *change == Change::T3ConnectionChanged && shows_t3 {
            t3::load(app, tx);
        }
    },
    ..Screen::new(Route::Settings, ("settings", "Settings"), view)
};

const RAIL: f32 = 198.0;
/// How long a section that was jumped to stays lit, in seconds.
const LIT: f64 = 1.4;
/// How far under the top of the page a section that was jumped to comes to stand.
const UNDER_TOP: f32 = 12.0;

/// What the window keeps while it is up.
#[derive(Default)]
struct Window {
    /// What it was opened for; `None` while it isn't up.
    of: Option<About>,
    /// Counts what was asked for, and where the count was when the window opened, so an answer that comes too late is
    /// dropped.
    asked: u64,
    opened_at: u64,
    category: Category,
    /// The section that was jumped to, and until when it is lit.
    lit: Option<(Section, f64)>,
    finder: finder::Finder,
    texts: texts::Texts,
    look: appearance::Look,
    linear: linear::Linear,
    grafana: grafana::Grafana,
    hex: hex::Hex,
    links: links::Apps,
    due_today: captain::Building,
    reviews: reviews::Reviews,
    t3: t3::T3,
    rex: rex::Rex,
    mcp: mcp::Mcp,
    alerts: notifications::Alerts,
    system: system::System,
    /// For the tour; `None` until it was looked up.
    tools: Option<setup::Tools>,
}

impl Window {
    /// Marks a new question; its answer counts only while [`Self::is_current`] with the number.
    fn ask(&mut self) -> u64 {
        self.asked += 1;
        self.asked
    }

    /// Whether the window is still the one that asked.
    fn is_current(&self, asked: u64) -> bool {
        self.of.is_some() && asked > self.opened_at
    }

    /// The rest is saved as it is typed. These wait for their button.
    fn has_draft(&self) -> bool {
        let typed = [&self.linear.key, &self.grafana.token, &self.rex.new_arg];
        let is_typed = typed.iter().any(|field| !field.text.trim().is_empty());
        self.of.is_some() && (is_typed || self.reviews.has_draft())
    }

    fn is_lit(&self, section: Section) -> bool {
        self.lit.is_some_and(|(lit, _)| lit == section)
    }
}

/// The window's own; it is there while the window is.
fn state(app: &mut AppState) -> &mut Window {
    form::kept(app)
}

fn fresh(app: &AppState, about: About, asked: u64) -> Window {
    let settings = app.settings();
    let category = match about {
        About::Service(service) => Category::of(section_of(service)),
        About::Section(section) => Category::of(section),
        _ => Category::default(),
    };
    Window {
        of: Some(about),
        asked,
        opened_at: asked,
        category,
        texts: texts::Texts::of(&settings),
        reviews: reviews::Reviews::of(app),
        ..Window::default()
    }
}

/// Asks away in the background, and hands the answer over if the window still wants it.
fn look_up<T: AfterPanic + Send + 'static>(
    app: &mut AppState,
    tx: &mut Tx,
    work: impl FnOnce() -> T + Send + 'static,
    done: impl FnOnce(&mut AppState, T, &mut Tx) + Send + 'static,
) {
    let asked = state(app).ask();
    app.in_background(
        work,
        move |app, found, tx| {
            if state(app).is_current(asked) {
                done(app, found, tx);
            }
        },
        tx,
    );
}

/// What a section is drawn from.
struct Shown<'a> {
    app: &'a AppState,
    theme: &'a Theme,
    state: &'a Window,
    settings: &'a Settings,
}

fn view(app: &AppState, _: &mut Cx<AppState>) -> El {
    let Some(sheet) = &app.sheet else {
        return col();
    };
    let state = app.screens.get::<Window>();
    let state = state.filter(|state| state.of.as_ref() == Some(&sheet.about));
    let theme = app.theme();
    let settings = app.settings();
    let mut layer = Vec::new();
    let shown = state.map(|state| {
        let shown = Shown {
            app,
            theme: &theme,
            state,
            settings: &settings,
        };
        row()
            .w_full()
            .h_full()
            .clip_corners([radius::LG - 1.0; 4])
            .child(rail(&shown))
            .child(el().w(1.0).h_full().fill(theme.p.hairline.color()))
            .child(pane(&shown, &mut layer))
    });
    // The sheet's own border stays in sight around it.
    let shown = shown.map(|shown| el().w_full().h_full().padding(1.0).child(shown));
    let (opened, closed) = (sheet.about.clone(), sheet.about.clone());
    col()
        .key(format!("settings-{:?}", sheet.about))
        .w_full()
        .h_full()
        .children(shown)
        .children(layer)
        .on_mount(move |app: &mut AppState, tx| {
            open(app, &opened, tx);
            tx.focus(finder::FIELD, false);
        })
        .on_unmount(move |app: &mut AppState, tx| {
            if is_open_for(app, &closed) {
                texts::save(app, tx);
                self::state(app).of = None;
            }
        })
}

impl AppState {
    /// Saves what was just typed in an open Settings window.
    pub fn save_settings_text(&mut self, tx: &mut Tx) {
        let window = self.screens.get::<Window>();
        if window.is_some_and(|window| window.of.is_some()) {
            texts::save(self, tx);
        }
    }
}

fn is_open_for(app: &AppState, about: &About) -> bool {
    let state = app.screens.get::<Window>();
    state.is_some_and(|state| state.of.as_ref() == Some(about))
}

/// Fills the window in. One that is filled in for this already, as scenes do, stays.
fn open(app: &mut AppState, about: &About, tx: &mut Tx) {
    if is_open_for(app, about) {
        return;
    }
    let asked = app.screens.get::<Window>().map_or(0, |w| w.asked);
    let made = fresh(app, about.clone(), asked);
    app.screens.insert(made);
    match about {
        About::Service(service) => light(app, section_of(*service), tx),
        About::Section(section) => light(app, *section, tx),
        _ => {}
    }
    let category = state(app).category;
    load(app, category, tx);
}

/// Finds out what a category shows. Nothing is looked up for one that isn't on show.
fn load(app: &mut AppState, category: Category, tx: &mut Tx) {
    match category {
        Category::Appearance => appearance::load(app, tx),
        Category::Integrations => {
            linear::load(app, tx);
            grafana::load(app, tx);
            hex::load(app, tx);
        }
        Category::Links => links::load(app),
        Category::T3 => t3::load(app, tx),
        Category::Rex => rex::load(app, tx),
        Category::Mcp => mcp::load(app, tx),
        Category::Notifications => notifications::load(app, tx),
        Category::System => system::load(app, tx),
        Category::Captain | Category::Reviews => {}
    }
}

/// Looks at the page's services again: they keep their keys in one file.
fn load_all(app: &mut AppState, tx: &mut Tx) {
    load(app, Category::Integrations, tx);
}

fn show(app: &mut AppState, category: Category, tx: &mut Tx) {
    if state(app).category != category {
        texts::save(app, tx);
        state(app).category = category;
        load(app, category, tx);
    }
}

fn light(app: &mut AppState, section: Section, tx: &mut Tx) {
    let until = tx.clock() + LIT;
    state(app).lit = Some((section, until));
    tx.wake_at(until);
}

/// Goes to a section and lights it up.
fn jump(app: &mut AppState, section: Section, tx: &mut Tx) {
    light(app, section, tx);
    if state(app).category == Category::of(section) {
        tx.scroll_key_to(card_key(section), UNDER_TOP);
    } else {
        // The page scrolls to it once it is there.
        show(app, Category::of(section), tx);
    }
}

/// Opens Settings on `section`, or jumps to it if Settings is already open on another category.
pub fn show_section(app: &mut AppState, section: Section, tx: &mut Tx) {
    let is_open = app
        .sheet
        .as_ref()
        .is_some_and(|sheet| sheet.route == Route::Settings);
    if is_open && app.screens.get::<Window>().is_some_and(|w| w.of.is_some()) {
        if state(app).category == Category::of(section) {
            tx.scroll_key_to(card_key(section), UNDER_TOP);
        } else {
            jump(app, section, tx);
        }
        return;
    }
    app.sheet = Some(Sheet {
        route: Route::Settings,
        about: About::Section(section),
    });
}

fn poll(app: &mut AppState, now: f64, tx: &mut Tx) -> bool {
    if app.screens.get::<Window>().is_none_or(|w| w.of.is_none()) {
        return false;
    }
    let is_over = state(app).lit.is_some_and(|(_, until)| now >= until);
    if is_over {
        state(app).lit = None;
    }
    texts::poll(app, now, tx) || is_over
}

fn rail(shown: &Shown<'_>) -> El {
    let theme = shown.theme;
    let p = &theme.p;
    let label = theme.t.font(TypeRole::Micro).tracking(0.6);
    let heading = theme
        .styled("SETTINGS", label, p.sidebar_muted)
        .role("heading")
        .label("Settings")
        .px(8.0)
        .pt(8.0)
        .pb(4.0);
    let categories = Category::ALL.map(|category| rail_row(shown, category));
    col()
        .key("settings-rail")
        .role("navigation")
        .label("Settings")
        .w(theme.t.scaled(RAIL))
        .shrink_by(0.0)
        .h_full()
        .fill(p.sidebar.color())
        .child(
            el().w_full()
                .px(10.0)
                .pt(12.0)
                .pb(10.0)
                .child(finder::view(shown)),
        )
        .child(rule(theme))
        .child(
            col()
                .key("settings-categories")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec::default())
                .child(
                    col()
                        .w_full()
                        .gap(2.0)
                        .px(8.0)
                        .pb(12.0)
                        .child(heading)
                        .children(categories),
                ),
        )
}

fn rail_row(shown: &Shown<'_>, category: Category) -> El {
    let theme = shown.theme;
    let p = &theme.p;
    let (title, symbol, _) = category.about();
    let is_on = shown.state.category == category;
    let is_lit = shown
        .state
        .lit
        .is_some_and(|(section, _)| Category::of(section) == category);
    let (ink, weight) = if is_on {
        (p.sidebar_text, SEMIBOLD)
    } else {
        (p.sidebar_muted, REGULAR)
    };
    let border = match (is_lit, is_on) {
        (true, _) => p.focus_ring,
        (false, true) => p.selection_border,
        (false, false) => p.sidebar.with_alpha(0.0),
    };
    let face = row()
        .key(format!("category-{title}"))
        .w_full()
        .center_y()
        .gap(8.0)
        .px(8.0)
        .py(6.0)
        .radius(radius::MD)
        .border(1.0, border.color())
        .role("button")
        .label(title)
        .a11y_selected(is_on)
        .focusable(true)
        .press_on_return()
        .on_press(move |app: &mut AppState, tx: &mut Tx| show(app, category, tx))
        .child(
            icon(icons::named(symbol), theme.t.icon_size(TypeRole::Body))
                .color(ink.color())
                .a11y_hidden(),
        )
        .child(
            theme
                .styled(title, theme.t.font_weight(TypeRole::Body, weight), ink)
                .max_lines(1)
                .truncate(),
        );
    let face = if is_on {
        face.fill(p.selection_fill.color())
    } else {
        face.hover_fill(p.sidebar_row_hover.color())
    };
    views::ring(theme, face)
}

fn pane(shown: &Shown<'_>, layer: &mut Vec<El>) -> El {
    let theme = shown.theme;
    let p = &theme.p;
    let category = shown.state.category;
    let (title, symbol, subtitle) = category.about();
    let leading = [
        icon(icons::named(symbol), theme.t.icon_size(TypeRole::Body))
            .color(p.text_dim.color())
            .a11y_hidden(),
        theme
            .text(title, TypeRole::Title, p.text)
            .role("heading")
            .shrink_by(0.0),
    ];
    let trailing = [
        theme
            .text(subtitle, TypeRole::Meta, p.text_faint)
            .max_lines(1)
            .truncate()
            .shrink(),
        Button::icon(&icons::XMARK, "Close Settings")
            .key("close-sheet")
            .on_press(|app: &mut AppState, _| app.sheet = None)
            .build(theme),
    ];
    let cards = match category {
        Category::Appearance => vec![appearance::section(shown, layer)],
        Category::Integrations => vec![
            linear::section(shown),
            grafana::section(shown),
            hex::section(shown),
        ],
        Category::Links => vec![links::section(shown, layer)],
        Category::Captain => vec![
            captain::instructions(shown),
            captain::missions(shown),
            captain::due_today(shown),
        ],
        Category::Reviews => vec![reviews::section(shown, layer)],
        Category::T3 => t3::cards(shown, layer),
        Category::Rex => vec![rex::section(shown, layer)],
        Category::Mcp => vec![mcp::section(shown)],
        Category::Notifications => vec![notifications::section(shown, layer)],
        Category::System => vec![
            system::updates(shown),
            system::getting_started(shown),
            system::diagnostics(shown),
        ],
    };
    let page =
        form::page(&format!("settings-page-{title}"), cards).on_mount(|app: &mut AppState, tx| {
            let lit = state(app).lit.map(|(section, _)| section);
            if let Some(section) = lit {
                tx.instant();
                tx.scroll_key_to(card_key(section), UNDER_TOP);
            }
        });
    col()
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .child(workspace_header(theme, leading, trailing))
        .child(el().w_full().grow(1.0).min_h(0.0).child(page))
}

fn card_key(section: Section) -> String {
    format!("section-{}", section.id())
}

/// One section: its heading, its rows in a well, and what they mean under it. Lit up while it was just jumped to.
fn card(
    shown: &Shown<'_>,
    section: Section,
    footer: Option<&str>,
    rows: impl IntoIterator<Item = El>,
) -> El {
    titled_card(shown, (section, section.title()), footer, rows)
}

fn titled_card(
    shown: &Shown<'_>,
    (section, title): (Section, &str),
    footer: Option<&str>,
    rows: impl IntoIterator<Item = El>,
) -> El {
    let theme = shown.theme;
    let p = &theme.p;
    let is_lit = shown.state.is_lit(section);
    let mark = icon(
        icons::named(catalog::icon(section)),
        theme.t.icon_size(TypeRole::Meta),
    );
    let (ink, fill, border) = if is_lit {
        (p.text, p.selection_fill.color(), p.selection_border)
    } else {
        (p.text_dim, p.ink().faded(0.05), p.hairline)
    };
    let mark = el()
        .size(20.0, 20.0)
        .center()
        .radius(radius::SM)
        .fill(fill)
        .border(1.0, border.color())
        .child(mark.color(ink.color()))
        .a11y_hidden();
    let heading = row().center_y().gap(7.0).px(4.0).py(2.0).child(mark).child(
        theme
            .strong(title, TypeRole::Body, p.text)
            .role("heading")
            .label(title),
    );
    let (ring, width) = if is_lit {
        (p.focus_ring, 1.5)
    } else {
        (p.hairline, 1.0)
    };
    let well = col()
        .w_full()
        .gap(10.0)
        .padding(14.0)
        .radius(radius::LG)
        .fill(p.column.color())
        .border(width, ring.color())
        .children(rows);
    col()
        .key(card_key(section))
        .role("group")
        .label(title)
        .w_full()
        .gap(6.0)
        .child(heading)
        .child(well)
        .children(footer.map(|words| form::note(theme, words).px(2.0)))
}

/// Rows that show once their name is pressed.
fn disclosure(
    theme: &Theme,
    (key, name): (&str, &str),
    is_open: bool,
    trailing: Option<El>,
    turn: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    let p = &theme.p;
    let mark = if is_open {
        "chevron.down"
    } else {
        "chevron.right"
    };
    let face = row()
        .key(key.to_owned())
        .w_full()
        .center_y()
        .gap(6.0)
        .py(2.0)
        .radius(radius::SM)
        .role("button")
        .label(name)
        .expanded(is_open)
        .focusable(true)
        .press_on_return()
        .on_press(turn)
        .child(
            icon(icons::named(mark), theme.t.icon_size(TypeRole::Micro))
                .color(p.text_dim.color())
                .a11y_hidden(),
        )
        .child(theme.text(name, TypeRole::Body, p.text))
        .child(el().grow(1.0).min_w(4.0))
        .children(trailing);
    views::ring(theme, face)
}

/// How a check went, with its sign.
fn outcome(theme: &Theme, result: &Result<String, outside::Refused>) -> El {
    match result {
        Ok(words) => {
            let mark = icons::named("checkmark.circle.fill");
            form::marked(theme, mark, words, theme.p.green).role("status")
        }
        Err(outside::Refused::DryRun(notice)) => notice.badge(theme),
        Err(outside::Refused::Because(why)) => failed(theme, why),
    }
}

fn failed(theme: &Theme, why: &str) -> El {
    let mark = icons::named("xmark.octagon.fill");
    form::marked(theme, mark, why, theme.p.red_text)
        .role("alert")
        .label(why)
}

/// Buttons side by side, onto another line when there are too many.
fn buttons(all: impl IntoIterator<Item = El>) -> El {
    row().w_full().center_y().gap(8.0).children(all)
}

/// A file of keys or tokens that can't be read. Nothing is saved over it, so the user has to put it right first.
fn unreadable(theme: &Theme, why: &str, retry: fn(&mut AppState, &mut Tx)) -> El {
    let retry = Button::secondary("Try Again")
        .key("read-again")
        .on_press(retry);
    let state = ErrorState::new("Your saved keys couldn't be read")
        .reason(format!("{why} Clawban leaves the file as it is."))
        .retry(retry)
        .build(theme);
    in_card(theme, state, 2).key("unreadable")
}

/// A state view as tall as it needs, with a reason of so many lines. By itself it takes all there is.
fn in_card(theme: &Theme, state: El, lines: usize) -> El {
    #[expect(clippy::cast_precision_loss, reason = "a handful of lines")]
    let reason = lines as f32 * 18.0;
    el().w_full().h(theme.t.scaled(150.0 + reason)).child(state)
}
