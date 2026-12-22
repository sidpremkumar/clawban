//! The row over a canvas: a tab for each of the board's, what the one on show is for, and the Studio pages linked to the
//! board.

use clawban_domain::board::Board;
use clawban_domain::board::canvas::{Canvas, LinkedCanvas};
use clawban_domain::ids::{BoardId, CanvasId};
use clawban_engine::command::{CanvasCommand, PanelEdit, UiCommand};
use clawban_engine::query::View;
use clawban_kit::theme::Theme;
use clawban_kit::tokens::{MEDIUM, SEMIBOLD, TypeRole, radius};
use clawban_kit::ui::Button;
use clawban_kit::ui::icons::{self, glyph};
use clawban_kit::webview::picker;
use rune::{El, Key, KeyEvent, PopupAnchor, PopupItem, PopupMenu, Tx, col, el, row};

use super::state::Sheet;
use crate::shell::state::AppState;
use crate::shell::views::ring;

/// The options button, which its menu hangs from.
const OPTIONS: &str = "canvas-options";
/// The row of tabs.
const TABS: &str = "canvas-tabs";
/// How wide a title gets in a tab.
const TITLE: f32 = 220.0;

/// The canvas as the captain is asked about it.
pub fn reference(canvas: &Canvas) -> String {
    picker::reference(&canvas.title, canvas.version, canvas.id.as_str())
}

pub fn view(theme: &Theme, (view, board): (&View, &Board), on: &Canvas, in_yard: bool) -> El {
    let p = &theme.p;
    let list = view.canvases(board.id);
    let main = list.as_ref().and_then(|list| list.main);
    // The Shipping Yard keeps its pick to itself: the panel's tab stays where it was.
    let over = main.filter(|_| in_yard).map(|main| main.id.clone());
    let canvases = list.map(|list| list.canvases).unwrap_or_default();
    let chips = canvases
        .into_iter()
        .map(|canvas| chip(theme, board.id, canvas, canvas.id == on.id, over.clone()));
    let strip = row()
        .key(TABS)
        .role("tablist")
        .label("Canvases")
        .grow(1.0)
        .min_w(0.0)
        .gap(5.0)
        .px(10.0)
        .py(6.0)
        .scroll_x()
        .children(chips)
        // A row that scrolls stretches an only child.
        .child(el());
    // Another canvas on show is another element, which scrolls the row to its tab.
    let shown = format!("canvas-{}", on.id);
    let shower = el()
        .key(format!("shows-{shown}"))
        .a11y_hidden()
        .on_mount(move |_: &mut AppState, tx| tx.scroll_into_view_in(TABS, shown.as_str()));
    let id = board.id;
    let options = Button::icon(&icons::ELLIPSIS, "Canvas options")
        .key(OPTIONS)
        .help("Link a Studio page to this board, or open one that is linked")
        .on_press(move |app: &mut AppState, tx| app.canvas_options(id, tx))
        .build(theme);
    let strip = row()
        .w_full()
        .center_y()
        .child(shower)
        .child(strip)
        .child(row().px(6.0).shrink_by(0.0).child(options));
    let about = on.summary.as_ref().map(|about| {
        theme
            .text(about, TypeRole::Meta, p.text_dim)
            .truncate()
            .w_full()
            .px(12.0)
            .pb(6.0)
            .help(about.clone())
    });
    col().w_full().child(strip).children(about)
}

fn chip(theme: &Theme, board: BoardId, canvas: &Canvas, is_on: bool, over: Option<CanvasId>) -> El {
    let p = &theme.p;
    let weight = if is_on { SEMIBOLD } else { MEDIUM };
    let style = theme.t.font_weight(TypeRole::Meta, weight);
    let (ink, fill, border) = if is_on {
        (p.text, p.selection_fill, p.selection_border)
    } else {
        (p.text_dim, p.card_hover, p.hairline_strong)
    };
    let star = canvas
        .favorite
        .then(|| glyph(theme, &icons::STAR, TypeRole::Micro, p.amber_text));
    let about = canvas.summary.as_ref().unwrap_or(&canvas.title);
    let label = if canvas.favorite {
        format!("{}, favorite", canvas.title)
    } else {
        canvas.title.clone()
    };
    let key = format!("canvas-{}", canvas.id);
    let (id, mention) = (canvas.id.clone(), reference(canvas));
    let (menu, menu_by_key) = (canvas.clone(), canvas.clone());
    let anchor = key.clone();
    ring(theme, row())
        .key(key)
        .role("tab")
        .label(label)
        .a11y_selected(is_on)
        .help(format!(
            "{about}\n⌘-click to mention this canvas in the chat"
        ))
        .shrink_by(0.0)
        .center_y()
        .gap(4.0)
        .px(9.0)
        .py(4.0)
        .radius(radius::MD)
        .fill(fill.color())
        .border(1.0, border.color())
        .children(star)
        .child(
            theme
                .styled(&canvas.title, style, ink)
                .max_lines(1)
                .max_w(theme.t.scaled(TITLE)),
        )
        .focusable(true)
        .press_on_return()
        .on_press(move |app: &mut AppState, tx: &mut Tx| {
            if tx.mods().cmd {
                app.quote_in_chat(&mention, tx);
            } else if let Some(over) = &over {
                app.canvases_mut().pick_over(over.clone(), id.clone());
            } else {
                let edit = PanelEdit::Canvas(Some(id.clone()));
                app.apply(UiCommand::Panel { board, edit }, tx);
            }
        })
        .on_secondary_press(move |app: &mut AppState, press, tx| {
            app.canvas_menu(board, &menu, press.into(), tx);
        })
        .on_key(move |app: &mut AppState, ev: &KeyEvent, tx| {
            let is_menu =
                ev.key == Key::ContextMenu || (ev.key == Key::Function(10) && ev.mods.shift);
            if is_menu {
                app.canvas_menu(board, &menu_by_key, anchor.as_str().into(), tx);
            }
            is_menu
        })
}

impl AppState {
    fn canvas_menu(&mut self, board: BoardId, on: &Canvas, anchor: PopupAnchor, tx: &mut Tx) {
        let favorite = !on.favorite;
        let words = if favorite { "Favorite" } else { "Unfavorite" };
        let menu = PopupMenu::new()
            .item(PopupItem::new("favorite", words))
            .item(PopupItem::new("mention", "Mention in Chat"))
            .separator()
            .item(PopupItem::new("delete", "Delete Canvas…").destructive(true));
        let (canvas, mention) = (on.id.clone(), reference(on));
        tx.popup_menu(menu, anchor, move |app: &mut Self, picked, tx| {
            let canvas = canvas.clone();
            match picked {
                Some("favorite") => {
                    let command = CanvasCommand::SetFavorite {
                        board,
                        canvas,
                        favorite,
                    };
                    app.apply(command, tx);
                }
                Some("mention") => app.quote_in_chat(&mention, tx),
                Some("delete") => {
                    app.canvases_mut().sheet = Some(Sheet::Delete { board, canvas });
                }
                _ => {}
            }
        });
    }

    /// The Studio pages of the board: opens, copies, renames and unlinks each, and links another.
    fn canvas_options(&mut self, board: BoardId, tx: &mut Tx) {
        let view = self.view();
        let linked = view.as_ref().and_then(|view| view.board(board));
        let linked: Vec<LinkedCanvas> = linked.map_or_else(Vec::new, |b| b.linked_canvases.clone());
        let mut menu = PopupMenu::new().item(PopupItem::new("link", "Link Canvas…"));
        if !linked.is_empty() {
            menu = menu.separator();
        }
        for (at, page) in linked.iter().enumerate() {
            let item = |act: &str, words: &str| PopupItem::new(format!("{act}-{at}"), words);
            let acts = PopupMenu::new()
                .item(item("open", "Open in the Browser"))
                .item(item("copy", "Copy Link"))
                .item(item("rename", "Rename…"))
                .separator()
                .item(item("unlink", "Unlink"));
            menu = menu.submenu(&page.title, acts);
        }
        tx.popup_menu(menu, OPTIONS, move |app: &mut Self, picked, tx| {
            let Some(picked) = picked else { return };
            if picked == "link" {
                app.canvases_mut().ask_to_link(board, "", "");
                return;
            }
            let page = picked
                .split_once('-')
                .and_then(|(act, at)| Some((act, linked.get(at.parse::<usize>().ok()?)?)));
            match page {
                Some(("open", page)) => app.open_link_outside(page.url(), tx),
                Some(("copy", page)) => tx.copy(page.url()),
                Some(("rename", page)) => {
                    let own = app.canvases_mut();
                    own.ask_to_link(board, &page.url(), &page.title);
                }
                Some(("unlink", page)) => {
                    let canvas = page.id.clone();
                    app.apply(CanvasCommand::Unlink { board, canvas }, tx);
                }
                _ => {}
            }
        });
    }
}
