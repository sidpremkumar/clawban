use std::collections::HashMap;

use clawban_domain::agent_runtime::RuntimeError;
use clawban_domain::chat::transcript::{Item, ItemKind, ItemStatus, Tool, ToolKind};
use clawban_domain::coordinator::MissionMate;
use clawban_domain::coordinator::updates::CURRENT_VERSION;
use clawban_domain::ids::BoardId;
use clawban_domain::mission::phase::MissionPhase;
use clawban_domain::time::{Span, Timestamp};

use super::{EVERY, TITLE_RETRY, UPDATE_RETRY, Upkeep};
use crate::command::BoardCommand;
use crate::crew::connection::{is_lost, is_lost_in};
use crate::crew::restarts::{self, COOLDOWN};
use crate::files::FileError;
use crate::monitor::eyes::Recent;
use crate::monitor::fakes::Watch;
use crate::outbound::{Act, Outbound};
use crate::testing::T0;

const FAILURE: &str = "MCP server \"clawban\" connection timed out after 30000ms";
const NOTHING: [&str; 0] = [];

/// Board A with a captain and a minion, and board B with a captain. A is shown.
struct Crew {
    watch: Watch,
    upkeep: Upkeep,
    a: BoardId,
    b: BoardId,
}

fn upkeep(watch: &Watch, build: &str) -> Upkeep {
    let file = restarts::path(&watch.root());
    Upkeep::new(watch.tools.clone(), build, file)
}

fn show(watch: &Watch, board: Option<BoardId>) {
    watch.tools.on_show.lock().unwrap().board = board;
}

impl Crew {
    fn new() -> Self {
        let watch = Watch::new();
        let (a, b) = (watch.personal("A"), watch.personal("B"));
        watch.set_captain(a, "a-captain");
        watch.set_minion(a, "a-minion");
        watch.set_captain(b, "b-captain");
        show(&watch, Some(a));
        Self {
            upkeep: upkeep(&watch, "100"),
            watch,
            a,
            b,
        }
    }

    /// What it did, without titles.
    fn check(&self) -> Vec<String> {
        self.upkeep.check();
        self.watch.hands.take()
    }

    fn version(&self, board: BoardId) -> Option<u32> {
        let captain = self.watch.board(board).captain.unwrap();
        captain.thread.instructions_version
    }

    /// Everybody knows everything.
    fn settle_down(&self) {
        for board in [self.b, self.a] {
            show(&self.watch, Some(board));
            self.check();
        }
    }

    fn fails(&self, thread: &str, at: Timestamp) {
        self.watch.eyes.shows(thread, vec![tool(FAILURE, at)]);
    }

    fn now(&self) -> Timestamp {
        self.watch.engine.now()
    }
}

fn recent(kind: ItemKind, at: Timestamp) -> Recent {
    let item = Item {
        id: "i".into(),
        status: ItemStatus::Completed,
        streaming: false,
        kind,
    };
    Recent { item, at: Some(at) }
}

fn tool(output: &str, at: Timestamp) -> Recent {
    let tool = Tool {
        kind: ToolKind::Mcp,
        summary: "ToolSearch".to_owned(),
        input: None,
        output: Some(output.to_owned()),
        page: None,
    };
    recent(ItemKind::Tool(tool), at)
}

fn message(text: &str, is_user: bool, at: Timestamp) -> Recent {
    let message = ItemKind::Message {
        is_user,
        text: text.to_owned(),
        images: vec![],
        from_agent: false,
    };
    recent(message, at)
}

// RestartSessionsTests

#[test]
fn instruction_updates_go_to_the_shown_board_and_others_wait_their_turn() {
    let crew = Crew::new();
    crew.check();
    let to: Vec<_> = crew.watch.hands.take_sent().into_iter().collect();
    let to: Vec<_> = to.iter().map(|(to, _)| to.as_str()).collect();
    assert_eq!(to, ["a-captain", "a-minion"]);
    assert_eq!(crew.version(crew.a), Some(CURRENT_VERSION));
    assert_eq!(crew.version(crew.b), None, "a hidden board stays behind");

    show(&crew.watch, Some(crew.b));
    let did = crew.check();
    assert!(did.contains(&"send b-captain".to_owned()), "at once");
    assert_eq!(crew.version(crew.b), Some(CURRENT_VERSION));

    // The user looks at another app, which changes nothing.
    show(&crew.watch, None);
    assert_eq!(crew.check(), NOTHING);
}

#[test]
fn old_sessions_restart_once_per_build_before_the_message() {
    let crew = Crew::new();
    let first = crew.check();
    let order = [
        "restart a-captain",
        "restart a-minion",
        "send a-captain",
        "send a-minion",
    ];
    assert_eq!(first, order, "a hidden board isn't restarted");
    show(&crew.watch, Some(crew.b));
    assert_eq!(crew.check(), ["restart b-captain", "send b-captain"]);
    show(&crew.watch, Some(crew.a));
    assert_eq!(crew.check(), NOTHING, "this build's tools are known");

    // The same after a launch, but not with a new build.
    let same = upkeep(&crew.watch, "100");
    same.check();
    assert_eq!(crew.watch.hands.take(), NOTHING);
    let new = upkeep(&crew.watch, "101");
    new.check();
    let again = ["restart a-captain", "restart a-minion"];
    assert_eq!(crew.watch.hands.take(), again);
}

#[test]
fn without_leave_no_session_is_restarted_and_nothing_is_sent() {
    let crew = Crew::new();
    crew.watch.eyes.connected(false);
    assert_eq!(crew.check(), NOTHING);
    assert_eq!(crew.version(crew.a), None);
    crew.watch.eyes.connected(true);
    crew.watch.wait(EVERY);
    assert_eq!(crew.check().len(), 4);
}

#[test]
fn a_lost_connection_is_told_by_the_words_of_the_real_errors() {
    for text in [
        FAILURE,
        r#"{"failed_mcp_servers":[{"error":"MCP server \"clawban\" connection timed out after 30000ms","errorCode":"x"}]}"#,
        r#"{"failed_mcp_servers":[{"name":"clawban","error":"boom"}]}"#,
        r#"{"failed_mcp_servers":[{"name":\"clawban\","error":"boom"}]}"#,
        "MCP server \"clawban\" failed to start",
        "MCP server \"clawban\" connected. MCP server \"clawban\" failed",
    ] {
        assert!(is_lost(text), "{text}");
    }
}

#[test]
fn other_servers_and_ordinary_talk_are_no_lost_connection() {
    let far = format!("MCP server \"clawban\" {} failed", "é ".repeat(100));
    for text in [
        "MCP server \"vitalize\" connection timed out after 30000ms",
        r#"{"failed_mcp_servers":[{"name":"vitalize"}],"other":"clawban"}"#,
        "The clawban board timed out waiting for CI, which failed.",
        "MCP server \"clawban\" connected",
        &far,
    ] {
        assert!(!is_lost(text), "{text}");
    }
}

#[test]
fn only_what_came_after_the_last_restart_counts() {
    let items = [
        tool(FAILURE, T0),
        message("fine", false, T0 + Span::seconds(100)),
    ];
    assert!(is_lost_in(&items, None));
    assert!(is_lost_in(&items, Some(T0 - Span::seconds(10))));
    assert!(!is_lost_in(&items, Some(T0 + Span::seconds(50))));
    assert!(is_lost_in(&[message(FAILURE, false, T0)], None));
    assert!(
        !is_lost_in(&[message(FAILURE, true, T0)], None),
        "the user's"
    );
    let undated = Recent {
        at: None,
        ..tool(FAILURE, T0)
    };
    assert!(is_lost_in(std::slice::from_ref(&undated), None));
    assert!(!is_lost_in(&[undated], Some(T0)));
}

#[test]
fn a_session_that_lost_its_tools_is_restarted_and_told_with_a_rest_between() {
    let crew = Crew::new();
    crew.settle_down();
    crew.watch.wait(COOLDOWN);
    crew.fails("a-captain", crew.now() - Span::seconds(30));
    crew.watch.hands.take_sent();
    assert_eq!(crew.check(), ["restart a-captain", "send a-captain"]);
    let words = &crew.watch.hands.take_sent()[0].1;
    assert!(words.contains("Clawban tools failed to load"));

    crew.watch.wait(Span::seconds(70));
    assert_eq!(crew.check(), NOTHING, "that was before the restart");
    crew.fails("a-captain", crew.now() - Span::seconds(5));
    crew.watch.wait(Span::seconds(70));
    assert_eq!(crew.check(), NOTHING, "not twice within ten minutes");
    crew.watch.wait(COOLDOWN);
    crew.fails("a-captain", crew.now() - Span::seconds(5));
    assert_eq!(crew.check().len(), 2);
}

#[test]
fn a_session_in_the_middle_of_a_turn_isnt_cut_off() {
    let crew = Crew::new();
    crew.settle_down();
    crew.watch.wait(EVERY);
    let mut items = vec![tool(FAILURE, crew.now()), message("So", false, crew.now())];
    items[1].item.streaming = true;
    crew.watch.eyes.shows("a-captain", items);
    assert_eq!(crew.check(), NOTHING);
}

#[test]
fn a_failure_from_before_the_board_was_shown_is_stale() {
    let crew = Crew::new();
    let old = crew.now() - Span::seconds(5000);
    crew.settle_down();
    crew.watch.wait(Span::seconds(1000));
    crew.fails("a-captain", old);
    assert_eq!(crew.check(), NOTHING);
}

#[test]
fn a_session_that_keeps_losing_its_tools_is_restarted_three_times_a_day() {
    let crew = Crew::new();
    crew.settle_down();
    let mut restarts = 0;
    for _ in 0..5 {
        crew.watch.wait(COOLDOWN);
        crew.watch.wait(EVERY);
        crew.fails("a-captain", crew.now() - Span::seconds(5));
        restarts += crew.check().len() / 2;
    }
    assert_eq!(restarts, 3);
    crew.watch.wait(Span::hours(24));
    crew.fails("a-captain", crew.now() - Span::seconds(5));
    assert_eq!(crew.check().len(), 2, "tomorrow is another day");
}

// The file

#[test]
fn a_file_of_restarts_that_cant_be_read_is_left_alone_and_nothing_restarts() {
    let crew = Crew::new();
    let file = restarts::path(&crew.watch.root());
    for bytes in [
        &b"{\"version\":1,\"threads\":{\"a"[..],
        b"{\"version\":9}",
        b"[]",
        b"{}",
        b"",
    ] {
        std::fs::write(&file, bytes).unwrap();
        let upkeep = upkeep(&crew.watch, "200");
        crew.fails("a-captain", crew.now());
        upkeep.check();
        let did = crew.watch.hands.take();
        assert!(!did.iter().any(|act| act.starts_with("restart")), "{did:?}");
        assert!(upkeep.trouble().is_some());
        assert_eq!(std::fs::read(&file).unwrap(), bytes);
    }
    let upkeep = upkeep(&crew.watch, "200");
    upkeep.check();
    std::fs::write(&file, "{\"version\":1,\"threads\":{}}").unwrap();
    crew.watch.wait(EVERY);
    upkeep.check();
    assert!(upkeep.trouble().is_none(), "the user corrected it");
    assert!(
        crew.watch
            .hands
            .take()
            .contains(&"restart a-captain".to_owned())
    );
}

#[test]
fn a_file_of_restarts_that_breaks_meanwhile_isnt_replaced() {
    let crew = Crew::new();
    crew.check();
    let file = restarts::path(&crew.watch.root());
    std::fs::write(&file, "broken").unwrap();
    show(&crew.watch, Some(crew.b));
    assert_eq!(crew.check(), ["restart b-captain", "send b-captain"]);
    let trouble = crew.upkeep.trouble().unwrap();
    assert!(matches!(&*trouble, FileError::Malformed { .. }));
    assert_eq!(std::fs::read(&file).unwrap(), b"broken");
    crew.watch.wait(EVERY);
    assert_eq!(crew.check(), NOTHING, "it still knows what it did");
}

// Dry run

#[test]
fn a_dry_run_changes_nobody_and_writes_each_thing_down_once() {
    let mut crew = Crew::new();
    crew.watch.eyes.titled("a-captain", "Coordinator");
    let out = Outbound::dry_run(crew.watch.engine.ports().clock.clone());
    let mut tools = crew.watch.tools.clone();
    tools.out = out.clone();
    let file = restarts::path(&crew.watch.root());
    crew.upkeep = Upkeep::new(tools, "100", file.clone());
    for _ in 0..5 {
        crew.fails("a-captain", crew.now());
        assert_eq!(crew.check(), NOTHING);
        crew.watch.wait(COOLDOWN);
    }
    let acts: Vec<_> = out.entries().into_iter().map(|entry| entry.act).collect();
    let count = |is: fn(&Act) -> bool| acts.iter().filter(|act| is(act)).count();
    assert_eq!(count(|act| matches!(act, Act::Rename { .. })), 1);
    assert_eq!(count(|act| matches!(act, Act::RestartSession(_))), 2);
    assert_eq!(count(|act| matches!(act, Act::Send { .. })), 2);
    assert_eq!(crew.version(crew.a), None);
    assert!(!file.exists());
}

#[test]
fn what_was_tried_with_a_coordinator_goes_with_its_board() {
    let mut crew = Crew::new();
    crew.watch.eyes.titled("a-captain", "Coordinator");
    let mut tools = crew.watch.tools.clone();
    tools.out = Outbound::dry_run(crew.watch.engine.ports().clock.clone());
    let file = restarts::path(&crew.watch.root());
    crew.upkeep = Upkeep::new(tools, "100", file);
    crew.fails("a-captain", crew.now());
    crew.check();
    let known = || {
        let desk = crew.upkeep.desk();
        [&desk.titles, &desk.updates, &desk.restarts].map(HashMap::len)
    };
    assert_eq!(known(), [1, 2, 2]);
    crew.watch.run(BoardCommand::Delete(crew.a));
    crew.check();
    assert_eq!(known(), [0; 3]);
}

// MateUpdatesTests

/// A board with these coordinators, shown.
fn alone(minion: bool) -> (Watch, Upkeep, BoardId) {
    let watch = Watch::new();
    let board = watch.personal("Eng");
    watch.set_captain(board, "m-1");
    if minion {
        watch.set_minion(board, "n-1");
    }
    show(&watch, Some(board));
    let upkeep = upkeep(&watch, "100");
    (watch, upkeep, board)
}

fn known(watch: &Watch, board: BoardId) -> Option<u32> {
    let captain = watch.board(board).captain.unwrap();
    captain.thread.instructions_version
}

#[test]
fn an_old_captain_is_told_what_changed_once() {
    let (watch, upkeep, board) = alone(false);
    upkeep.check();
    let sent = watch.hands.take_sent();
    assert_eq!(sent.len(), 1);
    let (to, text) = &sent[0];
    assert_eq!(to, "m-1");
    let start = "[Clawban] Your instructions as this board's captain have been updated.";
    assert!(text.starts_with(start));
    for part in [
        "html_render",
        "clawban_canvas_publish",
        "Reply in one line to confirm.",
    ] {
        assert!(text.contains(part), "{part}");
    }
    assert!(!text.contains("clawban_tell_minion"), "there is none");
    assert_eq!(known(&watch, board), Some(CURRENT_VERSION));
    watch.wait(UPDATE_RETRY);
    watch.wait(EVERY);
    upkeep.check();
    assert!(watch.hands.take_sent().is_empty());
}

#[test]
fn a_captain_that_knows_everything_is_told_nothing() {
    let (watch, upkeep, board) = alone(false);
    watch.put(|work| {
        let captain = work.boards.get_mut(board).unwrap().captain.as_mut();
        captain.unwrap().thread.instructions_version = Some(CURRENT_VERSION);
    });
    upkeep.check();
    assert!(watch.hands.take_sent().is_empty());
}

#[test]
fn the_minion_and_the_captain_are_each_told_what_is_for_them() {
    let (watch, upkeep, board) = alone(true);
    upkeep.check();
    let sent = watch.hands.take_sent();
    let [(_, captain), (_, minion)] = &sent[..] else {
        panic!("{sent:?}")
    };
    assert!(minion.contains("this board's minion") && minion.contains("clawban_canvas_publish"));
    assert!(
        !minion.contains("html_render"),
        "it doesn't talk to the user"
    );
    assert!(!minion.contains("You and your minion"));
    for part in ["html_render", "You and your minion", "clawban_tell_minion"] {
        assert!(captain.contains(part), "{part}");
    }
    assert_eq!(known(&watch, board), Some(CURRENT_VERSION));
    let minion = watch.board(board).minion.unwrap();
    assert_eq!(minion.thread.instructions_version, Some(CURRENT_VERSION));
}

#[test]
fn an_update_that_couldnt_be_sent_is_sent_later() {
    let (watch, upkeep, board) = alone(false);
    // Its session is restarted first, which works.
    let file = restarts::path(&watch.root());
    let restarted = r#"{"version":1,"threads":{"m-1":{"build":"100"}}}"#;
    std::fs::write(file, restarted).unwrap();
    let offline = RuntimeError::Failed("offline".to_owned());
    watch.hands.fail(offline);
    upkeep.check();
    assert_eq!(watch.hands.take(), ["send m-1"]);
    assert_eq!(known(&watch, board), None);
    watch.wait(Span::seconds(61));
    upkeep.check();
    assert_eq!(watch.hands.take(), NOTHING, "not that soon");
    watch.wait(UPDATE_RETRY);
    upkeep.check();
    assert_eq!(watch.hands.take(), ["send m-1"]);
    assert_eq!(known(&watch, board), Some(CURRENT_VERSION));
}

// CompleteBoardTests

#[test]
fn a_completed_board_is_told_once_it_is_reopened() {
    let (watch, upkeep, board) = alone(false);
    watch.run(BoardCommand::SetCompleted(board, true));
    upkeep.check();
    assert_eq!(watch.hands.take(), NOTHING);
    watch.run(BoardCommand::SetCompleted(board, false));
    watch.wait(EVERY);
    upkeep.check();
    assert_eq!(watch.hands.take(), ["restart m-1", "send m-1"]);
}

// MissionMateRoutingTests

#[test]
fn only_the_mates_of_open_missions_hear_of_new_instructions() {
    let (watch, upkeep, board) = alone(false);
    upkeep.check();
    watch.hands.take_sent();
    let missions = ["Open", "Settled", "Done"].map(|goal| watch.propose(board, goal));
    watch.put(|work| {
        let all = work.missions.get_mut(&board).unwrap().edit();
        let how = [
            (MissionPhase::Planning, false),
            (MissionPhase::Build, true),
            (MissionPhase::Done, false),
        ];
        for (id, (phase, settled)) in missions.iter().zip(how) {
            let mission = all.iter_mut().find(|m| m.id == *id).unwrap();
            let mut mate = MissionMate::new(format!("mm-{}", mission.title).as_str(), T0);
            mate.thread.instructions_version = Some(17);
            mate.settled = settled;
            (mission.phase, mission.mate) = (phase, Some(mate));
        }
    });
    watch.wait(EVERY);
    upkeep.check();
    let sent = watch.hands.take_sent();
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert_eq!(sent[0].0, "mm-Open");
    assert!(sent[0].1.contains("updated"));
    let version = |id| {
        let mate = watch.mission(id).mate.unwrap();
        mate.thread.instructions_version
    };
    assert_eq!(version(missions[0]), Some(CURRENT_VERSION));
    assert_eq!(
        missions[1..]
            .iter()
            .map(|m| version(*m))
            .collect::<Vec<_>>(),
        [Some(17); 2]
    );
}

// MateTitleTests

fn renames(watch: &Watch) -> Vec<String> {
    let calls = watch.hands.take().into_iter();
    calls.filter(|call| call.starts_with("rename")).collect()
}

#[test]
fn a_captains_thread_gets_its_mark_and_isnt_fought_over() {
    let (watch, upkeep, _) = alone(false);
    watch.eyes.titled("m-1", "Platform coordinator");
    let marked = ["rename m-1: [⚓ captain]: Platform coordinator"];
    upkeep.check();
    assert_eq!(renames(&watch), marked);
    watch.wait(Span::seconds(61));
    upkeep.check();
    assert_eq!(renames(&watch), NOTHING, "T3 may have undone it");
    watch.wait(TITLE_RETRY);
    upkeep.check();
    assert_eq!(renames(&watch), marked);
}

#[test]
fn a_marked_or_unknown_title_stays_and_so_does_any_without_leave() {
    for (title, can) in [
        (Some("[⚓ captain]: Eng"), true),
        (None, true),
        (Some("Platform coordinator"), false),
    ] {
        let (watch, upkeep, _) = alone(false);
        if let Some(title) = title {
            watch.eyes.titled("m-1", title);
        }
        watch.eyes.connected(can);
        upkeep.check();
        assert_eq!(renames(&watch), NOTHING, "{title:?} {can}");
    }
}

#[test]
fn coordinators_in_rex_are_left_to_rex() {
    let watch = Watch::new();
    let board = watch.project("Rex");
    watch.use_rex(board);
    watch.set_captain(board, "rex:block:1");
    watch.put(|work| {
        let captain = work.boards.get_mut(board).unwrap().captain.as_mut();
        let pane = Some(crate::testing::pane("block:1"));
        captain.unwrap().thread.rex = pane;
    });
    show(&watch, Some(board));
    upkeep(&watch, "100").check();
    assert_eq!(watch.hands.take(), NOTHING);
}
