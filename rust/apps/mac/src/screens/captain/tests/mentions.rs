//! The list over the message box: what it shows, and how often it is made.

use clawban_engine::command::{CardCommand, CardField};
use rune::Key;

use super::{NONE, chats, scene, write};
use crate::shell::command::{Command, ZoomStep};
use crate::testing::Rig;

/// What the list says, top to bottom.
fn listed(rig: &Rig) -> Vec<String> {
    let elements = rig.rt.elements();
    let is_row = |key: &str| key.starts_with("choice-");
    let rows = elements
        .iter()
        .filter(|e| e.key.as_deref().is_some_and(is_row));
    rows.filter_map(|e| e.label.clone()).collect()
}

fn typed(text: &str) -> Rig {
    let mut rig = scene("captain/chat");
    write(&mut rig, text);
    rig
}

#[test]
fn an_at_and_a_slash_list_these_in_this_order() {
    assert_eq!(
        listed(&typed("@map")),
        ["TRL-6 Fix map tiles flickering on zoom",]
    );
    assert_eq!(
        listed(&typed("@")),
        [
            "TRL-11 Share a trip by read-only link",
            "TRL-12 Offline mode for saved trails",
            "TRL-13 Write the setup guide",
            "TRL-9 Trip planner: dates, group and route",
            "TRL-10 Packing checklist per trip",
            "TRL-7 Weather forecast for the trip dates",
            "TRL-14 Ask before deleting a trip",
            "TRL-4 Trail page with an elevation chart",
        ]
    );
    assert_eq!(
        listed(&typed("/")),
        [
            "/map-tiles Rebuild the map tiles",
            "/changelog Write the changelog",
        ]
    );
}

/// How often something was looked for while `act` ran and in the redraws after it, and how many rows were built.
fn redone(rig: &mut Rig, act: impl FnOnce(&mut Rig)) -> (u64, usize) {
    let so_far = |rig: &Rig| {
        let found = &chats(rig).found;
        (found.count(), found.built.get())
    };
    let before = so_far(rig);
    act(rig);
    for _ in 0..10 {
        rig.rt.invalidate();
        rig.rt.frame(1.0 / 60.0);
    }
    let now = so_far(rig);
    (now.0 - before.0, now.1 - before.1)
}

/// Gives a card that is on the list another name.
fn rename(rig: &mut Rig) {
    let view = rig.app().view().unwrap();
    let board = rig.app().selected.unwrap();
    let mut cards = view.cards_on(board);
    let card = cards.find(|card| card.title.starts_with("Offline mode"));
    let id = card.unwrap().id;
    rig.update(|app, tx| {
        let title = CardField::Title("Offline maps".to_owned());
        app.apply(CardCommand::Edit(id, vec![title]), tx).unwrap();
    });
}

#[test]
fn a_redraw_looks_for_no_card_again() {
    let mut rig = typed("@");
    let rows = listed(&rig).len();
    let found = &chats(&rig).found;
    assert!(found.count() > 0 && found.built.get() >= rows);
    assert_eq!(redone(&mut rig, |_| {}), (0, 0), "drawn again");
    let down = |rig: &mut Rig| rig.key(Key::Down, NONE);
    assert_eq!(redone(&mut rig, down), (0, 2), "the row left and the next");

    let zoom = |rig: &mut Rig| rig.run(Command::Zoom(ZoomStep::Bigger));
    assert_eq!(redone(&mut rig, zoom), (0, rows), "another look");

    // One change, and it is looked for once.
    assert_eq!(redone(&mut rig, rename), (1, rows), "a card");
    let is_new = |row: &String| row.contains("Offline maps");
    assert!(listed(&rig).iter().any(is_new));
    let letter = |rig: &mut Rig| rig.rt.paste("offline");
    assert_eq!(redone(&mut rig, letter), (1, 1), "a query");
}

#[test]
fn a_redraw_looks_for_no_skill_again() {
    let mut rig = typed("/");
    assert_eq!(redone(&mut rig, |_| {}), (0, 0), "drawn again");
    let down = |rig: &mut Rig| rig.key(Key::Down, NONE);
    assert_eq!(redone(&mut rig, down), (0, 2), "the row left and the next");
    assert_eq!(redone(&mut rig, rename), (0, 0), "skills aren't on a board");
    let letter = |rig: &mut Rig| rig.rt.paste("ch");
    assert_eq!(redone(&mut rig, letter), (1, 1), "a query");
}
