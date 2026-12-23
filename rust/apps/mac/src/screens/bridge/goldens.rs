//! Pictures of the Bridge with the demo's boards.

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
            area: "mac/bridge",
            name,
            scene,
            size,
            tolerance: Tolerance::default(),
        },
    );
}

const WINDOW: (u32, u32) = (1280, 800);

#[test]
fn an_agents_request() {
    check("request", "bridge/request", WINDOW);
}

#[test]
fn a_missions_question() {
    check("question", "bridge/question", WINDOW);
}

#[test]
fn a_paused_mission() {
    check("continue", "bridge/continue", WINDOW);
}

#[test]
fn an_inbox_item() {
    check("inbox", "bridge/inbox", WINDOW);
}

#[test]
fn a_finished_card() {
    check("card", "bridge/card", WINDOW);
}

#[test]
fn a_failed_card() {
    check("failed", "bridge/failed", WINDOW);
}

#[test]
fn by_board() {
    check("by-board", "bridge/by-board", WINDOW);
}

#[test]
fn a_narrow_window() {
    check("narrow", "bridge", (900, 800));
}

#[test]
fn nothing_waits() {
    check("empty", "bridge/empty", WINDOW);
}

#[test]
fn an_agents_question_to_answer() {
    check("request-form", "bridge/request-form", WINDOW);
}

#[test]
fn an_agents_request_while_it_is_read() {
    check("request-reading", "bridge/request-reading", WINDOW);
}

#[test]
fn an_agents_request_that_is_gone() {
    check("request-gone", "bridge/request-gone", WINDOW);
}

#[test]
fn an_agents_request_that_cant_be_read() {
    check("request-failed", "bridge/request-failed", WINDOW);
}
