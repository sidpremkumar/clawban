//! The card over a pull request's link, with a pointer and Rune's own clock, which goes on by a frame at a time.

use clawban_engine::command::{PanelEdit, UiCommand};
use clawban_store::settings::ui_state::PanelTab;

use super::super::demo::PULL;
use super::super::pull_card::PullCard;
use super::super::scenes::PULL_LINK;
use super::{Rig, chats, scene, scroll};

/// What the card says of the pull request.
const NAME: &str = "demo/trailhead #31";

/// Lets this many milliseconds go by.
fn wait(rig: &mut Rig, ms: u32) {
    for _ in 0..ms / 10 {
        rig.rt.frame(0.01);
    }
}

fn to_link(rig: &mut Rig) {
    let (x, y) = rig.rt.find(PULL).expect("the link isn't drawn");
    rig.rt.pointer_move(x, y);
}

fn away(rig: &mut Rig) {
    rig.rt.pointer_move(5.0, 5.0);
}

fn is_up(rig: &Rig) -> bool {
    let is_drawn = rig.rt.find("chat-pull-card").is_some();
    assert_eq!(is_drawn, chats(rig).pull_card.shown().is_some());
    is_drawn
}

/// The panel shows the inbox in the chat's place.
fn to_inbox(rig: &mut Rig) {
    let board = rig.app().selected.unwrap();
    let edit = PanelEdit::Tab(PanelTab::Inbox);
    rig.update(|app, tx| {
        app.apply(UiCommand::Panel { board, edit }, tx);
    });
}

/// The app with the card up.
fn opened() -> Rig {
    let mut rig = scene("captain/chat");
    to_link(&mut rig);
    wait(&mut rig, 500);
    assert!(is_up(&rig));
    rig
}

#[test]
fn a_card_opens_over_a_link_and_closes_after_the_pointer_left() {
    let mut rig = scene("captain/chat");
    to_link(&mut rig);
    wait(&mut rig, 400);
    assert!(!is_up(&rig));
    wait(&mut rig, 100);
    assert!(is_up(&rig) && rig.says(NAME));
    away(&mut rig);
    wait(&mut rig, 100);
    assert!(is_up(&rig), "it can still be reached");
    wait(&mut rig, 150);
    assert!(!is_up(&rig));
}

#[test]
fn it_stays_while_the_pointer_is_on_it() {
    let mut rig = opened();
    let (x, y) = rig.rt.find("chat-pull-card").unwrap();
    rig.rt.pointer_move(x, y);
    wait(&mut rig, 1000);
    assert!(is_up(&rig));
    away(&mut rig);
    wait(&mut rig, 300);
    assert!(!is_up(&rig));
}

#[test]
fn it_goes_with_the_link_and_with_the_chat() {
    let mut rig = opened();
    scroll(&mut rig, -4000.0);
    assert!(!is_up(&rig), "its link was scrolled away");

    let mut rig = opened();
    to_inbox(&mut rig);
    assert!(!is_up(&rig), "nothing could close it any more");

    let mut rig = scene("captain/chat");
    to_link(&mut rig);
    wait(&mut rig, 100);
    to_inbox(&mut rig);
    wait(&mut rig, 1000);
    assert!(!is_up(&rig), "it opened without its chat");
}

#[test]
fn the_scene_has_its_card_where_the_pointer_opens_it() {
    let mut rig = scene("captain/pull-card");
    assert!(is_up(&rig));
    rig.update(|app, _| app.chats_mut().pull_card = PullCard::default());
    to_link(&mut rig);
    wait(&mut rig, 500);
    let place = chats(&rig).pull_card.shown().unwrap();
    let is_near = |(a, b): (&f32, &f32)| (a - b).abs() < 1.0;
    assert!(place.rect.iter().zip(&PULL_LINK).all(is_near), "{place:?}");
}
