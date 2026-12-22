//! Pictures of the workspace, with the demo's pull requests.

use clawban_kit::testing::{Golden, MONO_FAMILY, Tolerance, assert_golden};

use crate::app;
use crate::shell::state::Phase;
use crate::startup::Place;
use crate::testing::app_at;

const WINDOW: (u32, u32) = (1280, 800);
/// Room for the user's own buttons in the bar.
const WIDE: (u32, u32) = (1680, 800);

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
            area: "mac/pr_review",
            name,
            scene,
            size,
            tolerance: Tolerance::default(),
        },
    );
}

macro_rules! goldens {
    ($($test:ident: $name:literal => $scene:literal in $size:ident),+ $(,)?) => {
        $(#[test] fn $test() { check($name, $scene, $size); })+
    };
}

goldens! {
    one_on_show: "open" => "pr_review/open" in WINDOW,
    its_checks: "checks" => "pr_review/checks" in WINDOW,
    its_files: "files" => "pr_review/files" in WINDOW,
    its_files_beside_the_chat: "files-and-chat" => "pr_review/files-and-chat" in WINDOW,
    a_comment_on_lines: "line-comment" => "pr_review/line-comment" in WINDOW,
    ending_a_review: "form" => "pr_review/form" in WINDOW,
    own_buttons_in_a_menu: "actions" => "pr_review/actions" in WINDOW,
    own_buttons_in_the_bar: "actions-wide" => "pr_review/actions" in WIDE,
    the_chat: "chat" => "pr_review/chat" in WINDOW,
    a_merge_to_confirm: "merge" => "pr_review/merge" in WINDOW,
    adding_one: "add" => "pr_review/add" in WINDOW,
    its_settings: "settings" => "pr_review/settings" in WINDOW,
    being_read: "reading" => "pr_review/reading" in WINDOW,
    an_empty_queue: "none" => "pr_review/none" in WINDOW,
    offline: "offline" => "pr_review/offline" in WINDOW,
    one_that_cant_be_read: "pull-failed" => "pr_review/pull-failed" in WINDOW,
    files_that_cant_be_read: "files-failed" => "pr_review/files-failed" in WINDOW,
    a_diff_too_large: "too-large" => "pr_review/too-large" in WINDOW,
    an_action_that_failed: "action-failed" => "pr_review/action-failed" in WINDOW,
}
