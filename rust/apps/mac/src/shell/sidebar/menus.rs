//! The right-click menus of the sidebar. The menu key and ⇧F10 open them too.

use clawban_domain::ids::{BoardId, CardId, SectionId};
use clawban_engine::command::{CardCommand, SectionCommand};
use rune::{El, Key, KeyEvent, PopupAnchor, PopupItem, PopupMenu, Tx};

use super::{Moving, chip};
use crate::shell::command::{Command, PrSite};
use crate::shell::dialogs::Dialog;
use crate::shell::open;
use crate::shell::state::AppState;

const TO_SECTION: &str = "section:";

pub fn board(app: &AppState, id: BoardId, anchor: PopupAnchor, tx: &mut Tx) {
    let Some(view) = app.view() else { return };
    let Some(board) = view.board(id) else { return };
    let mut sections =
        PopupMenu::new().item(PopupItem::new(TO_SECTION, "Boards / Linear (default)"));
    for section in view.sections() {
        let item = PopupItem::new(format!("{TO_SECTION}{}", section.id), &section.name);
        sections = sections.item(item.checked(board.section_id == Some(section.id)));
    }
    let mut menu = PopupMenu::new()
        .item(PopupItem::new("settings", "Board Settings…"))
        .submenu("Move to Section", sections);
    if board.linear.is_some() {
        menu = menu.item(PopupItem::new("sync", "Sync Now").enabled(app.can_sync_linear()));
    }
    let is_completed = board.completed_at.is_some();
    let completion = if is_completed {
        "Reopen Board…"
    } else {
        "Complete Board…"
    };
    menu = menu
        .separator()
        .item(PopupItem::new("complete", completion))
        .item(PopupItem::new("delete", "Delete Board…").destructive(true));
    tx.popup_menu(
        menu,
        anchor,
        move |app: &mut AppState, picked, tx| match picked {
            Some("settings") => app.run(Command::BoardSettings(Some(id)), tx),
            Some("sync") => app.run(Command::SyncLinear, tx),
            Some("complete") => {
                app.dialog = Some(Dialog::CompleteBoard {
                    board: id,
                    reopen: is_completed,
                });
            }
            Some("delete") => app.dialog = Some(Dialog::DeleteBoard(id)),
            Some(to) => {
                if let Some(section) = to.strip_prefix(TO_SECTION) {
                    let section = section.parse().ok();
                    app.apply(SectionCommand::File { board: id, section }, tx);
                }
            }
            None => {}
        },
    );
}

/// Makes a section's title draggable and gives it its menu.
pub fn section(title: El, id: SectionId, name: &str) -> El {
    let (dragged, by_key) = (name.to_owned(), name.to_owned());
    let clicked = name.to_owned();
    title
        .focusable(true)
        .drag_payload(Moving::Section(id))
        .drag_preview(move |app: &AppState| chip(app, &dragged))
        .on_secondary_press(move |_: &mut AppState, press, tx| {
            section_menu(id, clicked.clone(), press.into(), tx);
        })
        .on_key(move |_: &mut AppState, ev: &KeyEvent, tx| {
            let is_menu = matches!(ev.key, Key::ContextMenu | Key::Enter)
                || (ev.key == Key::Function(10) && ev.mods.shift);
            if is_menu {
                section_menu(id, by_key.clone(), format!("section-{id}").into(), tx);
            }
            is_menu
        })
}

fn section_menu(id: SectionId, name: String, anchor: PopupAnchor, tx: &mut Tx) {
    let menu = PopupMenu::new()
        .item(PopupItem::new("rename", "Rename Section…"))
        .item(PopupItem::new("delete", "Delete Section").destructive(true));
    tx.popup_menu(
        menu,
        anchor,
        move |app: &mut AppState, picked, tx| match picked {
            Some("rename") => app.ask_section_name(Some(id), &name, tx),
            Some("delete") => {
                app.apply(SectionCommand::Delete(id), tx);
            }
            _ => {}
        },
    );
}

pub fn agent(app: &AppState, id: CardId, anchor: PopupAnchor, tx: &mut Tx) {
    let Some(view) = app.view() else { return };
    let Some(agent) = view.card(id).and_then(|c| c.agent.as_ref()) else {
        return;
    };
    let urls = super::agents::to_review(&view, id);
    let mut menu = PopupMenu::new();
    if urls.len() == 1 {
        menu = menu
            .item(PopupItem::new("linear", "Open PR in Linear"))
            .item(PopupItem::new("github", "Open PR on GitHub"));
    }
    if agent.can_chat() {
        menu = menu.item(PopupItem::new("chat", "Open Chat"));
    }
    if open::can_open(agent) {
        menu = menu.item(PopupItem::new(
            "app",
            open::label(agent.effective_runtime()),
        ));
    }
    menu = menu.item(PopupItem::new("card", "Show on Board in Clawban"));
    if agent.has_unread_finish(app.now()) {
        menu = menu
            .separator()
            .item(PopupItem::new("read", "Mark as Read"));
    }
    let pr = move |on| {
        let url = urls.first().cloned().unwrap_or_default();
        Command::OpenPullRequest { url, on }
    };
    tx.popup_menu(menu, anchor, move |app: &mut AppState, picked, tx| {
        let command = match picked {
            Some("linear") => pr(PrSite::Linear),
            Some("github") => pr(PrSite::GitHub),
            Some("chat") => Command::OpenAgent(id),
            Some("app") => Command::OpenAgentApp(id),
            Some("card") => Command::OpenCard(id),
            Some("read") => {
                app.apply(CardCommand::MarkFinishRead(id), tx);
                return;
            }
            _ => return,
        };
        app.run(command, tx);
    });
}
