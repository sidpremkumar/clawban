//! The app as a finger meets it, and a picture of each screen.

use clawban_kit::testing::{Golden, MONO_FAMILY, Tolerance, assert_golden, use_golden_fonts};
use rune::{Env, Key, KeyEvent, Runtime};

use crate::app::{App, SIZE, build};
use crate::state::model::Column;
use crate::state::nav::{Place, Thread};
use crate::state::store::Chat;

const KEYBOARD: f32 = 336.0;
const FRAME: f64 = 1.0 / 60.0;

fn phone() -> Runtime<App> {
    posed(SIZE, |_| {})
}

fn sized(size: (f32, f32)) -> Runtime<App> {
    posed(size, |_| {})
}

/// The app as `pose` leaves it before it is first drawn.
fn posed(size: (f32, f32), pose: impl Fn(&mut App)) -> Runtime<App> {
    use_golden_fonts();
    let mut app = App::new(None);
    pose(&mut app);
    let mut rt = build(app, MONO_FAMILY).headless_runtime(size, Env::new(true, 3.0));
    rt.set_safe_area([59.0, 0.0, 34.0, 0.0]);
    settle(&mut rt);
    rt
}

/// Long enough for whatever moves to have stopped.
fn settle(rt: &mut Runtime<App>) {
    for _ in 0..45 {
        rt.frame(FRAME);
    }
}

fn tap(rt: &mut Runtime<App>, key: &str) {
    let (x, y) = rt.find(key).unwrap_or_else(|| panic!("no {key}"));
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    settle(rt);
}

fn shows(rt: &Runtime<App>, text: &str) -> bool {
    rt.accessibility_json().to_string().contains(text)
}

fn type_into(rt: &mut Runtime<App>, key: &str, text: &str) {
    tap(rt, key);
    rt.key(KeyEvent::from(Key::Text(text.into())));
    settle(rt);
}

#[test]
fn the_app_opens_at_the_captain() {
    let rt = phone();
    assert!(shows(&rt, "Switch board, current board Clawban"));
    assert!(rt.find("captain-composer").is_some());
    assert!(rt.find("canvas-pane").is_none(), "one pane on a phone");
}

#[test]
fn a_wide_window_has_the_canvas_beside_the_captain() {
    let rt = sized((956.0, 440.0));
    assert!(rt.find("captain-composer").is_some());
    assert!(rt.find("canvas-pane").is_some());
    let rt = sized((599.0, 900.0));
    assert!(rt.find("canvas-pane").is_none());
    let rt = sized((600.0, 900.0));
    assert!(rt.find("canvas-pane").is_some());
}

#[test]
fn a_mission_chip_opens_its_chat_and_the_plan_unfolds() {
    let mut rt = phone();
    tap(&mut rt, "thread-chat-review-gate");
    assert_eq!(rt.state.nav.thread, Thread::Mission("review-gate".into()));
    tap(&mut rt, "plan-toggle");
    assert!(rt.find("stage-CLW-201").is_some());
}

/// What VoiceOver reads first of each message in the open chat: who it is from, or your own words.
fn first_words(rt: &Runtime<App>) -> Vec<String> {
    fn log(node: &serde_json::Value) -> Option<&serde_json::Value> {
        if node["role"] == "log" {
            return Some(node);
        }
        node["children"].as_array()?.iter().find_map(log)
    }
    fn first(node: &serde_json::Value) -> Option<&str> {
        let own = node["name"].as_str();
        own.or_else(|| node["children"].as_array()?.iter().find_map(first))
    }
    let tree = rt.accessibility_json().to_string();
    let tree = serde_json::from_str(&tree).expect("json");
    let rows = log(&tree).expect("a chat")["children"].as_array();
    let rows = rows.expect("messages").iter();
    rows.map(|row| first(row).unwrap_or_default().to_owned())
        .collect()
}

#[test]
fn a_message_is_headed_by_who_it_is_from() {
    let mut rt = phone();
    let captain = ["Captain"; 4];
    assert_eq!(first_words(&rt)[0], "Where are we?");
    assert_eq!(first_words(&rt)[1..], captain);

    tap(&mut rt, "thread-chat-review-gate");
    assert_eq!(first_words(&rt), ["Mission mate"]);
    type_into(&mut rt, "captain-composer", "Ship it");
    tap(&mut rt, "captain-composer-send");
    let chat = Chat::Mission("review-gate".into());
    while rt.state.store.messages(&chat).len() < 3 {
        settle(&mut rt);
    }
    settle(&mut rt);
    let said = ["Mission mate", "Ship it", "Mission mate"];
    assert_eq!(first_words(&rt), said);

    tap(&mut rt, "thread-chat");
    assert_eq!(first_words(&rt)[1..], captain);
}

#[test]
fn text_follows_dynamic_type() {
    let mut rt = phone();
    let (_, before) = rt.find("threads").expect("the threads");
    rt.set_system_text_scale(2.0);
    settle(&mut rt);
    let (_, after) = rt.find("threads").expect("the threads");
    assert!(after > before, "a larger header moves what is under it");
}

/// The app at a text size, with where an element is: x, y, width and height.
fn scaled(size: (f32, f32), scale: f32, pose: impl Fn(&mut App)) -> Runtime<App> {
    let mut rt = posed(size, pose);
    rt.set_system_text_scale(scale);
    settle(&mut rt);
    rt
}

fn rect(rt: &Runtime<App>, key: &str) -> [f32; 4] {
    let mut found = rt.elements().into_iter();
    let element = found.find(|e| e.key.as_deref() == Some(key));
    element.unwrap_or_else(|| panic!("no {key}")).rect
}

const NARROW: (f32, f32) = (375.0, 667.0);

/// On the narrowest phone, at the largest text.
#[test]
fn nothing_is_cut_off_at_the_largest_text() {
    let rt = scaled(NARROW, 3.0, App::open_switcher);
    let name = rect(&rt, "board-name-clawban");
    assert!(name[2] > 200.0, "the name has {} points", name[2]);
    let rt = scaled(NARROW, 3.0, |app| app.open_card("CLW-212"));
    for key in ["pr-lines-170", "card-mission-stage"] {
        let [x, _, width, _] = rect(&rt, key);
        assert!(x + width <= NARROW.0, "{key} ends at {}", x + width);
    }
}

#[test]
fn two_buttons_go_one_under_the_other_where_they_dont_fit() {
    let stacked = |size, scale| {
        let rt = scaled(size, scale, |_| {});
        let approve = rect(&rt, "chat-4-waiting-CLW-208-approve");
        let look = rect(&rt, "chat-4-waiting-CLW-208-look");
        look[1] >= approve[1] + approve[3]
    };
    assert!(!stacked(NARROW, 1.0));
    assert!(stacked(NARROW, 3.0));
    // Beside the canvas, the chat has 290 of these 600 points.
    let two_panes = (600.0, 852.0);
    assert!(!stacked(two_panes, 1.0));
    assert!(stacked(two_panes, 1.1));
}

#[test]
fn an_unfolded_plan_stays_inside_its_pane_at_every_text_size() {
    for (size, pane) in [(NARROW, 375.0), ((600.0, 852.0), 290.0)] {
        for scale in [1.0, 1.1, 1.3, 1.8, 3.0] {
            let rt = scaled(size, scale, |app| {
                app.open_thread(Thread::Mission("review-gate".into()));
                app.plan_open = true;
            });
            let plan = "plan-review-gate";
            let words: Vec<_> = rt
                .elements()
                .into_iter()
                .filter(|e| e.path.contains(plan) && e.text.is_some())
                .collect();
            assert!(words.len() > 10, "only {} texts in the plan", words.len());
            for e in words {
                let end = e.rect[0] + e.rect[2];
                let text = e.text.unwrap_or_default();
                assert!(
                    end <= pane - 16.0 + 0.5,
                    "{text:?} ends at {end} of {pane}, at {scale}"
                );
            }
        }
    }
}

/// A phone on its side is so low that half of it for the plan is too much.
#[test]
fn an_unfolded_plan_in_landscape_leaves_the_chat_and_the_message_box() {
    for (size, sides, bottom) in [((874.0, 402.0), 62.0, 20.0), ((667.0, 375.0), 0.0, 0.0)] {
        for scale in [1.0, 1.3, 3.0] {
            let mut rt = posed(size, |app| {
                app.open_thread(Thread::Mission("review-gate".into()));
                app.plan_open = true;
            });
            rt.set_safe_area([0.0, sides, bottom, sides]);
            rt.set_system_text_scale(scale);
            settle(&mut rt);
            let [_, y, _, height] = rect(&rt, "captain-composer-send");
            let (end, floor) = (y + height, size.1 - bottom);
            assert!(end <= floor, "the box ends at {end} of {floor}, at {scale}");
            let chat = rect(&rt, "chat-review-gate")[3];
            assert!(chat >= 44.0, "the chat has {chat} points, at {scale}");
            let plan = rect(&rt, "plan-scroll")[3];
            assert!(plan >= 44.0, "the plan has {plan} points, at {scale}");
        }
    }
}

#[test]
fn a_message_is_typed_over_the_keyboard_and_sent() {
    let mut rt = phone();
    let (_, resting) = rt.find("captain-composer").expect("the field");
    assert!(resting > SIZE.1 - KEYBOARD, "the keyboard would cover it");
    type_into(&mut rt, "captain-composer", "Ship it");
    rt.set_keyboard_inset(KEYBOARD);
    settle(&mut rt);
    let (_, raised) = rt.find("captain-composer").expect("the field");
    assert!(raised < SIZE.1 - KEYBOARD, "the field is at {raised}");
    tap(&mut rt, "captain-composer-send");
    let chat = Chat::Board("clawban".into());
    let messages = rt.state.store.messages(&chat);
    let last = messages.last().expect("a message");
    assert_eq!((last.from_user, last.text.as_str()), (true, "Ship it"));
    assert_eq!(rt.state.drafts.captain.text, "");
    let sent = messages.len();
    // The reply takes a second.
    settle(&mut rt);
    settle(&mut rt);
    assert_eq!(rt.state.store.messages(&chat).len(), sent + 1);
}

#[test]
fn in_landscape_the_keyboard_covers_nothing_of_what_you_type() {
    const LOW: f32 = 207.0;
    let size = (874.0, 402.0);
    let mut rt = posed(size, |app| {
        app.open_thread(Thread::Mission("review-gate".into()));
    });
    rt.set_safe_area([0.0, 62.0, 20.0, 62.0]);
    settle(&mut rt);
    assert!(rt.find("switch-board").is_some());
    tap(&mut rt, "captain-composer");
    rt.set_keyboard_inset(LOW);
    settle(&mut rt);
    let (_, middle) = rt.find("captain-composer").expect("the field");
    assert!(middle + 22.0 <= size.1 - LOW, "the field is at {middle}");
    rt.key(KeyEvent::from(Key::Text("Ship it".into())));
    settle(&mut rt);
    assert_eq!(rt.state.drafts.captain.text, "Ship it");
    rt.set_keyboard_inset(0.0);
    settle(&mut rt);
    assert!(rt.find("switch-board").is_some(), "the header is back");
}

#[test]
fn a_board_nobody_has_written_on_says_so_until_you_write() {
    let mut rt = posed(SIZE, |app| app.switch_board("rex"));
    assert!(shows(&rt, "No messages yet"));
    type_into(&mut rt, "captain-composer", "Where are we?");
    tap(&mut rt, "captain-composer-send");
    assert!(shows(&rt, "Where are we?"));
    assert!(!shows(&rt, "No messages yet"));
}

#[test]
fn a_question_is_answered_from_the_inbox() {
    let mut rt = posed(SIZE, |app| app.go(Place::Inbox));
    let key = "inbox-waiting-CLW-212";
    let asked = rt.state.store.inbox().len();
    // It may be under the fold.
    for _ in 0..10 {
        let inside = |at: Option<(f32, f32)>| at.is_some_and(|(_, y)| y < SIZE.1 - 60.0);
        if inside(rt.find(&format!("{key}-answer-0"))) {
            break;
        }
        rt.wheel(200.0, 500.0, -120.0);
        settle(&mut rt);
    }
    tap(&mut rt, &format!("{key}-answer-0"));
    assert_eq!(rt.state.store.inbox().len(), asked - 1);
    assert!(rt.find(key).is_none());
}

#[test]
fn a_card_opens_over_the_board_and_back_closes_it() {
    let mut rt = posed(SIZE, |app| {
        app.go(Place::Board);
        app.open_card("CLW-208");
    });
    assert!(shows(&rt, "Want changes? Tell the agent below."));
    tap(&mut rt, "bar-approve");
    assert_eq!(
        rt.state.store.card("CLW-208").map(|card| card.column),
        Some(Column::Done)
    );
    tap(&mut rt, "back");
    assert_eq!(rt.state.nav.place, Place::Board);
    assert_eq!(rt.state.nav.card, None);
}

#[test]
fn a_tap_opens_a_card_of_the_board_and_a_swipe_does_not() {
    let mut rt = posed(SIZE, |app| app.go(Place::Board));
    let (x, y) = (120.0, 260.0);
    rt.touch(1, rune::TouchPhase::Started, x, y, 0.0);
    for step in 1..=10 {
        let up = f32::from(u8::try_from(step).unwrap_or_default()) * 12.0;
        let at = f64::from(step) * FRAME;
        rt.touch(1, rune::TouchPhase::Moved, x, y - up, at);
        rt.frame(FRAME);
    }
    rt.touch(1, rune::TouchPhase::Ended, x, y - 120.0, 0.2);
    settle(&mut rt);
    assert_eq!(rt.state.nav.card, None);
    rt.touch(2, rune::TouchPhase::Started, x, y, 2.0);
    rt.frame(FRAME);
    rt.touch(2, rune::TouchPhase::Ended, x, y, 2.05);
    settle(&mut rt);
    assert!(rt.state.nav.card.is_some());
}

#[test]
fn a_board_is_found_by_name_and_picked() {
    let mut rt = phone();
    tap(&mut rt, "switch-board");
    type_into(&mut rt, "board-search", "rex");
    assert!(rt.find("board-personal").is_none());
    tap(&mut rt, "board-rex");
    assert_eq!(rt.state.store.board().id, "rex");
    assert!(!rt.state.switcher.is_open());
}

#[test]
fn a_search_that_finds_no_board_says_so() {
    let mut rt = phone();
    tap(&mut rt, "switch-board");
    assert!(!shows(&rt, "No boards found"));
    type_into(&mut rt, "board-search", "zzz");
    assert!(shows(&rt, "No boards found"));
}

#[test]
fn a_failed_canvas_says_so_and_can_be_tried_again() {
    let rt = posed(SIZE, |app| {
        let host = |_: &rune::NativeView, _: &str, _| Err("There is no web view.".to_owned());
        *app = App::new(Some(std::rc::Rc::new(host)));
        app.nav.canvas = true;
    });
    assert!(shows(&rt, "Couldn't load the canvas"));
    assert!(shows(&rt, "There is no web view."));
    assert!(rt.find("canvas-retry").is_some());
}

/// Everything you can press or type in says what it is.
#[test]
fn every_control_has_a_label() {
    for (name, pose) in crate::shots::SCENES {
        let rt = posed(SIZE, pose);
        let tree = rt.accessibility_json();
        let bare = unlabelled(&serde_json::from_str(&tree.to_string()).expect("json"));
        assert!(bare.is_empty(), "{name}: {bare:?}");
    }
}

fn unlabelled(node: &serde_json::Value) -> Vec<String> {
    const CONTROLS: [&str; 5] = ["button", "textbox", "textfield", "textinput", "checkbox"];
    let mut found = Vec::new();
    match node {
        serde_json::Value::Object(fields) => {
            let field = |name: &str| fields.get(name).and_then(|v| v.as_str()).unwrap_or("");
            let role = field("role").to_lowercase();
            if CONTROLS.contains(&role.as_str())
                && field("label").is_empty()
                && field("name").is_empty()
            {
                found.push(node.to_string().chars().take(200).collect());
            }
            found.extend(fields.values().flat_map(unlabelled));
        }
        serde_json::Value::Array(items) => found.extend(items.iter().flat_map(unlabelled)),
        _ => {}
    }
    found
}

fn check(name: &str, scene: &str, size: (u32, u32)) {
    assert_golden(
        build(App::new(None), MONO_FAMILY),
        &Golden {
            area: "ios",
            name,
            scene,
            size,
            tolerance: Tolerance::default(),
        },
    );
}

const PHONE: (u32, u32) = (393, 852);
/// The least width with two panes.
const WIDE: (u32, u32) = (600, 852);

#[test]
fn the_captain_matches_its_goldens() {
    check("home", "home", PHONE);
    check("home-empty", "home-empty", PHONE);
    check("home-wide", "home", WIDE);
    check("home-landscape", "home", (956, 440));
    check("mission", "mission", PHONE);
    check("mission-folded", "mission-folded", PHONE);
    check("mission-wide", "mission", WIDE);
    check("mission-landscape", "mission", (956, 440));
}

#[test]
fn the_inbox_matches_its_goldens() {
    check("inbox", "inbox", PHONE);
    check("inbox-wide", "inbox", WIDE);
    check("inbox-empty", "inbox-empty", PHONE);
}

#[test]
fn the_board_matches_its_goldens() {
    check("board", "board", PHONE);
    check("board-wide", "board", WIDE);
    check("board-lifted", "board-lifted", PHONE);
    check("board-empty-column", "board-empty-column", WIDE);
    check("board-no-cards", "board-no-cards", PHONE);
}

#[test]
fn a_card_matches_its_goldens() {
    check("card-question", "card-question", PHONE);
    check("card-question-wide", "card-question", WIDE);
    check("card-review", "card-review", PHONE);
    check("card-quiet", "card-quiet", PHONE);
}

#[test]
fn the_canvas_matches_its_goldens() {
    check("canvas-loading", "canvas-loading", PHONE);
    check("canvas-failed", "canvas-failed", PHONE);
    check("canvas-failed-wide", "canvas-failed", WIDE);
}

#[test]
fn the_sheets_match_their_goldens() {
    check("switcher", "switcher", PHONE);
    check("switcher-none", "switcher-none", PHONE);
    check("switcher-wide", "switcher", WIDE);
    check("settings", "settings", PHONE);
    check("settings-wide", "settings", WIDE);
}

#[test]
fn the_rail_matches_its_goldens() {
    check("rail", "rail", (744, 402));
    check("rail-card", "rail-card", (744, 402));
}
