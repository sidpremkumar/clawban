use std::sync::Arc;

use clawban_domain::agent_runtime::{RuntimeKind, WorktreeKind};
use clawban_domain::card::agent::{AgentStatus, CardAgent};
use clawban_domain::coordinator::{Captain, CoordinatorThread};
use clawban_domain::time::Timestamp;

use super::*;
use crate::process::{FakeRunner, Output};

fn pane(
    number: u32,
    session: &str,
    window: &str,
    label: Option<&str>,
    cli: RexCli,
    cwd: &str,
) -> Pane {
    Pane {
        session: RexSessionId::new(format!("session:{number}")),
        session_label: session.to_owned(),
        window: RexWindowId::new(format!("window:{number}")),
        window_label: window.to_owned(),
        block: RexBlockId::new(format!("block:{number}")),
        block_label: label.map(str::to_owned),
        creator: None,
        cli,
        cwd: Some(cwd.to_owned()),
    }
}

#[test]
fn panes_are_found_by_what_the_user_sees() {
    let panes = [
        pane(
            1,
            "clawban-api",
            "fix-login",
            None,
            RexCli::Claude,
            "/Users/alice/api",
        ),
        pane(
            2,
            "clawban-web",
            "lint",
            Some("codex-lint"),
            RexCli::Codex,
            "/Users/alice/web",
        ),
    ];
    let found = |query: &str| {
        let found = panes.iter().filter(|pane| pane.matches(query));
        found.map(|pane| pane.block.as_str()).collect::<Vec<_>>()
    };
    assert_eq!(found("codex"), ["block:2"]);
    assert_eq!(found("/API "), ["block:1"]);
    assert_eq!(found(" "), ["block:1", "block:2"]);
    assert_eq!(guess_cli(&[Some("agy-cli"), None]), RexCli::Agy);
    assert_eq!(guess_cli(&[Some("zsh"), Some("Codex")]), RexCli::Codex);
    assert_eq!(guess_cli(&[None]), RexCli::Claude);
}

#[test]
fn a_title_says_something() {
    let title = |window: &str, label: Option<&str>, cwd: &str| {
        pane(1, "session", window, label, RexCli::Claude, cwd)
            .title()
            .to_owned()
    };
    assert_eq!(title("lint", Some("Fix it"), "/a/web"), "Fix it");
    assert_eq!(title("lint", Some("Shell"), "/a/web"), "lint");
    assert_eq!(title("window:1", Some("zsh"), "/a/web/"), "web");
    assert_eq!(title("Window 2", None, "/"), "session");
}

#[test]
fn a_pane_is_on_one_board_only() {
    let now = Timestamp::from_unix(0);
    let rex = |number: u32| RexAgentRef {
        agent_id: "cb_1".into(),
        session_id: RexSessionId::new(format!("session:{number}")),
        window_id: "window:1".into(),
        block_id: RexBlockId::new(format!("block:{number}")),
        cli: RexCli::Claude,
        model: None,
        worktree_kind: WorktreeKind::None,
        pane_count: None,
    };
    let id = |n: u32| format!("ABCDEF12-0000-4000-8000-00000000000{n}");
    let mut boards = [1, 2].map(|n| {
        Board::new(
            id(n).parse().unwrap(),
            format!("Board {n}"),
            Vec::new(),
            now,
        )
    });
    let thread = CoordinatorThread {
        runtime: Some(RuntimeKind::Rex),
        rex: Some(rex(1)),
        ..CoordinatorThread::new("rex:1", now)
    };
    boards[0].captain = Some(Captain { thread });
    let mut card = Card::new(
        id(3).parse().unwrap(),
        boards[1].id,
        id(4).parse().unwrap(),
        "Card",
        now,
    );
    let agent = CardAgent::new("rex:2", AgentStatus::Running, now);
    card.agent = Some(CardAgent {
        rex: Some(rex(2)),
        ..agent
    });
    let board = |number: u32| {
        let rex = rex(number);
        let board = board_with(
            &rex.session_id,
            &rex.block_id,
            &boards,
            std::slice::from_ref(&card),
        );
        board.map(|board| board.name.as_str())
    };
    assert_eq!(
        [board(1), board(2), board(3)],
        [Some("Board 1"), Some("Board 2"), None]
    );
}

#[test]
fn all_panes_are_listed_in_order_without_starting_rex() {
    let runner = Arc::new(FakeRunner::new(|call| {
        let args = call.args_text();
        assert_eq!(args[0], "--autostart=false");
        Ok(Output::ok(match &*args[1] {
            "ls" => {
                r#"{"sessions":[{"session_id":"session:b","label":"b"},{"session_id":"session:a","label":"a"},{"session_id":"session:c","label":"c"}]}"#
            }
            "session" if args[3] == "session:c" => {
                return Ok(Output::failed(1, "session not found"));
            }
            "session" if args[3] == "session:a" => {
                r#"{"session_id":"session:a","label":"a","windows":[{"window_id":"window:2","label":"w","blocks":[{"block_id":"block:2"},{"block_id":"block:1"}]}]}"#
            }
            "session" => {
                r#"{"session_id":"session:b","label":"b","windows":[{"window_id":"window:3","label":"w","blocks":[{"block_id":"block:3"}]}]}"#
            }
            _ if args.contains(&"block:3".to_owned()) => {
                r#"{"foreground":{"name":"codex","path":"/x/codex","cwd":"/dev/web"}}"#
            }
            _ => return Ok(Output::failed(1, "")),
        }))
    }));
    let client = RexClient::new(runner, "/Users/alice", || {});
    let panes = panes(&client).unwrap();
    let blocks: Vec<_> = panes.iter().map(|pane| pane.block.as_str()).collect();
    assert_eq!(blocks, ["block:1", "block:2", "block:3"]);
    assert_eq!((panes[2].cli, panes[2].title()), (RexCli::Codex, "w"));
}
