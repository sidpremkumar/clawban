//! What a right click on a pull request offers, here and on the board.

use clawban_domain::pr::link::PrLink;
use rune::{PopupAnchor, PopupItem, PopupMenu, Tx};

use super::labels::PICK;
use crate::shell::command::{Command, PrSite};
use crate::shell::state::AppState;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pick {
    Open,
    On(PrSite),
    CopyLink,
    CopyNumber,
}

/// Each entry, a line above the last two.
pub fn entries(number: u64, url: &str) -> Vec<(String, Pick)> {
    let mut entries = vec![
        ("Open".to_owned(), Pick::Open),
        ("Open on GitHub".to_owned(), Pick::On(PrSite::GitHub)),
    ];
    if PrLink::parse(url).is_some() {
        entries.push(("Open in Linear".to_owned(), Pick::On(PrSite::Linear)));
    }
    entries.push(("Copy Link".to_owned(), Pick::CopyLink));
    entries.push((format!("Copy #{number}"), Pick::CopyNumber));
    entries
}

pub fn open(
    app: &mut AppState,
    number: u64,
    url: &str,
    anchor: impl Into<PopupAnchor>,
    tx: &mut Tx,
) {
    app.read_pull_labels(url, tx);
    let entries = entries(number, url);
    let mut menu = PopupMenu::new();
    for (index, (title, pick)) in entries.iter().enumerate() {
        if *pick == Pick::CopyLink {
            menu = menu.separator();
        }
        menu = menu.item(PopupItem::new(index.to_string(), title.clone()));
    }
    if let Some(labels) = app.labels_menu(url) {
        menu = menu.separator().submenu("Labels", labels);
    }
    let url = url.to_owned();
    tx.popup_menu(
        menu,
        anchor,
        move |app: &mut AppState, picked: Option<&str>, tx| {
            if let Some(label) = picked.and_then(|id| id.strip_prefix(PICK)) {
                app.toggle_pull_label(&url, label, tx);
                return;
            }
            let index = picked.and_then(|id| id.parse::<usize>().ok());
            let pick = index.and_then(|index| entries.get(index));
            if let Some((_, pick)) = pick {
                app.take_pull_pick(pick, number, &url, tx);
            }
        },
    );
}

impl AppState {
    pub(super) fn take_pull_pick(&mut self, pick: &Pick, number: u64, url: &str, tx: &mut Tx) {
        let url = url.to_owned();
        match pick {
            Pick::Open => self.open_pull_request_by_settings(&url, tx),
            Pick::On(on) => self.run(Command::OpenPullRequest { url, on: *on }, tx),
            Pick::CopyLink => tx.copy(url),
            Pick::CopyNumber => tx.copy(format!("#{number}")),
        }
    }
}
