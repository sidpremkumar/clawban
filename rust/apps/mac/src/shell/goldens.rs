//! Pictures of the shell: the demo's boards, and its three states without boards.

use clawban_kit::testing::{Golden, MONO_FAMILY, Tolerance, assert_golden};

use crate::app;
use crate::shell::state::{AppState, Phase};
use crate::startup::Place;
use crate::testing::app_at;

fn demo() -> (AppState, tempfile::TempDir) {
    let folder = tempfile::tempdir().unwrap();
    let place = Place::demo(folder.path()).unwrap();
    let phase = Phase::of(place.open());
    (app_at(place, phase), folder)
}

fn check(name: &str, scene: &str) {
    let mut spec = app::spec("Clawban".to_owned());
    spec.families = ("Inter", MONO_FAMILY);
    let (state, folder) = demo();
    let app = app::shell(spec).init(move || state);
    assert_golden(
        app,
        &Golden {
            area: "mac/shell",
            name,
            scene,
            size: (1280, 800),
            tolerance: Tolerance::default(),
        },
    );
    drop(folder);
}

#[test]
fn the_demo_boards() {
    check("demo", "shell");
}

#[test]
fn projects_to_make_a_board_for() {
    check("suggested", "sidebar/suggested");
}

#[test]
fn the_services_of_a_mac_that_isnt_the_demos() {
    check("integrations", "sidebar/integrations");
}

#[test]
fn rex_offered_on_a_mac_without_t3() {
    check("rex-offer", "sidebar/rex-offer");
}

#[test]
fn no_boards() {
    check("no-boards", "first-launch");
}

#[test]
fn an_import_running() {
    check("importing", "importing");
}

#[test]
fn a_store_that_cant_be_opened() {
    check("store-error", "store-error");
}

#[test]
fn the_swift_apps_boards_taken_over() {
    check("took-over", "took-over");
}

#[test]
fn t3_code_has_to_be_opened() {
    check("t3-closed", "t3-closed");
}
