//! A list that opens under a button: a heading, tabs that narrow it, rows for the arrow keys, and a foot.

use std::rc::Rc;

use clawban_kit::theme::{Theme, ThemeColor};
use clawban_kit::tokens::{TypeRole, radius};
use clawban_kit::ui::Chip;
use clawban_kit::ui::icons::glyph;
use rune::{Align, El, Icon, Key, KeyEvent, ScrollSpec, Side, Tx, col, el, row};

use crate::shell::state::AppState;
use crate::shell::views::ring;

const LIST: &str = "board-list";

/// What it is about.
pub struct Heading {
    pub icon: &'static Icon,
    pub title: String,
    pub said: String,
    pub button: Option<El>,
}

pub struct Tab<T> {
    pub tab: T,
    pub name: &'static str,
    pub count: usize,
    pub tint: ThemeColor,
}

pub struct Listing {
    /// The key of what it opened from.
    pub anchor: String,
    pub width: f32,
    pub heading: Heading,
    pub tabs: El,
    /// Rows and the headings between them, top to bottom.
    pub body: Vec<El>,
    /// The rows' own keys, for the arrow keys.
    pub rows: Vec<String>,
    pub height: f32,
    /// What it says without rows.
    pub empty: &'static str,
    pub note: Option<String>,
    pub keys: &'static str,
}

type OnRow = Rc<dyn Fn(&mut AppState, usize, &mut Tx)>;

pub fn tabs<T: Copy + PartialEq + 'static>(
    theme: &Theme,
    tabs: impl IntoIterator<Item = Tab<T>>,
    selected: T,
    on_pick: fn(&mut AppState, T, &mut Tx),
) -> El {
    let tabs = tabs.into_iter().map(|each| {
        let mut chip = Chip::new(format!("{} {}", each.name, each.count));
        if each.tab == selected {
            chip = chip.tint(each.tint);
        }
        let tab = each.tab;
        ring(theme, row())
            .key(format!("tab-{}", each.name))
            .role("tab")
            .label(format!("{} {}", each.name, each.count))
            .checked(tab == selected)
            .radius(radius::SM)
            .focusable(true)
            .press_on_return()
            .on_press(move |app: &mut AppState, tx: &mut Tx| on_pick(app, tab, tx))
            .child(chip.build(theme).a11y_hidden())
    });
    row()
        .role("tablist")
        .label("Filter")
        .gap(5.0)
        .px(12.0)
        .pb(8.0)
        .children(tabs)
}

/// How a row looks while the arrow keys are on it.
pub fn line(theme: &Theme, key: String, index: usize, picked: usize) -> El {
    let p = &theme.p;
    let is_picked = index == picked;
    let line = row()
        .key(key)
        .role("option")
        .checked(is_picked)
        .w_full()
        .shrink_by(0.0)
        .center_y()
        .gap(7.0)
        .px(8.0)
        .radius(radius::MD);
    if is_picked {
        line.fill(p.selection_fill.color())
            .border(1.0, p.selection_border.color())
    } else {
        line.hover_fill(p.ink().faded(0.05))
    }
}

impl Listing {
    pub fn build(
        self,
        theme: &Theme,
        picked: usize,
        open: impl Fn(&mut AppState, usize, &mut Tx) + 'static,
        copy: impl Fn(&mut AppState, usize, &mut Tx) + 'static,
    ) -> El {
        let p = &theme.p;
        let rule = || el().w_full().h(1.0).shrink_by(0.0).fill(p.hairline.color());
        let title = self.heading.title.clone();
        let head = row()
            .w_full()
            .center_y()
            .gap(8.0)
            .px(12.0)
            .pt(11.0)
            .pb(9.0)
            .child(glyph(theme, self.heading.icon, TypeRole::Body, p.text_dim).a11y_hidden())
            .child(
                theme
                    .text(self.heading.title, TypeRole::Title, p.text)
                    .role("heading")
                    .truncate()
                    .shrink()
                    .min_w(0.0),
            )
            .child(
                theme
                    .text(self.heading.said, TypeRole::Mono, p.text_dim)
                    .shrink_by(0.0),
            )
            .child(el().grow(1.0))
            .children(self.heading.button);
        let is_empty = self.rows.is_empty();
        let list = if is_empty {
            row()
                .w_full()
                .h(theme.t.scaled(90.0))
                .center()
                .child(theme.text(self.empty, TypeRole::Body, p.text_faint))
        } else {
            col()
                .key("board-list-scroll")
                .w_full()
                .h(self.height)
                .scroll(ScrollSpec::default())
                .child(col().w_full().padding(8.0).gap(2.0).children(self.body))
        };
        let current = self.rows.get(picked).cloned().unwrap_or_default();
        let keys = keys(self.rows, Rc::new(open), Rc::new(copy));
        let list = list
            .key(LIST)
            .role("listbox")
            .label(title.clone())
            .focusable(true)
            .no_focus_ring()
            .active_descendant(current)
            .on_key(keys)
            .on_mount(|app: &mut AppState, tx| app.start_at(LIST, tx));
        let foot = row()
            .w_full()
            .center_y()
            .gap(10.0)
            .px(12.0)
            .py(7.0)
            .children(self.note.map(|note| {
                theme
                    .text(note, TypeRole::Meta, p.text_faint)
                    .wrap()
                    .shrink()
                    .min_w(0.0)
            }))
            .child(el().grow(1.0))
            .child(
                theme
                    .text(self.keys, TypeRole::Mono, p.text_faint)
                    .shrink_by(0.0),
            );
        let panel = col()
            .w(self.width)
            .child(head)
            .child(self.tabs)
            .child(rule())
            .child(list)
            .child(rule())
            .child(foot);
        surface(theme, self.anchor, title, panel)
    }
}

/// A popover under what it opened from. Escape and a press beside it close it.
pub fn surface(theme: &Theme, anchor: String, label: String, content: El) -> El {
    let p = &theme.p;
    content
        .key("board-popover")
        .role("dialog")
        .label(label)
        .radius(radius::LG)
        .clip_soft(0.0)
        .fill(p.column.color())
        .border(1.0, p.hairline_strong.color())
        .shadow(8.0, 24.0, p.shadow(0.35))
        .anchored(anchor, Side::Bottom, Align::Start, 6.0)
        .raise()
        .modal(true, AppState::close_popover)
}

fn keys(
    rows: Vec<String>,
    open: OnRow,
    copy: OnRow,
) -> impl Fn(&mut AppState, &KeyEvent, &mut Tx) -> bool {
    move |app, event, tx| {
        let Some(screen) = app.board_screen_mut() else {
            return false;
        };
        let last = rows.len().saturating_sub(1);
        let picked = screen.picked.min(last);
        let is_plain = !event.mods.cmd && !event.mods.ctrl && !event.mods.alt;
        let to = match &event.key {
            Key::Up if is_plain => picked.saturating_sub(1),
            Key::Down if is_plain => (picked + 1).min(last),
            Key::Home if is_plain => 0,
            Key::End if is_plain => last,
            Key::Enter if is_plain && !rows.is_empty() => {
                open(app, picked, tx);
                return true;
            }
            Key::Command('c') if !rows.is_empty() => {
                copy(app, picked, tx);
                return true;
            }
            _ => return false,
        };
        screen.picked = to;
        if let Some(key) = rows.get(to) {
            tx.scroll_into_view_in(LIST, key.clone());
        }
        true
    }
}
