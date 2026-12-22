//! Pictures of the chat panel in each of its states, on the demo's boards.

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
            area: "mac/captain",
            name,
            scene,
            size: (1280, 800),
            tolerance: Tolerance::default(),
        },
    );
    drop(folder);
}

#[test]
fn a_conversation() {
    check("chat", "captain/chat");
}

#[test]
fn a_chat_loading() {
    check("loading", "captain/loading");
}

#[test]
fn a_chat_without_messages() {
    check("no-messages", "captain/no-messages");
}

#[test]
fn a_thread_that_is_gone() {
    check("missing", "captain/missing");
}

#[test]
fn a_chat_that_cant_be_loaded() {
    check("load-error", "captain/load-error");
}

#[test]
fn a_message_not_sent() {
    check("not-sent", "captain/not-sent");
}

#[test]
fn messages_in_the_queue() {
    check("queue", "captain/queue");
}

#[test]
fn a_mistake_with_a_way_out() {
    check("recovery", "captain/recovery");
}

#[test]
fn a_question() {
    check("question", "captain/question");
}

#[test]
fn an_approval() {
    check("approval", "captain/approval");
}

#[test]
fn a_secret() {
    check("secret", "captain/secret");
}

#[test]
fn a_question_set_aside() {
    check("set-aside", "captain/set-aside");
}

#[test]
fn an_agent_that_failed() {
    check("agent-failed", "captain/agent-failed");
}

#[test]
fn a_board_without_a_captain() {
    check("no-captain", "captain");
}
