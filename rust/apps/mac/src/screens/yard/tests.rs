use std::sync::atomic::Ordering;
use std::time::Duration;

use clawban_domain::coordinator::Minion;
use clawban_domain::ids::BoardId;
use clawban_domain::mission::mates::{MateStart, needs_handoff};
use clawban_engine::command::{CoordinatorCommand, PanelEdit, UiCommand};
use clawban_engine::engine::Engine;
use clawban_kit::ui::DryRunNotice;
use clawban_store::settings::ui_state::PanelTab;
use rune::{Key, Mods};

use super::chat::rail_width;
use super::{ROOT, panel, scenes};
use crate::screens::bridge::tests::{
    CMD, command_click, has, is_off, settle, tab_reaches_everything,
};
use crate::screens::card::hands::live_rig;
use crate::shell::command::Command;
use crate::shell::route::Route;
use crate::testing::Rig;

const NONE: Mods = Mods {
    shift: false,
    cmd: false,
    alt: false,
    ctrl: false,
    logo: false,
};

fn yard(name: &str) -> (Rig, BoardId) {
    let mut rig = Rig::new();
    rig.update(|app, _| {
        scenes::open(app, name).unwrap();
    });
    let board = rig.board(name);
    (rig, board)
}

fn mission(rig: &Rig, board: BoardId, title: &str) -> clawban_domain::ids::MissionId {
    let view = rig.app().view().unwrap();
    let missions = view.missions_on(board).iter();
    let mut found = missions.filter(|m| m.title == title);
    found.next().unwrap().id
}

fn shown(rig: &Rig, board: BoardId) -> clawban_store::settings::ui_state::CaptainPanel {
    let view = rig.app().view().unwrap();
    panel(rig.app(), view.board(board).unwrap())
}

#[test]
fn it_lays_out_with_its_missions() {
    let (rig, board) = yard("Trailhead");
    assert_eq!(rig.app().main_route(), Some(Route::Yard));
    let elements = rig.rt.elements();
    let root = elements.iter().find(|e| e.key.as_deref() == Some(ROOT));
    let [_, _, width, height] = root.unwrap().rect;
    assert!(width > 0.0 && height > 0.0);
    for title in ["Offline mode", "Trail sharing"] {
        let key = format!("yard-mission-{}", mission(&rig, board, title));
        assert!(rig.rt.find(&key).is_some(), "{title}");
    }
    // Proposed and cancelled ones aren't under way.
    let key = format!("yard-mission-{}", mission(&rig, board, "Search overhaul"));
    assert!(rig.rt.find(&key).is_none());
}

#[test]
fn what_is_next_opens_where_it_is_answered() {
    let (mut rig, board) = yard("Trailhead");
    assert!(has(&rig, "Up next: Answer 1 question, Offline mode"));
    rig.click("yard-up-next");
    let offline = mission(&rig, board, "Offline mode");
    assert_eq!(shown(&rig, board).mission, Some(offline));
    let view = rig.app().view().unwrap();
    assert_eq!(view.board(board).unwrap().live_mission_id, Some(offline));
    assert_eq!(rig.app().main_route(), Some(Route::Yard));
}

#[test]
fn the_rows_switch_the_chat() {
    let (mut rig, board) = yard("Trailhead");
    let sharing = mission(&rig, board, "Trail sharing");
    rig.click(&format!("yard-mission-{sharing}"));
    assert_eq!(shown(&rig, board).mission, Some(sharing));
    assert!(
        rig.rt.find("yard-canvas").is_none(),
        "only the board's chat"
    );
    rig.click("yard-crew");
    assert!(shown(&rig, board).crew_open);
    assert!(has(&rig, "the message board"));
    rig.click("yard-chat");
    let panel = shown(&rig, board);
    assert!(!panel.crew_open && panel.mission.is_none());

    let view = rig.app().view().unwrap();
    let mut cards = view.cards_on(board);
    let card = cards.find(|c| c.title == "Save trails to a wishlist");
    let card = card.unwrap().id;
    rig.click(&format!("yard-agent-{card}"));
    assert_eq!(shown(&rig, board).agent_card, Some(card));
    rig.click("yard-crew");
    assert!(rig.rt.find("crew-field").is_some());
}

/// The Yard has no tabs, so the one the panel was left on beside the board says nothing here.
#[test]
fn the_message_board_shows_after_the_panel_was_left_on_the_minion() {
    let (mut rig, board) = yard("Trailhead");
    rig.update(|app, tx| {
        let view = app.view().unwrap();
        let captain = view.board(board).unwrap().captain.as_ref().unwrap();
        let thread = captain.thread.clone();
        let minion = Box::new(Minion { thread });
        app.apply(CoordinatorCommand::SetMinion(board, Some(minion)), tx);
        let edit = PanelEdit::Tab(PanelTab::Minion);
        app.apply(UiCommand::Panel { board, edit }, tx);
    });
    rig.click("yard-crew");
    assert!(rig.rt.find("crew-field").is_some());
    assert!(rig.rt.find("composer").is_none());
}

/// Without its own mate a mission gets one as its chat opens. When that fails, opening it again doesn't try at once.
#[test]
fn a_mate_that_could_not_start_is_left_alone_for_a_while() {
    let (mut rig, _written) = live_rig();
    rig.update(|app, _| {
        scenes::open(app, "Trailhead").unwrap();
    });
    let board = rig.board("Trailhead");
    let view = rig.app().view().unwrap();
    let mut missions = view.missions_on(board).iter();
    let without = missions.find(|m| needs_handoff(m)).unwrap().id;
    let desk = rig.app().engine().and_then(Engine::services).unwrap();
    let start = || desk.errands.mate_start(without);
    let key = format!("yard-mission-{without}");
    assert_eq!(start(), MateStart::NotTried);
    rig.click(&key);
    let failed = || matches!(start(), MateStart::FailedAt(_));
    while !failed() {
        std::thread::sleep(Duration::from_millis(5));
    }
    rig.click("yard-chat");
    rig.click(&key);
    assert_eq!(shown(&rig, board).mission, Some(without));
    assert!(failed(), "{:?}", start());
}

/// A press with ⌘ held names the row in the chat, and the chat on show stays.
#[test]
fn a_command_press_names_it_in_the_chat() {
    let (mut rig, board) = yard("Trailhead");
    let sharing = mission(&rig, board, "Trail sharing");
    let view = rig.app().view().unwrap();
    let mut cards = view.cards_on(board);
    let card = cards.find(|c| c.title == "Save trails to a wishlist");
    let card = card.unwrap().id;
    let before = shown(&rig, board);
    let keys = [
        format!("yard-mission-{sharing}"),
        format!("yard-agent-{card}"),
    ];
    for key in keys {
        command_click(&mut rig, &key);
    }
    let now = shown(&rig, board);
    assert_eq!(
        (now.mission, now.agent_card),
        (before.mission, before.agent_card)
    );
    assert_eq!(rig.app().main_route(), Some(Route::Yard));
    rig.update(|app, _| {
        let on = crate::screens::captain::subject::on_show(app).unwrap();
        let said = app.chats_mut().chat(on.thread()).draft.markdown();
        assert!(said.contains("Trail sharing"), "{said}");
        assert!(said.contains("Save trails to a wishlist"), "{said}");
    });
}

#[test]
fn a_section_folds() {
    let (mut rig, _) = yard("Trailhead");
    assert!(rig.rt.find("yard-fold-Failed").is_some());
    let running = |rig: &Rig| {
        let elements = rig.rt.elements();
        elements
            .iter()
            .filter(|e| {
                e.key
                    .as_deref()
                    .is_some_and(|k| k.starts_with("yard-agent"))
            })
            .count()
    };
    let before = running(&rig);
    rig.click("yard-fold-Failed");
    settle(&mut rig);
    assert_eq!(running(&rig), before - 2);
    rig.click("yard-fold-Failed");
    rig.click("yard-fold-Running");
    assert_eq!(running(&rig), before + 1);
}

#[test]
fn escape_goes_back_to_the_board() {
    let (mut rig, _) = yard("Trailhead");
    rig.click("yard-chat");
    rig.key(Key::Escape, NONE);
    assert_eq!(rig.app().main_route(), Some(Route::Board));
}

#[test]
fn the_canvas_hides() {
    let (mut rig, board) = yard("Trailhead");
    assert!(has(&rig, "Ask captain to refresh"));
    rig.click("yard-canvas");
    settle(&mut rig);
    assert!(shown(&rig, board).board_canvas_hidden);
    assert!(!has(&rig, "Ask captain to refresh"));
}

#[test]
fn asking_for_a_canvas_is_a_dry_run() {
    for name in ["Trailhead", "Chores"] {
        let (mut rig, _) = yard(name);
        rig.click("yard-canvas-ask");
        assert!(has(&rig, DryRunNotice::TITLE), "{name}");
    }
}

/// Pressed twice while the captain is being asked, it is asked once. When that failed it can be asked again.
#[test]
fn the_captain_is_asked_for_a_canvas_once() {
    let (mut rig, written) = live_rig();
    rig.update(|app, _| {
        scenes::open(app, "Trailhead").unwrap();
    });
    settle(&mut rig);
    let canvas = "yard-canvas-ask";
    let asked = || {
        let told = written.told.lock().unwrap();
        told.iter()
            .filter(|(_, said)| said.contains("canvas"))
            .count()
    };
    assert_eq!(asked(), 0);
    let held = rig.hold_back();
    for (tries, is_heard) in [(1, false), (2, true)] {
        written.is_heard.store(is_heard, Ordering::SeqCst);
        assert!(!is_off(&rig, canvas), "try {tries}");
        rig.click(canvas);
        assert!(is_off(&rig, canvas));
        rig.click(canvas);
        rig.key(Key::Enter, CMD);
        rig.update(|app, tx| app.ask_for_canvas(true, tx));
        held.catch_up();
        rig.frames();
        assert_eq!(asked(), tries);
    }
    assert!(!is_off(&rig, canvas));
}

#[test]
fn the_chat_leaves_the_canvas_half_the_room() {
    for (room, width) in [(600.0, 330.0), (900.0, 432.0), (1600.0, 460.0)] {
        assert!((rail_width(room) - width).abs() < 0.1, "{room}");
    }
}

#[test]
fn tab_reaches_every_control() {
    for (name, scene) in scenes::ALL {
        let mut rig = Rig::new();
        rig.update(|app, _| scene(app));
        let visited = tab_reaches_everything(&mut rig);
        assert!(visited.iter().any(|key| key == "yard-board"), "{name}");
    }
}

#[test]
fn the_toolbar_and_the_shortcut_open_it_and_close_it() {
    let mut rig = Rig::new();
    let board = rig.board("Trailhead");
    rig.run(Command::OpenBoard(board));
    assert!(has(&rig, "waiting on you"));
    rig.click("shipping-yard");
    assert_eq!(rig.app().main_route(), Some(Route::Yard));
    rig.click("shipping-yard");
    assert_eq!(rig.app().main_route(), Some(Route::Board));

    let entry = |rig: &Rig| {
        let all = crate::platform::menu::entries(rig.app());
        let entry = all
            .into_iter()
            .find(|e| e.title == "Shipping Yard")
            .unwrap();
        (entry.keys, entry.enabled)
    };
    assert_eq!(entry(&rig), (Some("alt+mod+y"), true));
    rig.run(Command::ToggleShippingYard);
    assert_eq!(rig.app().main_route(), Some(Route::Yard));

    // There is no yard to open where no board is on show, or on a board without a captain.
    rig.run(Command::ToggleBridge);
    assert!(!entry(&rig).1);
    let chores = rig.board("Chores");
    rig.run(Command::OpenBoard(chores));
    settle(&mut rig);
    assert!(!entry(&rig).1);
    assert!(rig.rt.find("shipping-yard").is_none());
    rig.run(Command::ToggleShippingYard);
    assert_eq!(rig.app().main_route(), Some(Route::Board));
}
