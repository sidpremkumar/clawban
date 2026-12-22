//! Pictures of the card panel in each of its states.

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
            area: "mac/card",
            name: scene.trim_start_matches("card/"),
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
    an_agent_at_work => "card/running",
    an_agent_that_waits_for_an_answer => "card/waiting",
    an_agent_that_finished_without_a_pull_request => "card/finished",
    a_stuck_agent => "card/stuck",
    an_agent_that_failed => "card/failed",
    a_pane_that_is_gone => "card/missing-pane",
    a_thread_that_is_gone => "card/missing-thread",
    a_pane_that_would_not_settle => "card/settle-refused",
    a_card_to_start_an_agent_on => "card/start",
    an_agent_being_started => "card/starting",
    a_card_without_a_repo => "card/no-repo",
    the_calendar => "card/calendar",
    the_notes => "card/notes",
    many_pull_requests => "card/prs",
    no_pull_request_that_matches => "card/no-match",
    the_pull_requests_without_gh => "card/no-gh",
    the_pull_requests_with_gh_signed_out => "card/gh-signed-out",
}
