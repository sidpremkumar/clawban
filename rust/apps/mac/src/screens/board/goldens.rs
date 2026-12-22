//! Pictures of the board in each of its states.

use clawban_kit::testing::{Golden, MONO_FAMILY, Tolerance, assert_golden};

use crate::app;
use crate::shell::state::Phase;
use crate::startup::Place;
use crate::testing::app_at;

fn check(scene: &str) {
    let mut spec = app::spec("Clawban".to_owned());
    spec.families = ("Inter", MONO_FAMILY);
    let folder = tempfile::tempdir().unwrap();
    let place = Place::demo(folder.path()).unwrap();
    let phase = Phase::of(place.open());
    let state = app_at(place, phase);
    let app = app::shell(spec).init(move || state);
    assert_golden(
        app,
        &Golden {
            area: "mac/board",
            name: scene.trim_start_matches("board/"),
            scene,
            size: (1280, 800),
            tolerance: Tolerance::default(),
        },
    );
}

macro_rules! goldens {
    ($($name:ident => $scene:literal),+ $(,)?) => {
        $(#[test]
        fn $name() {
            check($scene);
        })+
    };
}

goldens! {
    a_board_with_agents => "board/busy",
    a_card_held_over_another_column => "board/dragging",
    a_column_held_past_the_next => "board/moving-column",
    an_empty_column => "board/empty-column",
    a_board_still_loading => "board/loading",
    a_board_linear_isnt_connected_for => "board/not-connected",
    a_board_that_failed_to_sync => "board/sync-failed",
    a_card_whose_thread_is_missing => "board/missing-thread",
    an_agent_being_started => "board/starting",
    the_pull_requests => "board/prs",
    the_pull_requests_without_gh => "board/no-gh",
    the_pull_requests_with_gh_signed_out => "board/gh-signed-out",
    no_pull_requests => "board/no-prs",
    the_open_cards => "board/cards",
    no_working_cards => "board/no-cards",
    a_columns_color => "board/color",
}
