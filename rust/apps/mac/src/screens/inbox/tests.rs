//! The inbox in the whole app: each control, and what an answer does here and on the Bridge.

use clawban_domain::bridge::ItemKind;
use clawban_domain::ids::{BoardId, InboxItemId};
use clawban_domain::inbox::{InboxItem, InboxKind};
use clawban_engine::command::{PanelEdit, UiCommand};
use clawban_kit::theme::Theme;
use clawban_kit::tokens::{Tokens, Zoom};
use clawban_store::settings::ui_state::PanelTab;
use rune::Key;

use super::scenes::{self, add, full, item, open};
use super::tray::bar_height;
use crate::screens::bridge::tests::{has, settle, tab_reaches_everything};
use crate::screens::captain::subject;
use crate::screens::missions::scenes::post_crew;
use crate::shell::command::Command;
use crate::shell::route::Route;
use crate::testing::Rig;

const NONE: rune::Mods = rune::Mods {
    shift: false,
    cmd: false,
    alt: false,
    ctrl: false,
    logo: false,
};
const LOOP: &str = "Loop paused: TRL-15 — Loop paused · 3x CI";
const TILES: &str = "Which map tiles for offline mode?";

pub fn trailhead(tab: PanelTab) -> (Rig, BoardId) {
    let mut rig = Rig::new();
    let mut board = None;
    rig.update(|app, _| board = open(app, "Trailhead", tab));
    rig.frames();
    (rig, board.unwrap())
}

/// The inbox item with this summary, as the board has it now.
fn found(rig: &Rig, board: BoardId, summary: &str) -> InboxItem {
    let view = rig.app().view().unwrap();
    let mut items = view.board(board).unwrap().inbox.iter();
    items.find(|item| item.summary == summary).unwrap().clone()
}

/// The inbox items the Bridge lists.
fn on_the_bridge(rig: &Rig) -> Vec<InboxItemId> {
    let items = rig.app().view().unwrap().bridge(rig.app().seen());
    let ids = items.into_iter().filter_map(|item| match item.kind {
        ItemKind::Inbox(item) => Some(item.id),
        _ => None,
    });
    ids.collect()
}

/// The key of a control of an item's form.
fn control(rig: &Rig, what: &str, id: &InboxItemId) -> String {
    let elements = rig.rt.elements();
    let mut keys = elements.into_iter().filter_map(|e| e.key);
    let ends = id.to_string();
    let found = keys.find(|key| key.starts_with(what) && key.ends_with(&ends));
    found.unwrap_or_else(|| panic!("no {what} for {id}"))
}

fn reply(rig: &mut Rig, id: &InboxItemId, words: &str) {
    let field = control(rig, "field-", id);
    rig.click(&field);
    rig.rt.paste(words);
    rig.frames();
}

#[test]
fn an_answer_in_the_tray_is_an_answer_on_the_bridge_too() {
    let (mut rig, board) = trailhead(PanelTab::Chat);
    let id = found(&rig, board, LOOP).id;
    assert_eq!(on_the_bridge(&rig), std::slice::from_ref(&id));

    assert!(has(&rig, "1 agent waiting · 1 need you"));
    rig.click("inbox-tray");
    reply(&mut rig, &id, "Try  once more");
    rig.key(Key::Enter, NONE);

    // The demo's board has no minion that must hear it first.
    let answered = found(&rig, board, LOOP);
    assert_eq!(answered.resolution.as_deref(), Some("Try once more"));
    assert!(on_the_bridge(&rig).is_empty());
    rig.run(Command::Show(Route::Bridge));
    assert!(!has(&rig, LOOP), "it left the Bridge's list");
}

#[test]
fn an_item_is_resolved_in_the_tab_and_listed_under_resolved() {
    let (mut rig, board) = trailhead(PanelTab::Inbox);
    let id = found(&rig, board, LOOP).id;
    let dismiss = control(&rig, "dismiss-", &id);
    rig.click(&dismiss);
    assert_eq!(
        found(&rig, board, LOOP).resolution.as_deref(),
        Some("Dismissed")
    );
    assert!(!has(&rig, "Dismissed"), "folded");
    rig.click("inbox-resolved");
    assert!(has(&rig, "Dismissed"));
}

#[test]
fn an_answer_a_minion_waits_for_is_a_dry_run() {
    let (mut rig, board) = trailhead(PanelTab::Inbox);
    rig.update(|app, _| {
        full(app, PanelTab::Inbox);
    });
    rig.frames();
    let id = found(&rig, board, TILES).id;
    let pick = control(&rig, "option-0-", &id);
    rig.click(&pick);
    assert!(has(&rig, "Dry run: nothing was sent"));
    assert!(found(&rig, board, TILES).is_open(), "nobody heard it");
}

#[test]
fn discussing_an_item_is_a_dry_run() {
    let (mut rig, board) = trailhead(PanelTab::Inbox);
    let id = found(&rig, board, LOOP).id;
    let discuss = control(&rig, "discuss-", &id);
    rig.click(&discuss);
    assert!(has(&rig, "Dry run: nothing was sent"));
    assert!(!found(&rig, board, LOOP).is_held());
}

#[test]
fn what_is_typed_stays_while_something_else_changes() {
    let (mut rig, board) = trailhead(PanelTab::Inbox);
    let mut told = None;
    rig.update(|app, _| {
        let item = item(app, 1, InboxKind::Fyi, "The build is green", "");
        told = Some(item.id.clone());
        add(app, board, item);
    });
    rig.frames();
    let told = told.unwrap();
    reply(&mut rig, &told, "Thanks");
    // The Bridge doesn't list what only tells something, and it keeps what is typed.
    let id = found(&rig, board, LOOP).id;
    let dismiss = control(&rig, "dismiss-", &id);
    rig.click(&dismiss);
    let send = control(&rig, "send-", &told);
    rig.click(&send);
    let answered = found(&rig, board, "The build is green");
    assert_eq!(answered.resolution.as_deref(), Some("Thanks"));
}

#[test]
fn the_inbox_has_the_message_board_as_its_second_page() {
    let (mut rig, board) = trailhead(PanelTab::Inbox);
    rig.update(|app, _| post_crew(app, board, None));
    assert!(has(&rig, "Message board, 4"));
    rig.click("inbox-posts");
    assert!(has(&rig, "CI is slow today"));
    assert!(
        tab_reaches_everything(&mut rig)
            .iter()
            .any(|key| key == "crew-to-trigger")
    );
    rig.click("inbox-needs");
    settle(&mut rig);
    assert!(!has(&rig, "CI is slow today"));
}

#[test]
fn tab_reaches_every_control() {
    for (name, scene) in scenes::ALL {
        let mut rig = Rig::new();
        rig.update(|app, _| scene(app));
        rig.frames();
        let visited = tab_reaches_everything(&mut rig);
        assert!(!visited.is_empty(), "{name}");
    }
}

#[test]
fn the_tray_opens_with_the_keyboard_and_only_over_the_captains_chat() {
    let (mut rig, board) = trailhead(PanelTab::Chat);
    rig.update(|_, tx| tx.focus("inbox-tray", true));
    rig.key(Key::Enter, NONE);
    assert!(rig.rt.find("inbox-tray-list").is_some());
    rig.key(Key::Enter, NONE);
    assert!(rig.rt.find("inbox-tray-list").is_none());

    let view = rig.app().view().unwrap();
    let mut cards = view.cards_on(board);
    let card = cards.find(|card| card.agent.as_ref().is_some_and(|a| a.can_chat()));
    let card = card.unwrap().id;
    rig.run(Command::OpenAgent(card));
    assert_ne!(
        subject::on_show(rig.app()).unwrap().who,
        subject::Who::Captain
    );
    assert!(rig.rt.find("inbox-tray").is_none());
}

#[test]
fn a_board_with_nothing_in_its_inbox_has_no_tray() {
    let (mut rig, _) = trailhead(PanelTab::Chat);
    assert!(rig.rt.find("inbox-tray").is_some());
    let view = rig.app().view().unwrap();
    let chores = view.boards().into_iter().find(|b| b.name == "Chores");
    let chores = chores.unwrap().id;
    rig.run(Command::OpenBoard(chores));
    rig.update(|app, tx| {
        let edit = PanelEdit::Open(true);
        app.apply(
            UiCommand::Panel {
                board: chores,
                edit,
            },
            tx,
        );
    });
    rig.frames();
    assert!(rig.rt.find("inbox-tray").is_none());
}

#[test]
fn the_bar_grows_with_the_text() {
    let tall = |size: f32| {
        let palette = Rig::new().app().theme().p.clone();
        bar_height(&Theme::new(palette, Tokens::MAC.zoomed(Zoom::new(size))))
    };
    assert!((tall(1.0) - 28.0).abs() < 0.001);
    assert!((tall(1.5) - 42.0).abs() < 0.001);
}
