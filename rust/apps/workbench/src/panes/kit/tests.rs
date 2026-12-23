use clawban_kit::testing::{Golden, Tolerance, assert_golden};

use crate::pane::alone;

fn check(name: &str, size: (u32, u32)) {
    assert_golden(
        alone("kit"),
        &Golden {
            area: "kit",
            name,
            scene: &format!("kit/{name}"),
            size,
            tolerance: Tolerance::default(),
        },
    );
}

#[test]
fn the_primitives_match_their_goldens() {
    check("primitives", (1040, 840));
    check("primitives-iris", (1040, 840));
    check("primitives-light", (1040, 840));
    check("primitives-iphone", (1040, 1100));
    check("popover", (1040, 840));
    check("popover-iphone", (1040, 1100));
}

#[test]
fn the_board_matches_its_goldens() {
    check("board", (1240, 800));
    check("board-iris", (1240, 800));
    check("board-light", (1240, 800));
}

#[test]
fn a_carried_card_matches_its_goldens() {
    check("board-drag", (1240, 800));
    check("board-flight", (1240, 800));
    check("board-narrow", (720, 800));
}

#[test]
fn the_states_match_their_goldens() {
    check("states", (760, 660));
    check("states-iris", (760, 660));
}

#[test]
fn the_chat_matches_its_goldens() {
    check("chat", (1400, 1240));
    check("chat-iris", (1400, 1240));
    check("chat-light", (1400, 1240));
}
