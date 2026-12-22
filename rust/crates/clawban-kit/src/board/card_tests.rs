//! Cards drawn in an app without a window: their height, their buttons and what a screen reader finds.

use std::cell::RefCell;
use std::collections::HashMap;

use rune::{Cx, El, Env, Key, KeyEvent, Mods, Runtime, col};

use super::*;
use crate::testing::cards;
use crate::theme::{Palette, Theme};
use crate::tokens::{Platform, Tokens, Zoom};

struct TestApp {
    theme: Theme,
    width: f32,
    cards: Vec<(&'static str, CardFace)>,
    pressed: Vec<(String, CardPress)>,
    /// Where each card's content was laid out, as the view last read it.
    laid_out: RefCell<HashMap<&'static str, [f32; 4]>>,
}

fn view(app: &TestApp, cx: &mut Cx<TestApp>) -> El {
    for (name, _) in &app.cards {
        if let Some(rect) = cx.layout(&format!("{name}-content")) {
            app.laid_out.borrow_mut().insert(name, rect);
        }
    }
    col()
        .items_start()
        .children(app.cards.iter().map(|(name, face)| {
            CardView::new(&(*name).into(), face)
                .on_press(|app: &mut TestApp, id, press, _| {
                    app.pressed.push((id.to_string(), press));
                })
                .build(&app.theme, app.width)
        }))
}

fn rig(tokens: Tokens, width: f32) -> Runtime<TestApp> {
    let app = TestApp {
        theme: Theme::new(Palette::CLASSIC, tokens),
        width,
        cards: cards(),
        pressed: Vec::new(),
        laid_out: RefCell::default(),
    };
    let mut rt = Runtime::new(app, view, (900.0, 6000.0), Env::new(true, 1.0));
    rt.frame(0.0);
    rt.frame(0.1);
    rt
}

/// Rune ends text it cuts off at a whole device pixel, and a card can cut off a title and the agent's words. A line
/// that was miscounted would be ten points out or more.
const ROUNDING: f32 = 1.0;

/// `CardLayoutTests.testCardViewFitsColumnWidthAcrossStatesAndManyPRs`, and the height the board trusts.
#[test]
fn a_cards_height_is_what_card_height_says() {
    let mut wrong = Vec::new();
    for platform in [Platform::Mac, Platform::IPhone] {
        for zoom in [0.7, 1.0, 1.3, 1.8] {
            let tokens = Tokens {
                platform,
                zoom: Zoom::new(zoom),
            };
            for width in [card_width(tokens), 200.0, 361.0] {
                let rt = rig(tokens, width);
                for (name, face) in cards() {
                    let [_, _, drawn_width, drawn] = rt.state.laid_out.borrow()[name];
                    let said = card_height(&face, width, tokens);
                    if (drawn - said).abs() > ROUNDING {
                        wrong.push(format!(
                            "{name} at {width}, {platform:?} {zoom}: drawn {drawn}, said {said}"
                        ));
                    }
                    assert!(drawn_width <= width + 0.01, "{name} is too wide");
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_card_stays_compact_with_five_hundred_pull_requests() {
    for (name, face) in cards() {
        let height = card_height(&face, card_width(Tokens::MAC), Tokens::MAC);
        assert!((30.0..210.0).contains(&height), "{name}: {height}");
    }
}

#[test]
fn its_buttons_are_pressed_by_pointer_and_keyboard() {
    let mut rt = rig(Tokens::MAC, card_width(Tokens::MAC));
    let press = |rt: &mut Runtime<TestApp>, key: &str| {
        let (x, y) = rt.find(key).unwrap_or_else(|| panic!("{key} isn't built"));
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.1);
    };
    press(&mut rt, "backlog-start");
    press(&mut rt, "waiting-answer");
    press(&mut rt, "review-prs");
    press(&mut rt, "review-chat");
    press(&mut rt, "stuck-parent");
    press(&mut rt, "backlog-edit");
    let pressed: Vec<_> = std::mem::take(&mut rt.state.pressed);
    let expected = [
        ("backlog", CardPress::Start),
        ("waiting", CardPress::Answer),
        ("review", CardPress::PullRequests),
        ("review", CardPress::Chat),
        ("stuck", CardPress::Parent),
        ("backlog", CardPress::EditTitle),
    ];
    assert_eq!(pressed, expected.map(|(id, press)| (id.to_owned(), press)));

    // Tab stops at every one of them, and Return presses the one it is on.
    for _ in 0..60 {
        for key in [Key::Tab, Key::Enter] {
            rt.key(KeyEvent {
                key,
                mods: Mods::default(),
            });
            rt.frame(0.1);
        }
    }
    for (id, press) in expected {
        let hit = |(card, what): &(String, CardPress)| card == id && *what == press;
        assert!(rt.state.pressed.iter().any(hit), "{id} {press:?}");
    }
}

#[test]
fn a_screen_reader_finds_every_control() {
    let tree = rig(Tokens::MAC, 276.0).accessibility_json().to_string();
    for label in [
        "Start",
        "Answer",
        "Review #31",
        "500 PRs merged",
        "Open the agent's chat here",
        "Open in T3",
        "Change status",
        "Edit title",
        "Open ENG-412 in Linear",
    ] {
        assert!(tree.contains(label), "{label} is missing");
    }
}
