//! The rows the settings, board settings and import sheets are made of: check boxes, menus, notes and large fields.

use clawban_kit::theme::{Theme, ThemeColor};
use clawban_kit::tokens::{TypeRole, radius};
use clawban_kit::ui::{icons, panel_section};
use rune::{El, Icon, ScrollSpec, TextEdit, Tx, col, el, icon, row, text_input};
use rune_kit::{Checkbox, ControlSize, Select, SelectAppearance, SelectOption};

use super::outside::Refused;
use crate::shell::state::AppState;

/// What a screen keeps, made when it isn't there yet.
pub fn kept<T: Default + 'static>(app: &mut AppState) -> &mut T {
    if app.screens.get::<T>().is_none() {
        app.screens.insert(T::default());
    }
    app.screens.get_mut().expect("it was just put there")
}

/// The menu that is open, by its key. Only one is.
#[derive(Debug, Default)]
pub struct OpenMenu(Option<String>);

impl OpenMenu {
    fn toggle(&mut self, key: &str) {
        let is_open = self.0.as_deref() == Some(key);
        self.0 = (!is_open).then(|| key.to_owned());
    }
}

/// A check box with its name beside it.
pub fn toggle(
    theme: &Theme,
    key: &str,
    label: &str,
    on: bool,
    flip: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    toggle_if(theme, (key, label), on, true, flip)
}

/// The same, dimmed while it can't be changed.
pub fn toggle_if(
    theme: &Theme,
    (key, label): (&str, &str),
    on: bool,
    enabled: bool,
    flip: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    let style = theme.t.font(TypeRole::Body);
    let ink = theme.p.text.color();
    let shown = label.to_owned();
    Checkbox::new(on)
        .label(label)
        .label_with(move |_, _| rune::text(shown).font(style).color(ink).wrap())
        .disabled(!enabled)
        .on_toggle_tx(flip)
        .build(&theme.kit)
        .key(key)
}

/// A menu to choose one thing from.
pub struct Menu<'a> {
    pub key: &'a str,
    /// What a screen reader calls it.
    pub label: &'a str,
    /// Each choice's id and what it says.
    pub options: Vec<(String, String)>,
    pub current: &'a str,
    pub width: f32,
    pub enabled: bool,
}

impl Menu<'_> {
    /// `layer` goes last at the screen's root, so nothing clips the open menu.
    pub fn build(
        self,
        app: &AppState,
        theme: &Theme,
        layer: &mut Vec<El>,
        choose: impl Fn(&mut AppState, &str, &mut Tx) + Clone + 'static,
    ) -> El {
        let open = app.screens.get::<OpenMenu>();
        let is_open = open.is_some_and(|open| open.0.as_deref() == Some(self.key));
        let key = self.key.to_owned();
        let options = self
            .options
            .into_iter()
            .map(|(id, label)| SelectOption::new(id, label));
        let set = |change: fn(&mut OpenMenu, &str)| {
            let key = key.clone();
            move |app: &mut AppState| {
                if let Some(open) = app.screens.get_mut::<OpenMenu>() {
                    change(open, &key);
                }
            }
        };
        let close = set(|open, _| open.0 = None);
        let choose = move |app: &mut AppState, id: &str, tx: &mut Tx| {
            if let Some(open) = app.screens.get_mut::<OpenMenu>() {
                open.0 = None;
            }
            choose(app, id, tx);
        };
        Select::options(self.key, options)
            .label(self.label)
            .current(Some(self.current))
            .appearance(SelectAppearance::Field)
            .control_size(ControlSize::Regular)
            .width(theme.t.scaled(self.width))
            .press_on_return(true)
            .disabled(!self.enabled)
            .open(is_open)
            .on_toggle(set(OpenMenu::toggle))
            .on_close(close)
            .on_choose(choose)
            .build(&theme.kit, layer)
    }
}

/// A small line that explains the control over it.
pub fn note(theme: &Theme, words: impl Into<String>) -> El {
    said(theme, words, theme.p.text_dim)
}

/// The same in a colour with a meaning.
pub fn said(theme: &Theme, words: impl Into<String>, color: ThemeColor) -> El {
    theme.text(words, TypeRole::Meta, color).wrap().w_full()
}

/// Something that went wrong, with its warning sign.
pub fn trouble(theme: &Theme, words: &str) -> El {
    marked(theme, &icons::WARNING_FILL, words, theme.p.amber_text)
        .role("alert")
        .label(words)
}

/// Why the world outside gave no answer.
pub fn refusal(theme: &Theme, why: &Refused) -> El {
    match why {
        Refused::DryRun(notice) => notice.badge(theme),
        Refused::Because(words) => trouble(theme, words),
    }
}

/// A line that starts with an icon.
pub fn marked(theme: &Theme, mark: &'static Icon, words: &str, color: ThemeColor) -> El {
    row()
        .key(format!("said-{words}"))
        .w_full()
        .items_start()
        .gap(6.0)
        .child(
            icon(mark, theme.t.icon_size(TypeRole::Meta))
                .color(color.color())
                .mt(1.0)
                .a11y_hidden(),
        )
        .child(
            theme
                .text(words, TypeRole::Meta, color)
                .wrap()
                .selectable(true)
                .shrink()
                .grow(1.0),
        )
}

/// A name at the left and its control at the right.
pub fn labelled(theme: &Theme, label: &str, control: El) -> El {
    row()
        .w_full()
        .center_y()
        .gap(12.0)
        .min_h(theme.t.control_height())
        .child(
            theme
                .text(label, TypeRole::Body, theme.p.text_dim)
                .shrink_by(0.0),
        )
        .child(el().grow(1.0).min_w(4.0))
        .child(control)
}

/// A name over its field.
pub fn titled(theme: &Theme, label: &str, control: El) -> El {
    col()
        .w_full()
        .gap(4.0)
        .child(theme.text(label, TypeRole::Meta, theme.p.text_dim))
        .child(control)
}

/// A group of rows with a line under it.
pub fn card(
    theme: &Theme,
    title: &str,
    footer: Option<&str>,
    rows: impl IntoIterator<Item = El>,
) -> El {
    col()
        .key(format!("card-{title}"))
        .w_full()
        .gap(6.0)
        .child(panel_section(theme, Some(title), None, rows))
        .children(footer.map(|words| note(theme, words).pl(2.0)))
}

/// A page of a sheet that scrolls.
pub fn page(key: &str, rows: impl IntoIterator<Item = El>) -> El {
    col()
        .key(key.to_owned())
        .w_full()
        .h_full()
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .child(col().w_full().gap(14.0).padding(16.0).children(rows))
}

/// A field for several lines, where Return starts a new one.
pub fn area(
    theme: &Theme,
    (key, label): (&str, &str),
    edit: &TextEdit,
    lines: usize,
    access: impl for<'s> Fn(&'s mut AppState) -> &'s mut TextEdit + 'static,
) -> El {
    let p = &theme.p;
    let style = theme.t.font(TypeRole::Body);
    #[expect(clippy::cast_precision_loss, reason = "a handful of lines")]
    let height = style.line_px() * lines as f32;
    let border = if edit.focused {
        p.focus_ring
    } else {
        p.hairline_strong
    };
    let input = text_input(edit, style)
        .key(key.to_owned())
        .label(label)
        .color(p.text.color())
        .caret(p.accent.color(), p.accent.faded(0.35))
        .w_full()
        .min_w(0.0)
        .min_h(height)
        .max_h(height * 2.0)
        .no_focus_ring()
        .return_inserts_newline(true)
        .on_edit(access);
    el().w_full()
        .padding(8.0)
        .radius(radius::MD)
        .fill(p.canvas.color())
        .border(1.0, border.color())
        .child(input)
}

/// A check box with a face of its own; `label` is what a screen reader says.
pub fn tick(
    theme: &Theme,
    names: (&str, &str),
    on: bool,
    face: El,
    flip: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    tick_if(theme, names, (on, true), face, flip)
}

/// The same, dimmed while it can't be changed.
pub fn tick_if(
    theme: &Theme,
    (key, label): (&str, &str),
    (on, enabled): (bool, bool),
    face: El,
    flip: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    Checkbox::new(on)
        .label(label)
        .label_with(move |_, _| face)
        .disabled(!enabled)
        .on_toggle_tx(flip)
        .build(&theme.kit)
        .key(key)
        .w_full()
        .py(3.0)
}

/// Runs `then` each time `what` is another one than it was, and when it first shows: an element without a size,
/// out of the way of the others.
pub fn on_new(what: &str, then: impl Fn(&mut AppState, &mut Tx) + 'static) -> El {
    let mark = el().key(format!("on-{what}")).absolute(0.0, 0.0);
    mark.a11y_hidden().on_mount(then)
}
