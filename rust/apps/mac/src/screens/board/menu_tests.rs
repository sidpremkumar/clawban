//! Every pop-up menu of the board and its toolbar, opened the way a hand or the keyboard does, 20 times over: each time
//! it must be on show, and gone once it is put away.

use clawban_domain::board::card_refs::Filter;
use clawban_domain::pr::list::PrFilter;
use clawban_integrations::http::status::{Level, Service, ServiceStatus};
use rune::{Key, Mods, PopupEntry, PopupItem, PopupMenu};

use super::state::Popover;
use crate::platform::menu::{Does, entries};
use crate::screens::settings::testing::rig_at;
use crate::shell::command::Command;
use crate::testing::Rig;

const TIMES: usize = 20;

fn trailhead() -> Rig {
    let mut rig = Rig::new();
    let board = rig.board("Trailhead");
    rig.run(Command::OpenBoard(board));
    rig
}

fn center(rig: &Rig, key: &str) -> (f32, f32) {
    let found = rig.rt.find(key);
    found.unwrap_or_else(|| panic!("{key} isn't built"))
}

fn press(rig: &mut Rig, (x, y): (f32, f32)) {
    rig.rt.pointer_move(x, y);
    rig.rt.pointer_down(x, y);
    rig.rt.pointer_up(x, y);
}

fn right_click(rig: &mut Rig, (x, y): (f32, f32)) {
    rig.rt.pointer_move(x, y);
    rig.rt.secondary_down(x, y);
    rig.rt.secondary_up(x, y);
}

/// Opens a menu and puts it away again, and again. `entry` is one of its lines.
fn opens(rig: &mut Rig, entry: &str, open: impl Fn(&mut Rig)) {
    for time in 1..=TIMES {
        assert!(rig.rt.popup_menu().is_none(), "one is open before {time}");
        open(rig);
        // As it is asked for in the next frame, whatever comes later.
        rig.rt.frame(1.0 / 60.0);
        let shown = rig.rt.popup_menu().map(words);
        let shown = shown.unwrap_or_else(|| panic!("no menu with {entry:?}, time {time}"));
        assert!(shown.contains(entry), "{shown}");
        rig.rt.resolve_popup(None).unwrap();
        rig.frames();
    }
}

fn words(menu: &PopupMenu) -> String {
    format!("{menu:?}")
}

/// By a press, and by Return and Space with the keyboard on it.
fn a_button_opens(rig: &mut Rig, key: &str, entry: &str) {
    opens(rig, entry, |rig| {
        let at = center(rig, key);
        press(rig, at);
    });
    for by in [Key::Enter, Key::Text(" ".into())] {
        opens(rig, entry, |rig| {
            let to = key.to_owned();
            rig.update(move |_, tx| tx.focus(to, false));
            rig.rt.frame(1.0 / 60.0);
            rig.key(by.clone(), Mods::default());
        });
    }
}

#[test]
fn the_board_options_open() {
    a_button_opens(&mut trailhead(), "board-options", "Show Done Column");
}

#[test]
fn the_other_ways_to_add_a_card_open() {
    a_button_opens(&mut trailhead(), "board-new-more", "Import Linear Issue…");
}

#[test]
fn the_new_menu_over_the_sidebar_opens() {
    a_button_opens(&mut trailhead(), "new", "New Section…");
}

fn first_column(rig: &Rig) -> String {
    let canvas = rig.app().board_screen().unwrap().canvas();
    canvas.state.columns()[0].id.to_string()
}

#[test]
fn a_columns_plus_opens() {
    let mut rig = trailhead();
    let add = format!("{}-add", first_column(&rig));
    a_button_opens(&mut rig, &add, "Import from Linear…");
}

#[test]
fn a_columns_menu_opens_on_its_header() {
    let mut rig = trailhead();
    let [x, y, ..] = {
        let canvas = rig.app().board_screen().unwrap().canvas();
        let column = canvas.state.columns()[0].id.clone();
        canvas.state.frames().column(&column).unwrap()
    };
    // Between the name and the buttons.
    opens(&mut rig, "Move Right", |rig| {
        right_click(rig, (x + 150.0, y + 24.0));
    });
}

#[test]
fn a_cards_menu_opens_on_the_card() {
    let mut rig = trailhead();
    let card = {
        let canvas = rig.app().board_screen().unwrap().canvas();
        canvas.state.columns()[0].cards[0].id.to_string()
    };
    opens(&mut rig, "Captain hands-off", |rig| {
        let at = center(rig, &card);
        right_click(rig, at);
    });
}

#[test]
fn a_cards_status_button_opens_a_menu_and_moves_the_card() {
    let mut rig = trailhead();
    let (card_id, from_name, to_id, to_name) = {
        let view = rig.app().view().unwrap();
        let board = view.board(rig.app().selected.unwrap()).unwrap();
        let canvas = rig.app().board_screen().unwrap().canvas();
        let card: clawban_domain::ids::CardId =
            canvas.state.columns()[0].cards[0].id.parse().unwrap();
        let from = view.card(card).unwrap().column_id;
        let from_name = board
            .columns
            .iter()
            .find(|c| c.id == from)
            .unwrap()
            .name
            .clone();
        let to = board.columns.iter().find(|c| c.id != from).unwrap();
        (card, from_name, to.id, to.name.clone())
    };
    let status = format!("{card_id}-status");
    a_button_opens(&mut rig, &status, &to_name);
    assert_eq!(rig.app().card, None, "status menu does not open the card");

    // Picking another column from the status menu moves the card there.
    let at = center(&rig, &status);
    press(&mut rig, at);
    rig.rt.frame(1.0 / 60.0);
    let (from_checked, to_pick) = {
        let menu = rig.rt.popup_menu().unwrap();
        let items: Vec<_> = menu
            .entries
            .iter()
            .filter_map(|entry| match entry {
                PopupEntry::Item(item) => Some(item),
                _ => None,
            })
            .collect();
        let from_item = items.iter().find(|item| item.title == from_name).unwrap();
        let to_item = items.iter().find(|item| item.title == to_name).unwrap();
        assert!(!to_item.checked, "{to_item:?}");
        (from_item.checked, to_item.id.clone())
    };
    assert!(from_checked, "current column is checked");
    rig.rt.resolve_popup(Some(&to_pick)).unwrap();
    rig.frames();
    let moved = rig.app().view().unwrap().card(card_id).unwrap().column_id;
    assert_eq!(moved, to_id);
    assert_eq!(rig.app().card, None);
}

/// A menu on the row of an open list that says `label` first.
fn a_row_opens(popover: Popover, label: &str, entry: &str) {
    let mut rig = trailhead();
    rig.update(move |app, _| app.board_screen_mut().unwrap().toggle(popover));
    let elements = rig.rt.elements();
    let row = elements.iter().find(|e| {
        let is_row = e.path.contains("board-popover");
        is_row && e.label.as_deref().is_some_and(|l| l.starts_with(label))
    });
    let [x, y, _, height] = row.expect("a row").rect;
    opens(&mut rig, entry, |rig| {
        right_click(rig, (x + 40.0, y + height / 2.0));
    });
}

#[test]
fn a_cards_menu_opens_on_its_row_behind_a_count() {
    let open = Popover::Refs {
        anchor: "next-open",
        filter: Filter::Open,
        mission: None,
    };
    a_row_opens(open, "Share a trip", "Copy Reference");
}

#[test]
fn a_pull_requests_menu_opens_on_its_row() {
    let pulls = Popover::Pulls(PrFilter::Open);
    a_row_opens(pulls, "Pull request #", "Open on GitHub");
}

#[test]
fn every_menu_offers_to_sync_only_where_linear_is_connected() {
    let mut rig = rig_at("board/loading");
    let board = rig.app().selected.unwrap();
    for (level, can) in [
        (Level::Off, false),
        (Level::NeedsSetup, false),
        (Level::Ok, true),
        (Level::Failing, true),
    ] {
        rig.update(move |app, _| {
            app.integrations = vec![ServiceStatus::new(Service::Linear, level, "")];
        });
        assert_eq!(rig.app().linear_sync().1, can, "{level:?}");
        let bar = entries(rig.app());
        let sync = Does::Run(Command::SyncLinear);
        let sync = bar.iter().find(|entry| entry.does == sync).unwrap();
        assert_eq!(sync.enabled, can, "{level:?}");
        let row = center(&rig, &format!("board-{board}"));
        right_click(&mut rig, row);
        rig.rt.frame(1.0 / 60.0);
        let entry = PopupItem::new("sync", "Sync Now").enabled(can);
        let shown = format!("{:?}", rig.rt.popup_menu().unwrap());
        assert!(shown.contains(&format!("{entry:?}")), "{level:?}: {shown}");
        rig.rt.resolve_popup(None).unwrap();
        rig.frames();
    }
}
