//! What macOS moves in a window on screen, over every scene of the app.

use std::thread;
use std::time::Duration;

use rune::{Key, Mods};

use crate::screens::scenes;
use crate::shell::command::Command;
use crate::shell::route::Route;
use crate::testing::Rig;

fn at(name: &str) -> Rig {
    let (_, set) = scenes()
        .into_iter()
        .find(|(each, _)| *each == name)
        .unwrap();
    let mut rig = Rig::on_screen();
    rig.update(move |app, _| set(app));
    settle(&mut rig);
    rig
}

fn settle(rig: &mut Rig) {
    for _ in 0..6 {
        rig.rt.frame(0.5);
    }
}

/// What Rune still moves by itself: a card or a column in a hand, until it is put down, and what is loading.
const BY_RUNE: [&str; 7] = [
    "board/dragging-agent",
    "board/moving-agents",
    "board/loading",
    "board/not-connected",
    "board/sync-failed",
    "captain/loading",
    "prs/loading",
];

/// Whether Rune says so: the app has to say it itself, before Rune has built anything.
fn is_behind_a_modal(rig: &Rig) -> bool {
    rig.rt.core().has_window_modal()
}

/// Whether Rune draws the window again and again.
fn is_drawing(rig: &Rig) -> bool {
    let rest = rig.rt.next_wake();
    rest.is_some_and(|rest| rest < Duration::from_millis(200))
}

#[test]
fn rune_draws_no_screen_again_and_again_unless_something_modal_is_open() {
    let names: Vec<_> = scenes().into_iter().map(|(name, _)| name).collect();
    let wrong_in = |names: &[&'static str]| {
        let wrong = names.iter().filter_map(|name| {
            let rig = at(name);
            let (is_modal, slots) = (is_behind_a_modal(&rig), rig.rt.native_views().len());
            // Rune hides the slots behind something modal, so what moves there has to be its own drawing.
            let is_right = if is_modal {
                slots == 0
            } else {
                is_drawing(&rig) == BY_RUNE.contains(name)
            };
            (!is_right).then(|| format!("{name}: modal {is_modal}, {slots} slots"))
        });
        wrong.collect::<Vec<_>>()
    };
    let wrong: Vec<_> = thread::scope(|scope| {
        let parts = names.chunks(names.len().div_ceil(4));
        let parts: Vec<_> = parts.map(|part| scope.spawn(|| wrong_in(part))).collect();
        parts
            .into_iter()
            .flat_map(|part| part.join().unwrap())
            .collect()
    });
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

fn slots(rig: &Rig) -> usize {
    rig.rt.native_views().len()
}

#[test]
fn a_working_card_has_its_light_and_claw_until_it_is_picked_up() {
    let rig = at("board/busy");
    assert_eq!(
        slots(&rig),
        3,
        "the spinner in the sidebar, the light and the claw"
    );
    // A card in a hand leans and grows, and so does a column: those are drawn by Rune, and end with the drag.
    assert_eq!(slots(&at("board/dragging-agent")), 1);
    assert_eq!(slots(&at("board/moving-agents")), 1);
}

#[test]
fn a_chat_with_a_running_tool_has_every_spinner_in_a_slot() {
    let rig = at("captain/tool-running");
    assert_eq!(slots(&rig), 6, "three in the chat besides the board's");
}

#[test]
fn a_modal_gives_the_slots_back_when_it_closes() {
    let mut rig = at("rest/agent-elsewhere");
    assert_eq!(slots(&rig), 1);
    rig.run(Command::Show(Route::Settings));
    settle(&mut rig);
    assert!(is_behind_a_modal(&rig) && is_drawing(&rig));
    rig.key(Key::Escape, Mods::default());
    settle(&mut rig);
    assert_eq!(slots(&rig), 1);
    assert!(!is_drawing(&rig));
}

#[test]
fn a_slot_follows_its_card_as_the_window_is_resized() {
    let mut rig = at("captain/tool-running");
    let right = |rig: &Rig| {
        let slots = rig.rt.native_views().iter();
        slots.map(|slot| slot.rect[0]).fold(0.0, f32::max)
    };
    let (before, count) = (right(&rig), slots(&rig));
    rig.rt.set_viewport((1480.0, 900.0), 1.0);
    settle(&mut rig);
    assert_eq!(right(&rig), before + 200.0, "the chat is at the right edge");
    assert_eq!(slots(&rig), count);
    assert!(!is_drawing(&rig));
}
