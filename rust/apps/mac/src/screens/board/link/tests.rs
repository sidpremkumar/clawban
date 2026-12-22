use clawban_domain::board::canvas::LinkedCanvas;
use rune::Key;

use crate::screens::board::menus::{self, Pick};
use crate::screens::settings::testing::{NONE, check_keyboard, golden, rig_at, scenes_of, type_in};
use crate::shell::command::Command;
use crate::testing::Rig;

fn linked(rig: &Rig) -> Vec<LinkedCanvas> {
    let app = rig.app();
    let view = app.view().unwrap();
    app.board(&view).unwrap().linked_canvases.clone()
}

#[test]
fn a_canvas_is_linked_with_return_and_unlinked_again() {
    let mut rig = Rig::new();
    let picks = menus::board(rig.app()).unwrap().picks;
    assert!(picks.contains(&Pick::Run(Command::LinkCanvas)));
    rig.run(Command::LinkCanvas);
    type_in(&mut rig, "nope!");
    assert!(rig.says("That isn't a Studio canvas link or id."));
    rig.key(Key::Enter, NONE);
    assert!(rig.app().sheet.is_some() && linked(&rig).is_empty());
    for _ in 0..5 {
        rig.key(Key::Backspace, NONE);
    }
    type_in(&mut rig, "https://studio.vitalize.build/c/trail-status");
    rig.key(Key::Tab, NONE);
    type_in(&mut rig, "Trail status");
    rig.key(Key::Enter, NONE);
    assert!(rig.app().sheet.is_none());
    let canvas = linked(&rig).remove(0);
    assert_eq!(
        (canvas.id.as_str(), canvas.title.as_str()),
        ("trail-status", "Trail status")
    );

    let picks = menus::board(rig.app()).unwrap().picks;
    assert!(picks.contains(&Pick::OpenUrl(canvas.url())));
    assert!(picks.contains(&Pick::Copy(canvas.url())));
    rig.run(Command::LinkCanvas);
    rig.click("unlink-trail-status");
    assert!(linked(&rig).is_empty());
}

#[test]
fn the_link_canvas_sheet_looks_like_its_pictures() {
    for name in scenes_of("board/link") {
        golden("board/link", name);
    }
}

#[test]
fn the_link_canvas_sheet_is_used_from_the_keyboard() {
    for name in scenes_of("board/link") {
        let scene = format!("board/link/{name}");
        check_keyboard(&mut rig_at(&scene), "sheet", &scene);
    }
}
