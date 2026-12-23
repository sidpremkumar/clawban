//! Picking GitHub labels: those picked as chips, and a list of the repo's own to add from.

use clawban_domain::pr::labels::{self, Label, is_picked, takes_dark_text};
use clawban_kit::theme::{Theme, ThemeColor};
use clawban_kit::tokens::{TypeRole, radius};
use clawban_kit::ui::{Button, Field, PopoverTrigger, icons, popover, rule, status_dot};
use rune::{El, ScrollSpec, TextEdit, Tx, col, el, icon, row};

use super::form;
use crate::screens::board::columns::drawn;
use crate::shell::state::AppState;
use crate::shell::views;

/// The list to add from.
#[derive(Default)]
pub struct Adding {
    pub is_open: bool,
    pub query: TextEdit,
}

/// How the picker reaches what it changes.
#[derive(Clone, Copy)]
pub struct Hooks {
    pub adding: fn(&mut AppState) -> &mut Adding,
    /// Picks a label, or lets go of it.
    pub toggle: fn(&mut AppState, &str),
}

pub struct LabelPicker<'a> {
    /// The repo's own; `None` while they load.
    pub labels: Option<&'a [Label]>,
    pub picked: &'a [String],
    pub repo: &'a str,
    pub adding: &'a Adding,
    pub hooks: Hooks,
}

impl LabelPicker<'_> {
    pub fn build(&self, theme: &Theme, layer: &mut Vec<El>) -> El {
        let (hooks, picked) = (self.hooks, self.picked);
        let chips = picked.iter().map(|name| self.chip(theme, name));
        let chips = row().w_full().flex_wrap().gap(5.0).children(chips);
        let add = Button::secondary("Add label")
            .key("add-label")
            .leading(icons::named("plus"))
            .disabled(self.labels.is_none())
            .on_press(move |app: &mut AppState, tx| {
                let adding = (hooks.adding)(app);
                adding.is_open = !adding.is_open;
                adding.query = TextEdit::default();
                tx.focus("label-query", true);
            })
            .build(theme);
        let trigger = PopoverTrigger {
            key: "label-picker",
            label: "Labels",
            open: self.adding.is_open,
            button: add,
        };
        let close = move |app: &mut AppState, _: &mut Tx| (hooks.adding)(app).is_open = false;
        let add = popover(theme, trigger, || self.list(theme), close, layer);
        let loading = self
            .labels
            .is_none()
            .then(|| form::note(theme, "Loading labels…"));
        col()
            .w_full()
            .gap(6.0)
            .children((!picked.is_empty()).then_some(chips))
            .children(loading)
            .child(row().child(add))
    }

    fn chip(&self, theme: &Theme, name: &str) -> El {
        let (labels, repo, toggle) = (self.labels, self.repo, self.hooks.toggle);
        let p = &theme.p;
        let one = [name.to_owned()];
        let label = labels.and_then(|labels| labels.iter().find(|l| is_picked(&l.name, &one)));
        let is_missing = labels.is_some() && label.is_none();
        let color = label.and_then(|label| label.color);
        let fill = color.map_or(p.ink().with_alpha(0.14), drawn);
        let ink = match color {
            Some(color) if takes_dark_text(color) => ThemeColor::BLACK,
            Some(_) => ThemeColor::WHITE,
            None => p.text,
        };
        let help = match label {
            _ if is_missing => format!("Not in {repo}: create it on GitHub or remove it."),
            Some(label) => label.description.clone(),
            None => String::new(),
        };
        let size = theme.t.icon_size(TypeRole::Micro);
        let warning = is_missing.then(|| {
            icon(&icons::WARNING_FILL, size)
                .color(p.amber_text.color())
                .label("Not in the repo")
        });
        let own = name.to_owned();
        let cross = icon(icons::named("xmark"), size).color(ink.color());
        let remove = views::ring(theme, el().padding(2.0).child(cross))
            .key(format!("remove-label-{name}"))
            .role("button")
            .label(format!("Remove {name}"))
            .help(format!("Remove {name}"))
            .focusable(true)
            .press_on_return()
            .on_press(move |app: &mut AppState, _: &mut Tx| toggle(app, &own));
        let shown = label.map_or(name, |label| &label.name);
        let chip = row()
            .key(format!("label-{name}"))
            .center_y()
            .gap(4.0)
            .px(6.0)
            .py(2.0)
            .radius(radius::SM)
            .fill(fill.color())
            .children(warning)
            .child(theme.text(shown, TypeRole::Micro, ink))
            .child(remove);
        if help.is_empty() {
            chip
        } else {
            chip.help(help)
        }
    }

    fn list(&self, theme: &Theme) -> El {
        let (repo, hooks, query) = (self.repo, self.hooks, &self.adding.query);
        let all = self.labels.unwrap_or_default();
        let shown = labels::search(all, &query.text);
        let first = shown.first().map(|label| label.name.clone());
        let search = Field::new("Search labels", query)
            .placeholder("Search labels")
            .key("label-query")
            .on_edit(move |app: &mut AppState| &mut (hooks.adding)(app).query)
            .on_submit(move |app: &mut AppState, _| {
                if let Some(name) = &first {
                    (hooks.toggle)(app, name);
                }
            })
            .build(theme);
        let words = |words: String| {
            let words = theme.text(words, TypeRole::Meta, theme.p.text_dim);
            col().padding(12.0).child(words.wrap().role("status"))
        };
        let body = if all.is_empty() {
            words(format!("{repo} has no labels. Create them on GitHub."))
        } else if shown.is_empty() {
            words("No labels match.".to_owned())
        } else {
            let rows = shown.into_iter().map(|label| self.choice(theme, label));
            col()
                .key("labels")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec::default())
                .child(col().w_full().padding(8.0).gap(1.0).children(rows))
        };
        col()
            .w(theme.t.scaled(320.0))
            .h(theme.t.scaled(320.0))
            .child(col().w_full().padding(8.0).child(search))
            .child(rule(theme))
            .child(body)
    }

    fn choice(&self, theme: &Theme, label: &Label) -> El {
        let toggle = self.hooks.toggle;
        let p = &theme.p;
        let is_on = is_picked(&label.name, self.picked);
        let title = if is_on {
            theme.strong(&label.name, TypeRole::Body, p.text)
        } else {
            theme.text(&label.name, TypeRole::Body, p.text)
        };
        let about = (!label.description.is_empty()).then(|| {
            theme
                .text(&label.description, TypeRole::Meta, p.text_dim)
                .max_lines(2)
        });
        let face = row()
            .w_full()
            .items_start()
            .gap(8.0)
            .child(
                col()
                    .pt(5.0)
                    .child(status_dot(label.color.map_or(p.text_faint, drawn), 9.0)),
            )
            .child(col().grow(1.0).min_w(0.0).child(title).children(about));
        let name = label.name.clone();
        let key = format!("pick-{name}");
        form::tick(theme, (&key, &label.name), is_on, face, move |app, _| {
            toggle(app, &name);
        })
    }
}
