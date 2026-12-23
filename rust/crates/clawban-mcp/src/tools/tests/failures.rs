//! What a server or another program says when it fails stands between the marks too, in a refusal as in a warning.
//! What Clawban says itself doesn't, since it tells the agent what to do.

use std::collections::VecDeque;
use std::sync::Arc;

use clawban_domain::agent_runtime::{RuntimeError, RuntimeKind};
use clawban_domain::ids::BoardId;
use clawban_engine::for_mcp::{
    CliError, GrafanaError, LinearError, OAuthError, RexError, ServerError, WsError,
};
use clawban_engine::outbound::ThreadError;
use clawban_engine::ports::PortError;
use clawban_engine::ports::fakes::{
    FakeCanvasRenderer, FakeGrafana, FakeLookups, Fakes, Quiet, SampleLinear,
};

use super::outside::{sly, split};
use super::*;
use crate::testing::{in_rex, pane, thread};
use crate::tools::words::Voice;

const CAPTAIN: From<'_> = From::T3("mate-1");

fn lookups() -> FakeLookups {
    let refused = LinearError::Refused(sly("trouble"));
    let mut linear = SampleLinear::sample();
    linear.error = Some(refused);
    let query = GrafanaError::Query(sly("trouble"));
    FakeLookups {
        linear: Some(Arc::new(linear)),
        grafana: Some(FakeGrafana {
            sources: vec![],
            answers: vec![("up".to_owned(), Err(query))],
        }),
        ..FakeLookups::sample()
    }
}

/// A board whose crew is in T3, beside a Linear, a Grafana and runtimes that refuse.
fn world() -> (Rig, BoardId) {
    let lookups = lookups();
    let quiet = Quiet {
        silence: RuntimeError::Failed(sly("trouble")),
        linear: lookups.linear.clone(),
        ..Quiet::default()
    };
    let rig = Rig::live_beside(quiet, lookups);
    let board = rig.board("Trailhead");
    rig.captain(board, thread("mate-1"));
    rig.minion(board, thread("minion-1"));
    (rig, board)
}

fn fail(rig: &Rig) {
    rig.hands.fail(RuntimeError::Failed(sly("trouble")));
}

/// A card at work in T3, whose thread doesn't take what is done to it next.
fn send(deliver: &str, failure: Option<ServerError>) -> String {
    let (rig, board) = world();
    let card = rig.card(board, "Build it", "");
    rig.agent(card, |_| {});
    let failure = failure.map(ThreadError::T3);
    *rig.hands.thread_failures.lock().unwrap() = VecDeque::from_iter(failure);
    if deliver == "queue" {
        fail(&rig);
    }
    let args = json!({"card": "Build it", "message": "Hi", "deliver": deliver});
    rig.call(CAPTAIN, "clawban_send_to_agent", args).text
}

fn t3_said() -> ServerError {
    ServerError::Cli(CliError::Failed(sly("trouble")))
}

/// A card at work in Rex.
fn in_a_pane(tool: &str, args: Value, fails: bool) -> String {
    let (rig, board) = world();
    let card = rig.card(board, "Build it", "");
    rig.agent(card, |agent| {
        agent.thread_id = "block:1".into();
        agent.runtime = Some(RuntimeKind::Rex);
        agent.rex = Some(pane("block:1"));
    });
    if fails {
        fail(&rig);
    }
    rig.call(CAPTAIN, tool, args).text
}

/// One call to a rig on which everything fails.
fn call(from: From<'_>, tool: &str, args: Value) -> String {
    let (rig, _) = world();
    rig.call(from, tool, args).text
}

/// The same, where it is a message or a start that fails.
fn act(from: From<'_>, tool: &str, args: Value) -> String {
    let (rig, _) = world();
    fail(&rig);
    rig.call(from, tool, args).text
}

fn with_a_mate(from: From<'_>, tool: &str, args: Value) -> String {
    let (rig, board) = world();
    let mission = rig.mission(board, "Offline");
    rig.mate(board, mission, thread("mate-of-one"));
    fail(&rig);
    rig.call(from, tool, args).text
}

/// With a board "New", whose crew can be started.
fn with_a_project() -> Rig {
    let (rig, _) = world();
    rig.board("New");
    let args = json!({"board": "New", "t3_project": "trailhead", "notify_mate": false});
    rig.ok(From::User, "clawban_update_board", args);
    rig
}

/// Where it fails, and what the agent reads then.
type Row = (&'static str, fn() -> String);

const ROWS: &[Row] = &[
    ("Linear's teams", || {
        call(From::User, "clawban_list_linear_teams", json!({}))
    }),
    ("Linear's projects", || {
        let args = json!({"team": "TRL"});
        call(From::User, "clawban_list_linear_projects", args)
    }),
    ("a ticket", || {
        let args = json!({"board": "Trailhead", "issue": "TRL-41"});
        call(From::User, "clawban_import_linear_issue", args)
    }),
    ("a board for a team", || {
        let args = json!({"name": "Maps", "kind": "linear", "linear_team": "TRL"});
        call(From::User, "clawban_create_board", args)
    }),
    ("today's tickets", || {
        let args = json!({"start_mate": false});
        call(From::User, "clawban_create_due_today_board", args)
    }),
    ("a query", || {
        let args = json!({"datasource": "mimir", "expr": "up"});
        call(From::User, "clawban_grafana_query", args)
    }),
    ("a canvas's query", || {
        let queries = json!({"load": {"datasource": "mimir", "expr": "up"}});
        let args = json!({"title": "Load", "html": "<p>", "data": queries});
        call(CAPTAIN, "clawban_canvas_publish", args)
    }),
    ("a canvas's picture", || {
        let mut fakes = Fakes::at(demo::NOW);
        let mut renderer = FakeCanvasRenderer::default();
        renderer.failure = Some(PortError(sly("trouble")));
        fakes.canvases = Arc::new(renderer);
        let rig = Rig::of(&fakes);
        let board = rig.board("Trailhead");
        rig.captain(board, thread("mate-1"));
        let args = json!({"title": "Load", "html": "<p>"});
        rig.ok(CAPTAIN, "clawban_canvas_publish", args);
        rig.refused(CAPTAIN, "clawban_canvas_png", json!({}))
    }),
    ("an agent's start", || {
        let (rig, board) = world();
        rig.card(board, "Build it", "");
        fail(&rig);
        let args = json!({"card": "Build it", "project": "trailhead"});
        rig.refused(CAPTAIN, "clawban_start_agent", args)
    }),
    ("an agent's thread", || {
        let (rig, board) = world();
        let card = rig.card(board, "Build it", "");
        rig.agent(card, |agent| agent.status = AgentStatus::Completed);
        fail(&rig);
        rig.refused(
            CAPTAIN,
            "clawban_settle_thread",
            json!({"card": "Build it"}),
        )
    }),
    ("a message", || send("queue", None)),
    ("a message for now", || send("now", Some(t3_said()))),
    ("a message instead", || send("interrupt", Some(t3_said()))),
    ("a message that didn't go", || {
        let unsent = ServerError::NotSent(CliError::Failed(sly("trouble")));
        send("interrupt", Some(unsent))
    }),
    ("a message to a pane", || {
        let args = json!({"card": "Build it", "message": "Hi"});
        in_a_pane("clawban_send_to_agent", args, true)
    }),
    ("a pane", || {
        let args = json!({"card": "Build it"});
        in_a_pane("clawban_read_agent", args, false)
    }),
    ("the captain's start", || {
        let rig = with_a_project();
        // The minion's comes first.
        fail(&rig);
        fail(&rig);
        let args = json!({"board": "New"});
        rig.refused(From::User, "clawban_start_mate", args)
    }),
    ("the minion's start", || {
        let rig = with_a_project();
        fail(&rig);
        let args = json!({"board": "New"});
        rig.ok(From::User, "clawban_start_mate", args)
    }),
    ("the captain's start on a new board", || {
        let args = json!({"name": "New", "kind": "personal", "t3_project": "trailhead", "start_mate": true});
        let (rig, _) = world();
        // The minion's and the captain's.
        fail(&rig);
        fail(&rig);
        rig.ok(From::User, "clawban_create_board", args)
    }),
    ("the captain's pane", || {
        let (rig, board) = world();
        rig.captain(board, in_rex("block:1"));
        fail(&rig);
        let args = json!({"board": "Trailhead", "clear": true});
        rig.ok(From::User, "clawban_set_mate", args)
    }),
    ("the minion", || {
        act(CAPTAIN, "clawban_tell_minion", json!({"message": "Hi"}))
    }),
    ("a mission's mate", || {
        with_a_mate(
            CAPTAIN,
            "clawban_tell_mission_mate",
            json!({"text": "Hi", "mission": "Offline"}),
        )
    }),
    ("a mission mate's captain", || {
        let args = json!({"text": "Hi"});
        with_a_mate(From::T3("mate-of-one"), "clawban_post_to_board", args)
    }),
];

#[test]
fn what_failed_is_told_in_marks() {
    let mut wrong = vec![];
    for (what, says) in ROWS {
        let said = says();
        let (own, theirs) = split(&said);
        let is_marked = theirs
            .iter()
            .any(|words| words.contains("outside-trouble "));
        if !is_marked || own.contains("outside-") {
            wrong.push(format!("{what}: {said}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n\n"));
}

#[test]
fn what_clawban_says_itself_isnt_marked() {
    let ours: [&dyn Voice; 7] = [
        &LinearError::NotConnected,
        &LinearError::SignIn(OAuthError::Expired),
        &GrafanaError::NotSetUp,
        &ServerError::NotConnected,
        &ServerError::Socket(WsError::NotRunning),
        &RexError::NotInstalled,
        &RuntimeError::Unavailable(RuntimeKind::T3),
    ];
    for why in ours {
        assert!(why.is_ours(), "{}", why.to_string());
    }
    let x = || "x".to_owned();
    let theirs: [&dyn Voice; 6] = [
        &LinearError::SignIn(OAuthError::Refused(x())),
        &GrafanaError::Unavailable {
            status: 500,
            message: Some(x()),
        },
        &ServerError::Socket(WsError::Refused(x())),
        &CliError::NotRunning(x()),
        &RexError::Failed(x()),
        &RuntimeError::Failed(x()),
    ];
    for why in theirs {
        assert!(!why.is_ours(), "{}", why.to_string());
    }

    let rig = Rig::new();
    let said = rig.refused(From::User, "clawban_grafana_datasources", json!({}));
    assert!(said.starts_with("Grafana isn't set up."), "{said}");
}
