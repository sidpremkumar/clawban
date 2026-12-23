use std::rc::Rc;

use clawban_domain::ids::CardId;
use clawban_engine::command::{CardCommand, CardField};
use rune::{Key, Mods};

use super::find::Found;
use crate::screens::bridge::tests::{
    CMD, NONE, focus, has, settle, tab_reaches_everything, type_text,
};
use crate::shell::command::Command;
use crate::shell::route::Route;
use crate::testing::Rig;

fn open() -> Rig {
    let mut rig = Rig::new();
    rig.run(Command::FindAgent(None));
    settle(&mut rig);
    rig
}

fn card(rig: &Rig, title: &str) -> CardId {
    let view = rig.app().view().unwrap();
    let mut cards = view.workspace().cards.iter();
    cards.find(|card| card.title == title).unwrap().id
}

fn press(rig: &mut Rig, key: Key, mods: Mods) {
    rig.key(key, mods);
    settle(rig);
}

#[test]
fn a_word_of_a_title_finds_the_card_and_return_opens_it() {
    let mut rig = open();
    assert_eq!(focus(&rig), super::FIELD);
    type_text(&mut rig, "elevation");
    let found = card(&rig, "Trail page with an elevation chart");
    assert_eq!(*rig.app().found(), [Found::Agent(found)]);
    press(&mut rig, Key::Enter, NONE);
    assert!(rig.app().sheet.is_none());
    let panels = &rig.app().ui().boards.captain_panels;
    assert_eq!(panels[&rig.board("Trailhead")].agent_card, Some(found));
}

#[test]
fn a_card_without_an_agent_and_a_board_are_found_too() {
    let mut rig = open();
    let view = rig.app().view().unwrap();
    let mut cards = view.workspace().cards.iter();
    let plain = cards.find(|card| card.agent.is_none() && !card.title.is_empty());
    let (id, title) = plain.map(|card| (card.id, card.title.clone())).unwrap();
    type_text(&mut rig, &title);
    assert!(rig.app().found().contains(&Found::Card(id)), "{title}");

    rig.update(|app, _| app.search_for("chores".to_owned()));
    let board = rig.board("Chores");
    let found = rig.app().found();
    assert!(found.contains(&Found::Board(board)), "{found:?}");
    let at = found
        .iter()
        .position(|f| *f == Found::Board(board))
        .unwrap();
    for _ in 0..at {
        press(&mut rig, Key::Down, NONE);
    }
    press(&mut rig, Key::Enter, NONE);
    assert_eq!(rig.app().main_route(), Some(Route::Board));
    assert_eq!(rig.app().selected, Some(board));
}

#[test]
fn the_arrows_go_through_the_results_and_stop_at_the_ends() {
    let mut rig = open();
    let found = rig.app().found();
    assert!(found.len() > 2);
    press(&mut rig, Key::Up, NONE);
    assert_eq!(rig.app().current_found(), Some(found[0]));
    press(&mut rig, Key::Down, NONE);
    assert_eq!(rig.app().current_found(), Some(found[1]));
    for _ in 0..found.len() {
        press(&mut rig, Key::Down, NONE);
    }
    assert_eq!(rig.app().current_found(), found.last().copied());
    // Typing goes on in the field, and what was picked is gone from the results.
    assert_eq!(focus(&rig), super::FIELD);
    type_text(&mut rig, "elevation");
    assert_eq!(
        rig.app().current_found(),
        rig.app().found().first().copied()
    );
}

#[test]
fn command_return_shows_the_card_on_its_board() {
    let mut rig = open();
    type_text(&mut rig, "wishlist");
    let found = card(&rig, "Save trails to a wishlist");
    press(&mut rig, Key::Enter, CMD);
    assert!(rig.app().sheet.is_none());
    assert_eq!(rig.app().main_route(), Some(Route::Board));
    assert_eq!(rig.app().selected, Some(rig.board("Trailhead")));
    assert_eq!(rig.app().card, Some(found));
}

#[test]
fn escape_closes_it() {
    let mut rig = open();
    press(&mut rig, Key::Escape, NONE);
    assert!(rig.app().sheet.is_none());
}

#[test]
fn it_says_when_nothing_matches() {
    let mut rig = open();
    type_text(&mut rig, "zeppelin");
    settle(&mut rig);
    assert!(has(&rig, "No matching agents."));
    press(&mut rig, Key::Enter, NONE);
    assert!(rig.app().sheet.is_some(), "there is nothing to open");
}

#[test]
fn every_control_is_reached_with_tab_and_has_a_name() {
    let mut rig = open();
    type_text(&mut rig, "trail");
    settle(&mut rig);
    let visited = tab_reaches_everything(&mut rig);
    for key in [super::FIELD, "search-clear", "search-board", "search-open"] {
        assert!(visited.iter().any(|v| v == key), "{key}: {visited:?}");
    }
}

/// The lists of results that were made while `act` ran, each frame looked at. A search makes a new one.
fn searches(rig: &mut Rig, act: impl FnOnce(&mut Rig), frames: usize) -> usize {
    let mut lists = vec![rig.app().found()];
    act(rig);
    for _ in 0..frames {
        let now = rig.app().found();
        // The old ones are kept, so no new one can be at the place of another.
        if !lists.iter().any(|list| Rc::ptr_eq(list, &now)) {
            lists.push(now);
        }
        rig.rt.invalidate();
        rig.rt.frame(1.0 / 60.0);
    }
    lists.len() - 1
}

#[test]
fn it_searches_again_only_for_another_query_or_other_boards() {
    let mut rig = open();
    type_text(&mut rig, "trail");
    assert_eq!(searches(&mut rig, |_| {}, 30), 0, "drawn again");
    let arrows = |rig: &mut Rig| {
        for key in [Key::Down, Key::Down, Key::Up] {
            press(rig, key, NONE);
        }
    };
    assert_eq!(searches(&mut rig, arrows, 3), 0, "the arrows");
    let typed = |rig: &mut Rig| type_text(rig, "s");
    assert_eq!(searches(&mut rig, typed, 30), 1, "a key");

    // The window's own state isn't searched; what is on the boards is.
    let aside = |rig: &mut Rig| rig.run(Command::ToggleSidebar);
    assert_eq!(searches(&mut rig, aside, 3), 0, "the sidebar");
    rig.update(|app, _| app.search_for("zeppelin".to_owned()));
    assert!(rig.app().found().is_empty());
    let id = card(&rig, "Save trails to a wishlist");
    let rename = |rig: &mut Rig| {
        let title = CardField::Title("Zeppelin".to_owned());
        rig.update(|app, tx| {
            app.apply(CardCommand::Edit(id, vec![title]), tx).unwrap();
        });
    };
    assert_eq!(searches(&mut rig, rename, 3), 1, "another title");
    assert_eq!(rig.app().found().len(), 1);
}
