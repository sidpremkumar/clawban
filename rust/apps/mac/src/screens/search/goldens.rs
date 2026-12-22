//! Pictures of the search on the demo's boards.

use clawban_kit::testing::{Golden, MONO_FAMILY, Tolerance, assert_golden};

use crate::app;
use crate::shell::state::Phase;
use crate::startup::Place;
use crate::testing::app_at;

/// The sheet with a strip of the board around it.
const WINDOW: (u32, u32) = (900, 620);

fn check(name: &str, scene: &str) {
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
            area: "mac/search",
            name,
            scene,
            size: WINDOW,
            tolerance: Tolerance::default(),
        },
    );
}

#[test]
fn agents_and_what_else_matches() {
    check("results", "search/results");
}

#[test]
fn a_pull_requests_number() {
    check("number", "search/number");
}

#[test]
fn nothing_found() {
    check("nothing", "search/nothing");
}

#[test]
fn no_agents_yet() {
    check("no-agents", "search/no-agents");
}
