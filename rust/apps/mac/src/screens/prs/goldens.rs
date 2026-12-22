//! Pictures of the list, with the demo's pull requests.

use clawban_kit::testing::{Golden, MONO_FAMILY, Tolerance, assert_golden};

use crate::app;
use crate::shell::state::Phase;
use crate::startup::Place;
use crate::testing::app_at;

const WINDOW: (u32, u32) = (1180, 620);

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
            area: "mac/prs",
            name,
            scene,
            size: WINDOW,
            tolerance: Tolerance::default(),
        },
    );
}

macro_rules! goldens {
    ($($test:ident: $name:literal => $scene:literal),+ $(,)?) => {
        $(#[test] fn $test() { check($name, $scene); })+
    };
}

goldens! {
    the_open_ones: "open" => "prs",
    all_of_them: "all" => "prs/all",
    which_to_review: "picker" => "prs/picker",
    one_under_the_pointer: "hover" => "prs/hover",
    a_repo_without_open_ones: "none-open" => "prs/none-open",
    a_search_without_a_match: "no-match" => "prs/no-match",
    being_read: "loading" => "prs/loading",
    without_gh: "no-gh" => "prs/no-gh",
    signed_out_of_gh: "signed-out" => "prs/signed-out",
    out_of_requests: "rate-limited" => "prs/rate-limited",
    offline: "offline" => "prs/offline",
    refused: "failed" => "prs/failed",
}
