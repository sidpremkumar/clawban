use std::sync::atomic::Ordering;

use clawban_domain::bridge::{Item, ItemKind, resolved_selection};
use clawban_domain::coordinator::{Captain, Minion};
use clawban_domain::inbox::InboxItem;
use clawban_engine::command::{BoardCommand, CoordinatorCommand};
use clawban_engine::outbound::{Act, Answer};
use clawban_engine::ports::fakes::HeldBack;
use clawban_engine::query::scans;
use clawban_kit::ui::DryRunNotice;
use rune::{Env, Key, KeyEvent, Mods, PhysicalInput};

use super::act::{NOT_RUNNING, Reply, Sent};
use super::forms::{ParsedOption, field_key, main_key, parse_option};
use super::outside;
use super::queue::{item_key, row_key, title, what};
use super::state::display_order;
use super::{ROOT, uses_two_panes};
use crate::app;
use crate::screens::card::hands::{Written, live_rig};
use crate::shell::command::Command;
use crate::shell::route::Route;
use crate::shell::state::{AppState, Phase};
use crate::startup::{Place, PortsFor};
use crate::testing::{Rig, app_at};

pub const NONE: Mods = Mods {
    shift: false,
    cmd: false,
    alt: false,
    ctrl: false,
    logo: false,
};
pub const CMD: Mods = Mods { cmd: true, ..NONE };

/// Tabs through the window, and checks that everything with a role to press gets the focus and has a name.
pub fn tab_reaches_everything(rig: &mut Rig) -> Vec<String> {
    let mut visited: Vec<String> = Vec::new();
    // Links to the same address share a key, so only the path says that Tab is back at the start.
    let mut paths = std::collections::HashSet::new();
    for _ in 0..200 {
        rig.key(Key::Tab, NONE);
        let elements = rig.rt.elements();
        let Some(focused) = elements.iter().find(|e| e.focused) else {
            continue;
        };
        let key = focused.key.clone().unwrap_or_else(|| focused.path.clone());
        if !paths.insert(focused.path.clone()) {
            break;
        }
        visited.push(key);
    }
    for control in rig.rt.elements() {
        if !control.focusable || control.disabled {
            continue;
        }
        let key = control.key.as_ref().unwrap_or(&control.path);
        let name = control.accessible_name.as_deref().unwrap_or_default();
        assert!(!name.is_empty(), "VoiceOver has no name for {key}");
        // One row of a list takes the focus; the arrow keys go to the others.
        let is_row = ["option", "radio", "tab"].contains(&control.role);
        assert!(
            is_row || visited.contains(key),
            "Tab never reaches {key}: {visited:?}"
        );
    }
    visited
}

/// A press with ⌘ held.
pub fn command_click(rig: &mut Rig, key: &str) {
    rig.rt.physical_input(PhysicalInput::Modifiers(CMD));
    rig.click(key);
    rig.rt.physical_input(PhysicalInput::Modifiers(NONE));
}

/// Waits until what left the window has faded.
pub fn settle(rig: &mut Rig) {
    for _ in 0..30 {
        rig.rt.frame(1.0 / 60.0);
    }
}

/// Whether something in the window has these words, on show or not.
pub fn has(rig: &Rig, words: &str) -> bool {
    let elements = rig.rt.elements();
    elements.iter().any(|e| {
        let said = [&e.text, &e.label, &e.accessible_name];
        said.iter()
            .any(|s| s.as_deref().is_some_and(|s| s.contains(words)))
    })
}

fn open() -> Rig {
    let mut rig = Rig::new();
    rig.run(Command::ToggleBridge);
    rig
}

fn picked(rig: &Rig) -> Item {
    let items = rig.app().bridge_items().to_vec();
    rig.app().picked(&items).unwrap().clone()
}

fn pick(rig: &mut Rig, is_it: fn(&ItemKind) -> bool) -> Item {
    let items = rig.app().bridge_items().to_vec();
    let item = items.into_iter().find(|item| is_it(&item.kind)).unwrap();
    rig.click(&row_key(&item.id()));
    item
}

pub fn focus(rig: &Rig) -> String {
    let elements = rig.rt.elements();
    let focused = elements.iter().find(|e| e.focused);
    focused.and_then(|e| e.key.clone()).unwrap_or_default()
}

fn is_question(kind: &ItemKind) -> bool {
    matches!(kind, ItemKind::MissionQuestion { .. })
}

fn is_inbox(kind: &ItemKind) -> bool {
    matches!(kind, ItemKind::Inbox(_))
}

pub fn type_text(rig: &mut Rig, text: &str) {
    rig.key(Key::Text(text.into()), NONE);
}

/// The same four, in the same order, as `Bridge.ordered` gives for the demo store in Swift: requests, a mission's
/// question and the inbox in the order of their tier, then what is to look at.
#[test]
fn the_demos_items_are_listed_by_how_pressing_they_are() {
    let rig = open();
    let items = rig.app().bridge_items().to_vec();
    let listed: Vec<_> = items
        .iter()
        .map(|item| (title(item), what(rig.app(), item)))
        .collect();
    let listed: Vec<_> = listed
        .iter()
        .map(|(title, what)| (title.as_str(), what.as_str()))
        .collect();
    assert_eq!(
        listed,
        [
            (
                "TRL-14 Ask before deleting a trip",
                "Needs a secret from you"
            ),
            (
                "Two devices edit the same trail: which edit wins?",
                "D2 · Offline mode"
            ),
            ("Loop paused: TRL-15 — Loop paused · 3x CI", "Action"),
            ("TRL-8 Save trails to a wishlist", "Agent failed"),
        ]
    );
}

#[test]
fn it_has_two_panes_from_720_points() {
    for width in [1000.0, 720.0] {
        assert!(uses_two_panes(width), "{width}");
    }
    for width in [719.5, 660.0, 400.0] {
        assert!(!uses_two_panes(width), "{width}");
    }
}

#[test]
fn it_lays_out_wide_and_narrow() {
    for width in [1280.0, 900.0] {
        let folder = tempfile::tempdir().unwrap();
        let place = Place::demo(folder.path()).unwrap();
        let phase = Phase::of(place.open());
        let state = app_at(place, phase);
        let mut rt = app::shell(app::spec("Clawban".to_owned()))
            .init(move || state)
            .headless_runtime((width, 640.0), Env::new(true, 1.0));
        rt.update(|app: &mut AppState, _| app.show_route(Route::Bridge));
        for _ in 0..4 {
            rt.frame(1.0 / 60.0);
        }
        let elements = rt.elements();
        let root = elements.iter().find(|e| e.key.as_deref() == Some(ROOT));
        let [_, _, wide, tall] = root.unwrap().rect;
        assert!(wide > 0.0 && tall > 0.0);
        // The list says which keys to use only where there is a list.
        let has_list = elements.iter().any(|e| e.role == "listbox");
        assert_eq!(has_list, width > 1000.0);
    }
}

#[test]
fn it_is_ordered_by_priority_or_by_board() {
    let rig = open();
    let items = rig.app().bridge_items().to_vec();
    let ids = |items: &[Item]| items.iter().map(Item::id).collect::<Vec<_>>();
    assert_eq!(ids(&display_order(items.clone(), false)), ids(&items));

    let mut two = items.clone();
    two[1].board_id = rig.board("Chores");
    two[1].board_name = "Chores".to_owned();
    let by_board: Vec<_> = display_order(two, true)
        .into_iter()
        .map(|item| item.board_name)
        .collect();
    let mut grouped = by_board.clone();
    grouped.sort_by_key(|name| by_board.iter().position(|b| b == name));
    assert_eq!(by_board, grouped, "a board's items stand together");
}

#[test]
fn the_selection_starts_at_the_first_and_goes_on_when_that_is_answered() {
    let rig = open();
    let items = rig.app().bridge_items().to_vec();
    let ids: Vec<_> = items.iter().map(Item::id).collect();
    let without = |at: usize| {
        let mut left = items.clone();
        left.remove(at);
        left
    };
    assert_eq!(picked(&rig).id(), ids[0]);
    assert_eq!(resolved_selection(None, &[], &[]), None);
    assert_eq!(resolved_selection(Some(&ids[0]), &ids, &[]), None);
    let after = |at: usize| resolved_selection(Some(&ids[at]), &ids, &without(at)).unwrap();
    assert_eq!(after(1), ids[2], "the next one");
    assert_eq!(after(0), ids[1]);
    assert_eq!(after(3), ids[2], "the last one's neighbour");
}

#[test]
fn the_arrows_move_and_return_goes_to_the_form() {
    let mut rig = open();
    let ids: Vec<_> = rig.app().bridge_items().iter().map(Item::id).collect();
    assert_eq!(focus(&rig), row_key(&ids[0]), "the list has the keyboard");
    rig.key(Key::Enter, NONE);
    assert_eq!(focus(&rig), main_key(&ids[0]));

    rig.click(&row_key(&ids[0]));
    rig.key(Key::Down, NONE);
    assert_eq!(picked(&rig).id(), ids[1]);
    assert_eq!(focus(&rig), row_key(&ids[1]));
    rig.key(Key::Enter, NONE);
    assert_eq!(focus(&rig), field_key(&ids[1]));
    rig.key(Key::Escape, NONE);
    assert_eq!(focus(&rig), row_key(&ids[1]), "Esc goes back to the list");
    rig.key(Key::Up, NONE);
    rig.key(Key::Up, NONE);
    assert_eq!(picked(&rig).id(), ids[0], "it stops at the first");
}

#[test]
fn a_decision_is_answered_with_the_keyboard() {
    let mut rig = open();
    let item = pick(&mut rig, is_question);
    let ItemKind::MissionQuestion {
        mission_id, ask, ..
    } = item.kind
    else {
        unreachable!()
    };
    rig.key(Key::Enter, NONE);
    type_text(&mut rig, "Ask which copy to keep");
    rig.key(Key::Enter, CMD);

    let view = rig.app().view().unwrap();
    let (_, mission) = view.mission(mission_id).unwrap();
    assert!(!mission.questions.iter().any(|q| q.id == ask.id));
    let decided = mission.decisions.last().unwrap();
    assert!(format!("{decided:?}").contains("Ask which copy to keep"));
    assert!(has(&rig, DryRunNotice::TITLE), "its captain wasn't told");
    let items = rig.app().bridge_items().to_vec();
    assert_eq!(items.len(), 3);
    assert_eq!(picked(&rig).id(), items[1].id(), "on to the next");
}

/// The engine tells the mission's captain by itself, so nothing is said to be held back or missing.
#[test]
fn a_decision_in_a_live_app_warns_of_nothing() {
    let (mut rig, _written) = live_rig();
    rig.run(Command::ToggleBridge);
    let item = pick(&mut rig, is_question);
    rig.key(Key::Enter, NONE);
    type_text(&mut rig, "Ask which copy to keep");
    rig.key(Key::Enter, CMD);
    let items = rig.app().bridge_items().to_vec();
    assert!(items.iter().all(|other| other.id() != item.id()));
    assert!(!has(&rig, DryRunNotice::TITLE));
    assert!(!has(&rig, "can't tell the mission"));
}

#[test]
fn an_option_answers_a_decision() {
    let mut rig = open();
    let item = pick(&mut rig, is_question);
    rig.click(&format!("option-0-{}", super::queue::item_key(&item.id())));
    assert_eq!(rig.app().bridge_items().len(), 3);
}

/// A crew on Trailhead, which has none in the demo.
fn seat_a_crew(rig: &mut Rig) {
    let (board, now) = (rig.board("Trailhead"), rig.app().now());
    let minion = Box::new(Minion::new("minion-thread", now));
    let captain = Box::new(Captain::new("captain-thread", now));
    let engine = rig.app().engine().unwrap();
    engine
        .apply(CoordinatorCommand::SetMinion(board, Some(minion)))
        .unwrap();
    engine
        .apply(CoordinatorCommand::SetCaptain(board, Some(captain)))
        .unwrap();
}

fn raised(rig: &Rig) -> InboxItem {
    let items = rig.app().bridge_items().to_vec();
    let kinds = items.into_iter().map(|item| item.kind);
    let mut raised = kinds.filter_map(|kind| match kind {
        ItemKind::Inbox(item) => Some(item),
        _ => None,
    });
    raised.next().unwrap()
}

/// What the minion has to hear before an item is settled leaves the item open when nothing can be sent.
#[test]
fn an_answer_for_the_minion_is_a_dry_run() {
    for reply in [
        Reply::Answer("Yes".to_owned()),
        Reply::Dismiss,
        Reply::Discuss,
    ] {
        let mut rig = open();
        seat_a_crew(&mut rig);
        let (board, item) = (rig.board("Trailhead"), raised(&rig));
        rig.update(|app, tx| app.reply_to(board, &item, reply.clone(), tx));
        assert!(has(&rig, DryRunNotice::TITLE), "{reply:?}");
        assert_eq!(raised(&rig), item, "{reply:?}: it still waits");
    }
}

/// The same with the services running: the gate is asked, and holds the message back.
#[test]
fn an_answer_for_the_minion_goes_through_the_gate() {
    let mut rig = outside::rig();
    rig.run(Command::ToggleBridge);
    seat_a_crew(&mut rig);
    let (board, item) = (rig.board("Trailhead"), raised(&rig));
    let answer = Reply::Answer("Yes,\n do it".to_owned());
    rig.update(|app, tx| app.reply_to(board, &item, answer, tx));
    let said = format!("[User] Re: {} — Yes, do it", item.summary);
    let sent = outside::withheld(&rig).into_iter().any(|act| {
        matches!(act, Act::Send { thread, message }
            if thread.as_str() == "minion-thread" && message == said)
    });
    assert!(sent, "{:?}", outside::withheld(&rig));
    assert!(has(&rig, DryRunNotice::TITLE));
    assert_eq!(raised(&rig), item, "it still waits");
}

/// The captain hears what the minion asked, and until it did the item isn't the captain's.
#[test]
fn discussing_goes_through_the_gate() {
    let mut rig = outside::rig();
    rig.run(Command::ToggleBridge);
    seat_a_crew(&mut rig);
    let (board, item) = (rig.board("Trailhead"), raised(&rig));
    rig.update(|app, tx| app.reply_to(board, &item, Reply::Discuss, tx));
    let start = format!("[Inbox] {}", item.summary);
    let sent = outside::withheld(&rig).into_iter().any(|act| {
        matches!(act, Act::Send { thread, message }
            if thread.as_str() == "captain-thread" && message.starts_with(&start))
    });
    assert!(sent, "{:?}", outside::withheld(&rig));
    assert!(has(&rig, DryRunNotice::TITLE));
    assert_eq!(raised(&rig), item);
}

/// With nobody to tell, the answer is only written down.
#[test]
fn without_a_minion_an_answer_settles_the_item() {
    let mut rig = open();
    pick(&mut rig, is_inbox);
    rig.key(Key::Enter, NONE);
    type_text(&mut rig, "Reset it");
    rig.key(Key::Enter, NONE);
    assert!(!rig.app().bridge_items().iter().any(|i| is_inbox(&i.kind)));
    assert!(!has(&rig, DryRunNotice::TITLE));
}

/// What the crew's threads were told, once the sends that were held back have gone.
fn told(rig: &mut Rig, held: &HeldBack, written: &Written, thread: &str) -> usize {
    held.catch_up();
    rig.frames();
    let told = written.told.lock().unwrap();
    told.iter().filter(|(to, _)| to.as_str() == thread).count()
}

/// Whether a control that is there can't be pressed.
pub fn is_off(rig: &Rig, key: &str) -> bool {
    let elements = rig.rt.elements();
    let found = elements.iter().find(|e| e.key.as_deref() == Some(key));
    found
        .unwrap_or_else(|| panic!("{key} isn't built"))
        .disabled
}

/// While an answer is on its way neither its button nor the keys send it again. When it failed they work as before.
#[test]
fn nothing_about_an_inbox_item_is_sent_twice() {
    let ways = [
        ("send", "minion-thread"),
        ("dismiss", "minion-thread"),
        ("discuss", "captain-thread"),
    ];
    for (press, hears) in ways {
        let (mut rig, written) = live_rig();
        rig.run(Command::ToggleBridge);
        seat_a_crew(&mut rig);
        let item = pick(&mut rig, is_inbox);
        rig.key(Key::Enter, NONE);
        type_text(&mut rig, "Reset it");
        let keys =
            ["send", "dismiss", "discuss"].map(|key| format!("{key}-{}", item_key(&item.id())));
        let button = format!("{press}-{}", item_key(&item.id()));

        let held = rig.hold_back();
        for (tries, is_heard) in [(1, false), (2, true)] {
            written.is_heard.store(is_heard, Ordering::SeqCst);
            assert!(!is_off(&rig, &button), "{press}: try {tries}");
            rig.click(&button);
            for key in &keys {
                assert!(is_off(&rig, key), "{key} while {press} is on its way");
            }
            rig.click(&button);
            rig.key(Key::Enter, CMD);
            rig.update(|app, tx| app.submit_picked(tx));
            assert_eq!(told(&mut rig, &held, &written, hears), tries, "{press}");
        }
        let all = written.told.lock().unwrap().len();
        assert_eq!(all, 2, "{press}: nobody else was told");
        let items = rig.app().bridge_items().to_vec();
        assert!(items.iter().all(|each| each.id() != item.id()), "{press}");
    }
}

/// The same from the keyboard alone.
#[test]
fn an_answer_sent_with_the_keyboard_goes_once() {
    let (mut rig, written) = live_rig();
    rig.run(Command::ToggleBridge);
    seat_a_crew(&mut rig);
    pick(&mut rig, is_inbox);
    rig.key(Key::Enter, NONE);
    type_text(&mut rig, "Reset it");
    let held = rig.hold_back();
    rig.key(Key::Enter, CMD);
    rig.key(Key::Enter, CMD);
    rig.key(Key::Enter, NONE);
    assert_eq!(told(&mut rig, &held, &written, "minion-thread"), 1);
}

#[test]
fn what_is_typed_stays_when_it_wasnt_sent() {
    let mut rig = open();
    seat_a_crew(&mut rig);
    let item = pick(&mut rig, is_inbox);
    rig.key(Key::Enter, NONE);
    type_text(&mut rig, "Reset it");
    rig.key(Key::Enter, NONE);
    assert!(has(&rig, DryRunNotice::TITLE));
    let answer = rig.app().answer_to(&item.id()).unwrap();
    assert_eq!(answer.typed.text, "Reset it");
}

#[test]
fn an_agents_answer_is_a_dry_run() {
    let mut rig = Rig::new();
    let scene = |name: &str| {
        let scene = super::scenes::ALL.iter().find(|(each, _)| *each == name);
        scene.unwrap().1
    };
    rig.update(|app, _| scene("bridge/request-form")(app));
    assert!(has(&rig, "Which map style should the offline tiles use?"));
    let visited = tab_reaches_everything(&mut rig);
    assert!(!visited.is_empty());
    // The first option, then the form's own button.
    let find = |rig: &Rig, name: &str| {
        let elements = rig.rt.elements();
        let found = elements
            .iter()
            .find(|e| e.accessible_name.as_deref() == Some(name));
        let [x, y, w, h] = found.unwrap_or_else(|| panic!("no {name}")).rect;
        (x + w / 2.0, y + h / 2.0)
    };
    let press = |rig: &mut Rig, name: &str| {
        let (x, y) = find(rig, name);
        rig.rt.pointer_move(x, y);
        rig.rt.pointer_down(x, y);
        rig.rt.pointer_up(x, y);
        rig.frames();
    };
    let option = rig
        .rt
        .elements()
        .iter()
        .filter_map(|e| e.accessible_name.clone())
        .find(|name| name.starts_with("Outdoors"))
        .unwrap();
    press(&mut rig, &option);
    press(&mut rig, "Send answer");
    assert!(has(&rig, DryRunNotice::TITLE));
    assert!(has(&rig, "Your answer was not sent."));
}

#[test]
fn going_to_a_board_or_a_card_leaves_the_bridge() {
    let mut rig = open();
    let item = pick(&mut rig, |kind| matches!(kind, ItemKind::Card { .. }));
    let key = super::queue::item_key(&item.id());
    rig.click(&format!("bridge-board-{key}"));
    assert_eq!(rig.app().main_route(), Some(Route::Board));

    rig.run(Command::ToggleBridge);
    rig.click(&row_key(&item.id()));
    rig.click(&format!("open-card-{key}"));
    assert_eq!(rig.app().panel_route(), Some(Route::Card));
}

#[test]
fn back_returns_to_the_bridge() {
    let mut rig = open();
    let item = picked(&rig);
    let key = super::queue::item_key(&item.id());
    rig.click(&format!("bridge-board-{key}"));
    assert_eq!(rig.app().main_route(), Some(Route::Board));
    rig.run(Command::Back);
    assert_eq!(rig.app().main_route(), Some(Route::Bridge));
    assert_eq!(picked(&rig).id(), item.id());
    rig.run(Command::Back);
    assert_eq!(rig.app().main_route(), Some(Route::Board));
    rig.run(Command::Forward);
    assert_eq!(rig.app().main_route(), Some(Route::Bridge));
}

#[test]
fn tab_reaches_every_control_of_every_kind_of_item() {
    for (name, scene) in super::scenes::ALL {
        let mut rig = Rig::new();
        rig.update(|app, _| scene(app));
        let visited = tab_reaches_everything(&mut rig);
        assert!(!visited.is_empty(), "{name}");
    }
}

#[test]
fn an_option_is_taken_apart() {
    let option = |title: &str, detail: Option<&str>, is_recommended| ParsedOption {
        title: title.to_owned(),
        detail: detail.map(str::to_owned),
        is_recommended,
    };
    assert_eq!(
        parse_option("Ask on conflict (Recommended)"),
        option("Ask on conflict", None, true)
    );
    assert_eq!(
        parse_option(" Last wins — short "),
        option("Last wins — short", None, false),
        "a short one stays whole"
    );
    assert_eq!(
        parse_option(
            "Ask on conflict: save both copies and prompt the user on next open [recommended]."
        ),
        option(
            "Ask on conflict",
            Some("save both copies and prompt the user on next open"),
            true
        )
    );
}

#[test]
fn a_key_event_is_taken_once() {
    // ⌘⏎ on a row submits it, and the window's own handler doesn't do it again.
    let mut rig = open();
    pick(&mut rig, |kind| matches!(kind, ItemKind::Card { .. }));
    rig.rt.key(KeyEvent {
        key: Key::Enter,
        mods: CMD,
    });
    rig.frames();
    assert_ne!(rig.app().main_route(), Some(Route::Bridge));
}

#[test]
fn a_typed_reply_is_kept_while_its_item_is_open_and_forgotten_once_it_is_not() {
    use clawban_domain::bridge::{ItemId, ItemKey};
    use clawban_domain::ids::InboxItemId;
    use clawban_domain::inbox::InboxKind;
    use clawban_domain::inbox::messages::Responder;
    use clawban_engine::command::InboxCommand;

    let mut rig = Rig::new();
    let view = rig.app().view().unwrap();
    let boards = view.boards();
    let board = boards.iter().find(|b| b.captain.is_some()).unwrap().id;
    // The Bridge doesn't list what only tells something; the inbox does, with the same form.
    let told = InboxItem::new(
        InboxItemId::new("ib-0000f1"),
        InboxKind::Fyi,
        "The build is green",
        "",
        rig.app().now(),
    );
    let item = told.id.clone();
    let key = ItemKey::Inbox(item.clone());
    let id = ItemId {
        board_id: board,
        key,
    };
    rig.update(|app, tx| {
        let item = Box::new(told);
        app.apply(InboxCommand::Add { board, item }, tx);
        app.typed_mut(&id).typed.text = "Thanks".to_owned();
        app.settle_bridge();
    });
    let typed = |rig: &Rig| rig.app().answer_to(&id).map(|a| a.typed.text.clone());
    assert_eq!(typed(&rig).as_deref(), Some("Thanks"));
    rig.update(|app, tx| {
        let by = Responder::User;
        app.apply(InboxCommand::Dismiss { board, item, by }, tx);
        app.settle_bridge();
    });
    assert_eq!(typed(&rig), None);
}

#[test]
fn an_agents_open_form_goes_once_it_asks_nothing_any_more() {
    let mut rig = Rig::new();
    let view = rig.app().view().unwrap();
    let cards = view.cards_with_agents();
    let waiting: Vec<_> = cards
        .filter_map(clawban_domain::bridge::WaitingAgent::of)
        .collect();
    let (thread, card) = (waiting[0].thread_id.clone(), waiting[0].card_id);
    drop(view);
    rig.update(|app, tx| {
        app.toggle_requests(&thread, tx);
        app.settle_bridge();
    });
    let is_open = |rig: &Rig| rig.app().bridge().unwrap().requests.contains_key(&thread);
    assert!(is_open(&rig));
    rig.update(|app, tx| {
        app.apply(clawban_engine::command::CardCommand::Delete(card), tx);
        app.settle_bridge();
    });
    assert!(!is_open(&rig));
}

/// What comes of sending the captain a message once the services were stopped.
fn sent_after_the_stop(place: impl FnOnce(&mut Place)) -> Sent<()> {
    let mut rig = outside::rig();
    let Phase::Ready(session) = &mut rig.rt.state.phase else {
        panic!("no boards");
    };
    session.stop();
    place(&mut rig.rt.state.place);
    let (heard, came) = std::sync::mpsc::channel();
    rig.update(|app, tx| {
        assert!(!app.is_live());
        app.reach_outside(
            |_| -> Result<Answer<()>, String> { panic!("there is no one to ask") },
            move |_, came, _| heard.send(came).unwrap(),
            tx,
        );
    });
    came.try_recv().unwrap()
}

#[test]
fn a_stopped_app_says_that_nothing_was_sent() {
    let came = sent_after_the_stop(|place| {
        place.ports = PortsFor::ThisMac;
        place.live = true;
    });
    assert_eq!(came, Sent::Failed(NOT_RUNNING.to_owned()));
}

#[test]
fn the_demo_has_no_one_to_stop() {
    assert_eq!(sent_after_the_stop(|_| {}), Sent::DryRun);
}

#[test]
fn a_redraw_or_an_arrow_key_orders_nothing_again() {
    let mut rig = Rig::new();
    rig.run(Command::Show(Route::Bridge));
    settle(&mut rig);
    let made = |rig: &Rig| rig.app().bridge().unwrap().count();
    let was = (scans::so_far().workspace, made(&rig));
    rig.redraw();
    rig.rt.key(KeyEvent {
        key: Key::Down,
        mods: NONE,
    });
    rig.redraw();
    let now = (scans::so_far().workspace, made(&rig));
    assert_eq!(now, was);

    let shown = rig.app().bridge_items().to_vec();
    let is_card = |item: &&Item| matches!(item.kind, ItemKind::Card { .. });
    let board = shown.iter().find(is_card).unwrap().board_id;
    rig.update(|app, tx| {
        let rename = BoardCommand::Rename(board, "Airship".to_owned());
        app.apply(rename, tx).unwrap();
    });
    let named = rig.app().bridge_items();
    let of = named.iter().filter(|item| item.board_id == board);
    assert!(of.clone().count() > 0);
    assert!(of.clone().all(|item| item.board_name == "Airship"));
}
