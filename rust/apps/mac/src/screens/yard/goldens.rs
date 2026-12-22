//! Pictures of the yard with the demo's boards.

use clawban_kit::testing::{Golden, MONO_FAMILY, Tolerance, assert_golden};

use crate::app;
use crate::shell::state::Phase;
use crate::startup::Place;
use crate::testing::app_at;

fn check(name: &str, scene: &str, size: (u32, u32)) {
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
            area: "mac/yard",
            name,
            scene,
            size,
            tolerance: Tolerance::default(),
        },
    );
}

const WINDOW: (u32, u32) = (1280, 800);

#[test]
fn the_boards_chat_and_canvas() {
    check("board", "yard/board", WINDOW);
}

#[test]
fn no_canvas_yet() {
    check("no-canvas", "yard/no-canvas", WINDOW);
}

#[test]
fn a_mission() {
    check("mission", "yard/mission", WINDOW);
}

#[test]
fn the_crew() {
    check("crew", "yard/crew", WINDOW);
}

#[test]
fn an_empty_yard() {
    check("empty", "yard/empty", WINDOW);
}
