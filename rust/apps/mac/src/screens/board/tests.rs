//! The board in the whole app, on the demo's boards.

use clawban_domain::board::column::ColumnRole;
use clawban_domain::board::link::DeepLink;
use clawban_domain::card::agent::CardAgent;
use clawban_domain::card::{Card, Priority};
use clawban_domain::ids::{BoardId, CardId, ColumnId};
use clawban_domain::time::Span;
use clawban_engine::command::{CardCommand, CardDraft};
use clawban_engine::notify::OnShow;
use clawban_kit::board::{DragState, NextPress};
use clawban_kit::theme::{Appearance, Palette, Theme, ThemeDefinition};
use clawban_kit::tokens::Tokens;
use clawban_kit::ui::DryRunNotice;
use rune::{Key, Mods, WindowEvent};

use super::columns::{Filter, role_color};
use super::events;
use super::menus::{self, Pick};
use super::state::Popover;
use crate::app;
use crate::shell::command::Command;
use crate::shell::origin::Tap;
use crate::shell::state::{AppState, Phase};
use crate::startup::Place;
use crate::testing::{Rig, app_at};

const NONE: Mods = Mods {
    cmd: false,
    ctrl: false,
    alt: false,
    shift: false,
    logo: false,
};

pub(super) fn trailhead() -> (Rig, BoardId) {
    let mut rig = Rig::new();
    let board = rig.board("Trailhead");
    rig.run(Command::OpenBoard(board));
    (rig, board)
}

pub(super) fn column(app: &AppState, board: BoardId, role: ColumnRole) -> ColumnId {
    let view = app.view().unwrap();
    view.board(board).unwrap().column_for(role).unwrap().id
}

pub(super) fn cards(app: &AppState, column: ColumnId) -> Vec<CardId> {
    let view = app.view().unwrap();
    view.cards_in(column, None).iter().map(|c| c.id).collect()
}

fn card_that(app: &AppState, fits: impl Fn(&Card) -> bool) -> CardId {
    let view = app.view().unwrap();
    let board = app.selected.unwrap();
    let found = view.cards_on(board).find(|c| fits(c)).unwrap();
    found.id
}

pub(super) fn center(rig: &Rig, key: &str) -> (f32, f32) {
    let found = rig.rt.find(key);
    found.unwrap_or_else(|| panic!("{key} isn't built"))
}

/// Adds local cards until the column has this many.
pub(super) fn fill(rig: &Rig, board: BoardId, column: ColumnId, count: usize) {
    let engine = rig.app().engine().unwrap().clone();
    for index in cards(rig.app(), column).len()..count {
        let draft = CardDraft {
            board,
            column,
            title: format!("Card {index} with a title that can take two lines of its own"),
            notes: String::new(),
            priority: Priority::Medium,
            local_only: true,
        };
        engine.apply(CardCommand::Add(draft)).unwrap();
    }
}

/// Drags with the pointer in small steps, a frame each, and holds there.
fn carry(rig: &mut Rig, from: (f32, f32), to: (f32, f32)) {
    const STEPS: u8 = 24;
    rig.rt.pointer_move(from.0, from.1);
    rig.rt.pointer_down(from.0, from.1);
    for step in 1..=STEPS {
        let part = f32::from(step) / f32::from(STEPS);
        let at = |a: f32, b: f32| a + (b - a) * part;
        rig.rt.pointer_move(at(from.0, to.0), at(from.1, to.1));
        rig.rt.frame(1.0 / 60.0);
    }
}

fn settle(rig: &mut Rig) {
    for _ in 0..90 {
        rig.rt.frame(1.0 / 60.0);
    }
}

#[test]
fn a_card_dragged_across_columns_lands_in_the_gap_and_stays_there_after_a_restart() {
    let folder = tempfile::tempdir().unwrap();
    let start = || {
        let place = Place::demo(folder.path()).unwrap();
        let phase = Phase::of(place.open());
        app_at(place, phase)
    };
    let mut rig = Rig::with(start(), tempfile::tempdir().unwrap());
    let board = rig.board("Trailhead");
    rig.run(Command::OpenBoard(board));
    let from = column(rig.app(), board, ColumnRole::Todo);
    let to = column(rig.app(), board, ColumnRole::InProgress);
    let (moved, after) = (cards(rig.app(), from)[0], cards(rig.app(), to));

    let grip = center(&rig, &moved.to_string());
    let over = center(&rig, &after[0].to_string());
    carry(&mut rig, grip, (over.0, over.1 + 10.0));
    let target = {
        let screen = rig.app().board_screen().unwrap();
        let canvas = screen.canvas();
        let DragState::Dragging { target, .. } = canvas.state.drag() else {
            panic!("the card isn't held");
        };
        target.clone().expect("a gap is open")
    };
    assert_eq!(*target.column, *to.to_string());
    let held_back = cards(rig.app(), from);
    assert_eq!(held_back[0], moved, "nothing is committed before the drop");

    rig.rt.pointer_up(over.0, over.1 + 10.0);
    settle(&mut rig);
    let mut expected = after;
    expected.insert(target.index, moved);
    assert_eq!(cards(rig.app(), to), expected);
    assert!(!cards(rig.app(), from).contains(&moved));

    // The engine saves in the background; stopping it writes what is left.
    let Phase::Ready(session) = &mut rig.rt.state.phase else {
        panic!("no boards");
    };
    session.stop();
    drop(rig);
    let again = start();
    assert_eq!(cards(&again, to), expected);
}

#[test]
fn escape_puts_a_held_card_back() {
    let (mut rig, board) = trailhead();
    let from = column(rig.app(), board, ColumnRole::Todo);
    let before = cards(rig.app(), from);
    let grip = center(&rig, &before[0].to_string());
    carry(&mut rig, grip, (grip.0 + 320.0, grip.1));
    rig.key(Key::Escape, NONE);
    rig.rt.pointer_up(grip.0 + 320.0, grip.1);
    settle(&mut rig);
    assert_eq!(cards(rig.app(), from), before);
}

#[test]
fn a_card_moves_with_the_keyboard_alone() {
    let (mut rig, board) = trailhead();
    let from = column(rig.app(), board, ColumnRole::Todo);
    let to = column(rig.app(), board, ColumnRole::InProgress);
    let card = cards(rig.app(), from)[0];
    rig.click(&card.to_string());
    rig.run(Command::ClosePanel);
    rig.update(|_, tx| tx.focus("board", true));
    rig.key(Key::Text(" ".into()), NONE);
    rig.key(Key::Right, NONE);
    rig.key(Key::Text(" ".into()), NONE);
    settle(&mut rig);
    assert!(cards(rig.app(), to).contains(&card));
}

#[test]
fn a_header_dragged_past_the_next_column_changes_their_order() {
    let (mut rig, board) = trailhead();
    let names = |app: &AppState| -> Vec<String> {
        let view = app.view().unwrap();
        let columns = view.board(board).unwrap().columns.iter();
        columns.map(|c| c.name.clone()).collect()
    };
    let before = names(rig.app());
    let first = {
        let canvas = rig.app().board_screen().unwrap().canvas();
        canvas.state.columns()[0].id.clone()
    };
    let [x, y, ..] = {
        let canvas = rig.app().board_screen().unwrap().canvas();
        canvas.state.frames().column(&first).unwrap()
    };
    // Between the name and the buttons.
    let grip = (x + 150.0, y + 24.0);
    carry(&mut rig, grip, (grip.0 + 200.0, grip.1));
    settle(&mut rig);
    let next = {
        let canvas = rig.app().board_screen().unwrap().canvas();
        format!("column-{}", canvas.state.columns()[1].id)
    };
    let left = |rig: &Rig| {
        let elements = rig.rt.elements();
        let shown = elements.iter().find(|e| e.key.as_deref() == Some(&next));
        shown.unwrap().rect[0]
    };
    assert!((left(&rig) - x).abs() < 1.0, "the next one stepped aside");
    assert!(rig.rt.find("column-gap").is_some());

    // Escape puts it back.
    rig.key(Key::Escape, NONE);
    settle(&mut rig);
    assert!(left(&rig) > x + 200.0);
    assert!(rig.rt.find("column-gap").is_none());
    assert_eq!(names(rig.app()), before);
    rig.rt.pointer_up(grip.0 + 200.0, grip.1);

    carry(&mut rig, grip, (grip.0 + 200.0, grip.1));
    rig.rt.pointer_up(grip.0 + 200.0, grip.1);
    rig.rt.frame(1.0 / 60.0);
    assert!(names(rig.app()) != before, "moved before it has landed");
    settle(&mut rig);
    assert!(rig.rt.find("column-gap").is_none(), "it has landed");
    let after = names(rig.app());
    assert_ne!(before, after);
    let place = |name: &String| after.iter().position(|n| n == name);
    let shown: Vec<_> = before.iter().filter(|n| **n != "Triage").collect();
    assert!(place(shown[0]) > place(shown[1]), "{after:?}");
}

#[test]
fn a_click_opens_a_card_and_a_click_beside_the_columns_closes_it() {
    let (mut rig, board) = trailhead();
    let card = cards(rig.app(), column(rig.app(), board, ColumnRole::Todo))[0];
    rig.click(&card.to_string());
    assert_eq!(rig.app().card, Some(card));
    let [x, y, _, height] = {
        let canvas = rig.app().board_screen().unwrap().canvas();
        canvas.state.frames().board().unwrap()
    };
    // The strip under the columns.
    let at = (x + 40.0, y + height - 4.0);
    rig.rt.pointer_move(at.0, at.1);
    rig.rt.pointer_down(at.0, at.1);
    rig.rt.pointer_up(at.0, at.1);
    rig.frames();
    assert_eq!(rig.app().card, None);
}

#[test]
fn a_new_card_is_typed_into_the_to_do_column() {
    let (mut rig, board) = trailhead();
    let todo = column(rig.app(), board, ColumnRole::Todo);
    let before = cards(rig.app(), todo).len();
    rig.run(Command::NewCard);
    for letter in "Tea".chars() {
        rig.key(Key::Text(letter.to_string()), NONE);
    }
    rig.key(Key::Enter, NONE);
    let after = cards(rig.app(), todo);
    assert_eq!(after.len(), before + 1);
    let view = rig.app().view().unwrap();
    assert!(
        after
            .iter()
            .any(|id| view.card(*id).unwrap().title == "Tea")
    );
}

#[test]
fn a_pasted_pull_request_names_the_card_after_itself() {
    let (mut rig, board) = trailhead();
    let todo = column(rig.app(), board, ColumnRole::Todo);
    let link = "https://github.com/acme/shop/pull/12";
    rig.update(move |app, tx| app.add_card(todo, link, tx));
    let card = card_that(rig.app(), |c| c.notes == link);
    let view = rig.app().view().unwrap();
    assert_eq!(view.card(card).unwrap().title, "#12 acme/shop");
}

#[test]
fn the_search_narrows_the_board_and_showing_a_card_clears_it() {
    let (mut rig, board) = trailhead();
    rig.update(|_, tx| tx.focus("board-filter", false));
    for letter in "weather".chars() {
        rig.key(Key::Text(letter.to_string()), NONE);
    }
    let shown = |rig: &Rig| -> usize {
        let canvas = rig.app().board_screen().unwrap().canvas();
        canvas.state.columns().iter().map(|c| c.cards.len()).sum()
    };
    assert_eq!(shown(&rig), 1);
    let done = cards(rig.app(), column(rig.app(), board, ColumnRole::Done))[0];
    rig.update(move |app, tx| app.show_card(done, tx));
    assert!(shown(&rig) > 1);
    let filter = rig.app().board_screen().unwrap().filter(board);
    assert_eq!((filter.search.as_str(), filter.show_done), ("", true));
    assert_eq!(rig.app().card, Some(done));
}

/// The entries of a menu: what each does.
fn picks(menu: Option<menus::Menu>) -> Vec<Pick> {
    menu.unwrap().picks
}

#[test]
fn every_entry_of_a_cards_menu_does_something() {
    let (rig, _) = trailhead();
    let app = rig.app();
    let failed = card_that(app, |c| c.agent.is_some());
    let menu = picks(menus::card(app, failed));
    assert!(menu.iter().any(|p| matches!(p, Pick::MoveTo(_))));
    assert!(menu.iter().any(|p| matches!(p, Pick::MoveToBoard(_))));
    assert!(menu.iter().any(|p| matches!(p, Pick::HandsOff(true))));
    assert!(menu.iter().any(|p| matches!(p, Pick::AutoMove(_))));
    assert!(menu.iter().any(|p| matches!(p, Pick::Settle(_))));
    assert_eq!(menu.last(), Some(&Pick::Delete));
}

#[test]
fn a_cards_menu_changes_the_card_through_the_engine() {
    let (mut rig, board) = trailhead();
    let id = card_that(rig.app(), |c| c.agent.is_none());
    let done = column(rig.app(), board, ColumnRole::Done);
    let other = rig.board("Chores");
    let pick = |rig: &mut Rig, pick: Pick| {
        rig.update(move |app, tx| app.pick(Some(id), pick, tx));
        let view = rig.app().view().unwrap();
        view.card(id).cloned()
    };
    use clawban_domain::card::Priority;
    let urgent = pick(&mut rig, Pick::Priority(Priority::Urgent)).unwrap();
    assert_eq!(urgent.priority, Priority::Urgent);
    assert!(pick(&mut rig, Pick::HandsOff(true)).unwrap().hands_off);
    assert_eq!(pick(&mut rig, Pick::MoveTo(done)).unwrap().column_id, done);
    let moved = pick(&mut rig, Pick::MoveToBoard(other)).unwrap();
    assert_eq!(moved.board_id, other);
    assert_eq!(pick(&mut rig, Pick::Delete), None);
}

#[test]
fn a_right_click_opens_the_menu_of_what_is_under_it() {
    let (mut rig, board) = trailhead();
    let card = cards(rig.app(), column(rig.app(), board, ColumnRole::Todo))[0];
    let (x, y) = center(&rig, &card.to_string());
    rig.rt.pointer_move(x, y);
    rig.rt.secondary_down(x, y);
    rig.rt.secondary_up(x, y);
    rig.frames();
    let picks = picks(menus::card(rig.app(), card));
    let hands_off = picks.iter().position(|p| *p == Pick::HandsOff(true));
    rig.rt
        .resolve_popup(Some(&hands_off.unwrap().to_string()))
        .unwrap();
    rig.frames();
    let view = rig.app().view().unwrap();
    assert!(view.card(card).unwrap().hands_off);
}

#[test]
fn starting_and_settling_an_agent_in_the_demo_say_nothing_was_sent() {
    let (mut rig, _) = trailhead();
    let idle = card_that(rig.app(), |c| c.agent.is_none());
    rig.update(move |app, tx| app.pick(Some(idle), Pick::Start, tx));
    assert!(rig.says(DryRunNotice::TITLE));
    assert!(rig.app().agents().unwrap().starting.is_empty());

    let (mut rig, _) = trailhead();
    let done = card_that(rig.app(), |c| {
        c.agent.as_ref().is_some_and(|a| !a.status.is_active())
    });
    rig.update(move |app, tx| app.pick(Some(done), Pick::Settle(true), tx));
    assert!(rig.says(DryRunNotice::TITLE));
}

#[test]
fn a_columns_menu_moves_colours_and_folds_it() {
    let (mut rig, board) = trailhead();
    let todo = column(rig.app(), board, ColumnRole::Todo);
    let entries = picks(menus::column(rig.app(), todo));
    assert!(entries.contains(&Pick::Color(todo)));
    let fold = entries.iter().find(|p| matches!(p, Pick::Collapse(..)));
    let fold = fold.unwrap().clone();
    rig.update(move |app, tx| app.pick(None, fold, tx));
    let view = rig.app().view().unwrap();
    let is_folded = |id| {
        let columns = &view.board(board).unwrap().columns;
        columns.iter().find(|c| c.id == id).unwrap().collapsed
    };
    assert!(is_folded(todo));

    let progress = column(rig.app(), board, ColumnRole::InProgress);
    rig.click(&format!("{progress}-color"));
    let open = rig.app().board_screen().unwrap().popover;
    assert_eq!(open, Some(Popover::Color(progress)));
    rig.key(Key::Escape, NONE);
    assert_eq!(rig.app().board_screen().unwrap().popover, None);
}

#[test]
fn the_counts_open_their_cards_and_return_shows_one() {
    let (mut rig, _) = trailhead();
    rig.click("next-open");
    assert!(rig.says("Click a card to show it on the board"));
    rig.key(Key::Down, NONE);
    rig.key(Key::Enter, NONE);
    let app = rig.app();
    assert_eq!(app.board_screen().unwrap().popover, None);
    assert!(app.card.is_some());
}

#[test]
fn the_pull_requests_open_from_their_button() {
    let (mut rig, _) = trailhead();
    rig.click("board-prs");
    assert!(rig.says("Pull requests"));
    rig.click("tab-Merged");
    let open = rig.app().board_screen().unwrap().popover;
    let merged = clawban_domain::pr::list::PrFilter::Merged;
    assert_eq!(open, Some(Popover::Pulls(merged)));
}

#[test]
fn everything_on_the_board_is_reached_with_tab_and_has_a_name() {
    let (mut rig, _) = trailhead();
    let mut visited = Vec::new();
    for _ in 0..200 {
        rig.key(Key::Tab, NONE);
        let elements = rig.rt.elements();
        let Some(focused) = elements.iter().find(|e| e.focused) else {
            continue;
        };
        if visited.contains(&focused.path) {
            break;
        }
        visited.push(focused.path.clone());
    }
    let elements = rig.rt.elements();
    for control in elements.iter().filter(|e| e.focusable && !e.disabled) {
        let name = control.accessible_name.as_deref().unwrap_or_default();
        assert!(
            !name.is_empty(),
            "VoiceOver has no name for {}",
            control.path
        );
        assert!(
            visited.contains(&control.path),
            "Tab never reaches {}",
            control.path
        );
    }
}

#[test]
fn a_card_that_moves_on_its_own_is_carried_and_the_flight_ends() {
    let (mut rig, board) = trailhead();
    let card = cards(rig.app(), column(rig.app(), board, ColumnRole::Todo))[0];
    let to = column(rig.app(), board, ColumnRole::InProgress);
    rig.rt
        .update(move |app, tx| app.pick(Some(card), Pick::MoveTo(to), tx));
    rig.frames();
    let due = |rig: &Rig| {
        let canvas = rig.app().board_screen().unwrap().canvas();
        canvas.state.next_due()
    };
    assert!(due(&rig).is_some(), "the claw set off");
    for _ in 0..600 {
        rig.rt.frame(1.0 / 60.0);
        if due(&rig).is_none() {
            break;
        }
    }
    assert_eq!(due(&rig), None, "and came home");
    assert!(cards(rig.app(), to).contains(&card));
}

#[test]
fn nothing_is_on_show_once_another_app_is_in_front() {
    let (mut rig, board) = trailhead();
    let card = cards(rig.app(), column(rig.app(), board, ColumnRole::Todo))[0];
    rig.run(Command::OpenCard(card));
    let focus = |rig: &mut Rig, on| {
        rig.update(move |app, tx| {
            app::window_events(app, &WindowEvent::Focused(on), tx);
        });
    };
    focus(&mut rig, true);
    let shown = OnShow {
        board: Some(board),
        card: Some(card),
    };
    assert_eq!(rig.app().on_show(), shown);
    focus(&mut rig, false);
    assert_eq!(rig.app().on_show(), OnShow::default());
}

#[test]
fn the_minutes_rest_in_a_hidden_window_and_are_made_up_for_once() {
    let (mut rig, _) = trailhead();
    let is_due_in = |rig: &mut Rig, seconds: f64| {
        let mut is_due = false;
        rig.update(|app, tx| is_due = app.poll_board(tx.clock() + seconds, tx));
        is_due
    };
    assert!(is_due_in(&mut rig, 61.0));
    rig.update(|app, tx| app.show_window(false, tx));
    // Match a covered window's gap: advance the logical clock across an hour in 5-minute steps without ticking
    // headless spinners at 30 fps for 3,600 virtual seconds.
    for _ in 0..12 {
        rig.rt.frame_after_gap(300.0);
    }
    assert!(!is_due_in(&mut rig, 0.0));
    rig.update(|app, tx| app.show_window(true, tx));
    assert!(!is_due_in(&mut rig, 59.0), "showing did what was due");
    assert!(is_due_in(&mut rig, 61.0), "and the minutes go on");
}

#[test]
fn a_screen_that_times_nothing_costs_nothing() {
    let mut rig = Rig::new();
    rig.run(Command::ToggleBridge);
    for screen in &crate::screens::ALL {
        if screen.id == "board" {
            continue;
        }
        let mut is_changed = true;
        rig.update(|app, tx| is_changed = (screen.poll)(app, 1e9, tx));
        assert!(!is_changed, "{} asks for a frame", screen.id);
    }
}

/// Swift's cap of 30 cards had to grow for this; here the column scrolls to a card it hasn't built.
#[test]
fn showing_a_card_deep_in_a_long_column_scrolls_to_it() {
    let (mut rig, board) = trailhead();
    let todo = column(rig.app(), board, ColumnRole::Todo);
    fill(&rig, board, todo, 70);
    rig.frames();
    let deep = cards(rig.app(), todo)[54];
    assert!(rig.rt.find(&deep.to_string()).is_none(), "not built yet");
    rig.update(|app, tx| app.show_card(deep, tx));
    let (_, y) = center(&rig, &deep.to_string());
    assert!((130.0..790.0).contains(&y), "{y}");
}

/// The report for the pull request: `cargo test --release -p clawban-mac two_thousand -- --ignored --nocapture`.
#[test]
#[ignore = "measures time, which a busy machine spoils"]
fn a_drag_in_a_column_of_two_thousand_cards_keeps_its_frames_short() {
    use clawban_domain::time::{Clock, SystemClock};

    let (mut rig, board) = trailhead();
    let todo = column(rig.app(), board, ColumnRole::Todo);
    fill(&rig, board, todo, 2000);
    // Lays out the new cards, which is no part of the drag.
    rig.update(|_, _| {});
    let first = cards(rig.app(), todo)[0];
    let (x, y) = center(&rig, &first.to_string());
    rig.rt.pointer_move(x, y);
    rig.rt.pointer_down(x, y);
    let mut spent: Vec<f64> = Vec::new();
    for step in 0_u16..300 {
        // Down to the edge, where the column scrolls by itself, and up again.
        let part = f32::from(step % 150) / 150.0;
        rig.rt.pointer_move(x + 20.0, y + part * 560.0);
        let before = SystemClock.instant();
        rig.rt.frame(1.0 / 60.0);
        spent.push((SystemClock.instant() - before).as_secs_f64() * 1000.0);
    }
    let mut slow: Vec<_> = spent.iter().copied().enumerate().collect();
    slow.sort_by(|a, b| b.1.total_cmp(&a.1));
    println!("first frames: {:.2?}", &spent[..6]);
    println!("slowest frames: {:.2?}", &slow[..4]);
    spent.sort_by(f64::total_cmp);
    let (half, late) = (spent[150], spent[297]);
    println!(
        "2,000 cards: p50 {half:.2} ms, p99 {late:.2} ms, most {:.2} ms",
        spent[299]
    );
    let canvas = rig.app().board_screen().unwrap().canvas();
    assert!(matches!(canvas.state.drag(), DragState::Dragging { .. }));
    assert!(late < 8.0, "p99 {late:.2} ms");
}

/// The ring round a card is drawn, pulses, and goes.
fn is_pointed_at(rig: &mut Rig, card: CardId) {
    let spot = rig.app().pointed_card().unwrap();
    assert_eq!(spot.card, card);
    let ring = format!("pointed-{}", spot.at.unix_millis());
    for _ in 0..8 {
        assert!(rig.rt.find(&ring).is_some());
        rig.rt.frame(0.5);
    }
    rig.fakes().clock.advance(Span::seconds(6));
    rig.update(|_, _| {});
    assert!(rig.rt.find(&ring).is_none());
}

#[test]
fn a_card_that_is_jumped_to_has_a_ring() {
    let (mut rig, board) = trailhead();
    let card = cards(rig.app(), column(rig.app(), board, ColumnRole::Todo))[0];
    rig.update(|app, tx| app.jump_to(card, tx));
    is_pointed_at(&mut rig, card);
}

#[test]
fn a_card_the_bar_shows_has_a_ring() {
    let (mut rig, _) = trailhead();
    let card = card_that(rig.app(), |c| {
        c.agent.as_ref().is_some_and(CardAgent::needs_input)
    });
    let press = NextPress::Show(card.to_string().into());
    rig.update(|app, tx| events::next_pressed(app, press, tx));
    is_pointed_at(&mut rig, card);
}

#[test]
fn a_card_a_notification_is_about_has_a_ring() {
    let mut rig = Rig::new();
    let board = rig.board("Trailhead");
    let card = cards(rig.app(), column(rig.app(), board, ColumnRole::Todo))[0];
    let tap = Tap {
        title: "Agent finished".to_owned(),
        link: Some(DeepLink::Card(card)),
        card: None,
    };
    rig.run(Command::OpenBoard(rig.board("Chores")));
    rig.update(|app, tx| app.land(&tap, tx));
    assert_eq!(rig.app().selected, Some(board));
    is_pointed_at(&mut rig, card);
}

#[test]
fn another_board_starts_without_the_search() {
    let (mut rig, board) = trailhead();
    let other = rig.board("Chores");
    let narrowed = Filter {
        search: "foo".to_owned(),
        show_done: true,
    };
    let set = narrowed.clone();
    rig.update(move |app, _| app.board_screen_mut().unwrap().set_filter(board, &set));
    let filter = |board| rig.app().board_screen().unwrap().filter(board);
    assert_eq!(filter(board), narrowed);
    assert_eq!(filter(other), Filter::default());
}

/// Amber, orange and red mean "you're needed".
#[test]
fn no_kind_of_column_is_amber_or_red_by_itself() {
    let themes = ThemeDefinition::built_in().into_iter();
    let palettes = themes.flat_map(|theme| Appearance::ALL.map(|side| theme.palette(side)));
    for palette in palettes.chain([Palette::CLASSIC]) {
        let theme = Theme::new(palette, Tokens::MAC);
        for role in ColumnRole::ALL {
            let color = role_color(role, &theme);
            let name = &theme.p.name;
            assert!(
                ![theme.p.amber, theme.p.red].contains(&color),
                "{role:?} in {name}"
            );
        }
    }
}
