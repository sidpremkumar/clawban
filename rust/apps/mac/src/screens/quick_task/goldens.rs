//! Pictures of the new session sheet, with the demo's projects and models.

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
            area: "mac/quick_task",
            name,
            scene,
            size: WINDOW,
            tolerance: Tolerance::default(),
        },
    );
}

#[test]
fn a_prompt() {
    check("prompt", "quick_task/prompt");
}

#[test]
fn the_skills_a_slash_finds() {
    check("skills", "quick_task/skills");
}

#[test]
fn the_models() {
    check("models", "quick_task/models");
}

#[test]
fn a_similar_session() {
    check("duplicate", "quick_task/duplicate");
}

#[test]
fn a_ticket_to_link() {
    check("ticket", "quick_task/ticket");
}

#[test]
fn attached_files() {
    check("files", "quick_task/files");
}

#[test]
fn no_projects_in_t3() {
    check("no-projects", "quick_task/no-projects");
}

#[test]
fn without_t3() {
    check("no-t3", "quick_task/no-t3");
}

#[test]
fn projects_being_read() {
    check("loading", "quick_task/loading");
}

#[test]
fn a_rex_session() {
    check("rex", "quick_task/rex");
}
