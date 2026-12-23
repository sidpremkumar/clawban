//! What macOS moves in a window on screen, over every scene of the app.

use std::thread;
use std::time::Duration;

use clawban_engine::command::{PanelEdit, UiCommand};
use clawban_store::settings::ui_state::PanelTab;
use rune::{Key, Mods, Tx};

use crate::screens::scenes;
use crate::shell::command::Command;
use crate::shell::route::{Over, Route};
use crate::shell::state::AppState;
use crate::shell::views;
use crate::testing::Rig;

fn at(name: &str) -> Rig {
    let (_, set) = scenes()
        .into_iter()
        .find(|(each, _)| *each == name)
        .unwrap();
    let mut rig = Rig::on_screen(set);
    settle(&mut rig);
    rig
}

fn settle(rig: &mut Rig) {
    for _ in 0..6 {
        rig.rt.frame(0.5);
    }
}

/// What Rune still moves by itself: a card or a column in a hand, until it is put down, and what is loading.
const BY_RUNE: [&str; 5] = [
    "board/dragging-agent",
    "board/moving-agents",
    "board/loading",
    "captain/loading",
    "prs/loading",
];

/// Whether Rune says so. The app has to say it itself, before Rune has built anything, and the two have to agree.
fn is_behind_a_modal(rig: &Rig) -> bool {
    let is_so = rig.rt.core().has_window_modal();
    assert_eq!(views::is_behind_a_modal(rig.app()), is_so, "the app's word");
    is_so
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

type Change = fn(&mut AppState, &mut Tx);

fn after(name: &str, change: Change) -> Rig {
    let mut rig = at(name);
    rig.update(change);
    settle(&mut rig);
    rig
}

/// The captain's picker lies over every tab of the panel, and over the yard's chat.
const PICK: Change = |app, tx| {
    let board = app.selected.unwrap();
    app.open_thread_picker(board, tx);
};
const NOTHING: Change = |_, _| {};

fn ask(app: &mut AppState) {
    let mission = app.view().unwrap().missions_on(app.selected.unwrap())[0].id;
    app.ask_to_cancel(mission);
}

fn delete_canvas(app: &mut AppState) {
    let board = app.selected.unwrap();
    let canvas = app.view().unwrap().board(board).unwrap().canvases[0]
        .id
        .clone();
    app.canvases_mut().deleting = Some((board, canvas));
}

fn show(app: &mut AppState, edit: PanelEdit, tx: &mut Tx) {
    let board = app.selected.unwrap();
    app.apply(UiCommand::Panel { board, edit }, tx);
}

#[test]
fn every_screen_that_opens_something_modal_says_so() {
    let opened: [(&str, Change); 16] = [
        ("board/prs", NOTHING),
        ("board/cards", NOTHING),
        ("board/color", NOTHING),
        ("captain/chat", PICK),
        ("captain/chat", |app, _| ask(app)),
        ("inbox/one", PICK),
        ("canvases/page", PICK),
        ("canvases/page", |app, _| delete_canvas(app)),
        ("missions/build", PICK),
        ("missions/build", |app, _| ask(app)),
        ("yard/board", PICK),
        ("yard/board", |app, _| ask(app)),
        ("yard/board", |app, _| delete_canvas(app)),
        ("missions/workbench", |app, _| ask(app)),
        ("prs/picker", NOTHING),
        ("pr_review/settings", NOTHING),
    ];
    for (number, (name, open)) in opened.into_iter().enumerate() {
        let rig = after(name, open);
        assert!(is_behind_a_modal(&rig), "{number}: {name}");
        assert_eq!(slots(&rig), 0, "{number}: {name}");
    }
}

/// What a screen keeps open while it isn't on show covers nothing.
#[test]
fn only_what_is_on_show_gives_the_spinners_back_to_rune() {
    let kept: [(&str, Change); 6] = [
        ("pr_review/settings", |app, _| app.over = Over::PullRequests),
        ("captain/chat", |app, tx| {
            PICK(app, tx);
            app.over = Over::Diagnostics;
        }),
        ("captain/chat", |app, tx| {
            PICK(app, tx);
            show(app, PanelEdit::Open(false), tx);
        }),
        ("canvases/delete", |app, tx| {
            show(app, PanelEdit::Tab(PanelTab::Chat), tx);
        }),
        ("missions/cancel", |app, tx| {
            show(app, PanelEdit::Tab(PanelTab::Inbox), tx);
        }),
        ("missions/cancel", |app, tx| {
            show(app, PanelEdit::ShowCrew(true), tx);
        }),
    ];
    let wrong = kept
        .into_iter()
        .enumerate()
        .filter_map(|(number, (name, change))| {
            let rig = after(name, change);
            let (word, is_so) = (
                views::is_behind_a_modal(rig.app()),
                rig.rt.core().has_window_modal(),
            );
            (word || is_so || is_drawing(&rig)).then(|| {
                format!(
                    "{number}: {name}: the app {word}, Rune {is_so}, drawing {}",
                    is_drawing(&rig)
                )
            })
        });
    let wrong: Vec<_> = wrong.collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn the_list_of_what_else_waits_is_not_modal() {
    let mut rig = at("board/busy");
    let count = slots(&rig);
    rig.click("next-more");
    settle(&mut rig);
    let popover = rig.app().board_screen().unwrap().popover;
    assert!(popover.is_some(), "it is open");
    assert!(!is_behind_a_modal(&rig));
    assert_eq!(slots(&rig), count);
    assert!(!is_drawing(&rig));
}
