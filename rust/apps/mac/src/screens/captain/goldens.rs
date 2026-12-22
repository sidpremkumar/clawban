//! Pictures of the chat panel in each of its states, on the demo's boards. Only the panel is in them, so they don't
//! change with the board beside it.

use clawban_kit::testing::{Golden, MONO_FAMILY, Tolerance, assert_golden};
use rune::{AppSpec, Cx, El, col};

use crate::app;
use crate::screens::at;
use crate::shell::state::{AppState, Phase};
use crate::startup::Place;
use crate::testing::app_at;

/// The screen that is on show in the panel, alone.
fn panel(app: &AppState, cx: &mut Cx<AppState>) -> El {
    let fill = app.theme().p.column.color();
    col()
        .w_full()
        .h_full()
        .fill(fill)
        .children(app.panel_route().map(|route| (at(route).view)(app, cx)))
}

/// How big a panel is, docked in a small window.
pub const DOCKED: (u32, u32) = (380, 756);

/// Compares the panel in `scene`, this big, with the golden `area/name`.
pub fn check_in(area: &str, name: &str, scene: &str, size: (u32, u32)) {
    let mut spec = app::spec("Clawban".to_owned());
    spec.view = panel;
    check_view(spec, area, name, scene, size);
}

/// The same for the whole window.
pub fn check_window(area: &str, name: &str, scene: &str, size: (u32, u32)) {
    check_view(app::spec("Clawban".to_owned()), area, name, scene, size);
}

fn check_view(mut spec: AppSpec<AppState>, area: &str, name: &str, scene: &str, size: (u32, u32)) {
    spec.families = ("Inter", MONO_FAMILY);
    let folder = tempfile::tempdir().unwrap();
    let place = Place::demo(folder.path()).unwrap();
    let phase = Phase::of(place.open());
    let state = app_at(place, phase);
    let app = app::shell(spec).init(move || state);
    assert_golden(
        app,
        &Golden {
            area,
            name,
            scene,
            size,
            tolerance: Tolerance::default(),
        },
    );
}

fn check(name: &str, scene: &str) {
    check_in("mac/captain", name, scene, DOCKED);
}

macro_rules! goldens {
    ($($name:ident => $file:literal, $scene:literal);+ $(;)?) => {
        $(#[test]
        fn $name() {
            check($file, $scene);
        })+
    };
}

goldens! {
    a_conversation => "chat", "captain/chat";
    a_chat_loading => "loading", "captain/loading";
    a_chat_without_messages => "no-messages", "captain/no-messages";
    a_thread_that_is_gone => "missing", "captain/missing";
    a_chat_that_cant_be_loaded => "load-error", "captain/load-error";
    a_message_not_sent => "not-sent", "captain/not-sent";
    messages_in_the_queue => "queue", "captain/queue";
    a_mistake_with_a_way_out => "recovery", "captain/recovery";
    a_question => "question", "captain/question";
    an_approval => "approval", "captain/approval";
    a_secret => "secret", "captain/secret";
    a_question_set_aside => "set-aside", "captain/set-aside";
    an_agent_that_failed => "agent-failed", "captain/agent-failed";
    a_board_without_a_captain => "no-captain", "captain";
}

// The gauge's panel is wider than the chat, so these have the window around it.
#[test]
fn a_nearly_full_conversation() {
    check_window("mac/captain", "pressure", "captain/pressure", (1000, 420));
}

#[test]
fn a_nearly_full_conversation_with_its_digest() {
    let (name, scene) = ("pressure-ready", "captain/pressure-ready");
    check_window("mac/captain", name, scene, (1000, 420));
}

#[test]
fn the_card_over_a_pull_requests_link() {
    let size = (1280, 800);
    check_window("mac/captain", "pull-card", "captain/pull-card", size);
}
