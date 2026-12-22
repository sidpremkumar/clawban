use clawban_domain::board::column::ColumnRole;
use clawban_domain::card::agent::AgentStatus;
use clawban_domain::ids::{BoardId, CardId};
use clawban_domain::inbox::{InboxItem, InboxKind, InboxOption};
use clawban_engine::command::BoardCommand;
use clawban_engine::command::{By, CardCommand, ColumnField, InboxCommand, MoveTo};
use clawban_engine::demo;
use serde_json::json;

use super::*;
use crate::testing::{From, Rig, data, thread};

/// The page as the tool writes it, for the user.
fn page(rig: &Rig, board: BoardId) -> String {
    let answer = rig.ok(
        From::User,
        "clawban_show_board",
        json!({"board": board.to_string()}),
    );
    let file = data(&answer)["path"].as_str().unwrap().to_owned();
    std::fs::read_to_string(file).unwrap()
}

fn card(rig: &Rig, board: BoardId, title: &str, role: ColumnRole) -> CardId {
    let card = rig.card(board, title, "");
    let view = rig.engine.view();
    let column = view.board(board).unwrap().column_for(role).unwrap().id;
    let to = MoveTo::Column(column);
    rig.run(CardCommand::Move {
        card,
        to,
        by: By::User,
    });
    card
}

fn ask(rig: &Rig, board: BoardId, id: &str, summary: &str) {
    let mut item = InboxItem::new(id.into(), InboxKind::Decision, summary, "", demo::NOW);
    let option = |label: &str| InboxOption {
        label: label.to_owned(),
        detail: None,
    };
    item.options = vec![option("US"), option("EU")];
    item.pick = Some(1);
    let item = Box::new(item);
    rig.run(InboxCommand::Add { board, item });
}

fn pull() -> PullRequestRef {
    PullRequestRef {
        number: 31,
        url: "https://github.com/a/b/pull/31".into(),
        state: Some(PrState::Open),
        repository: None,
    }
}

#[test]
fn it_shows_what_needs_the_user_with_links_and_escapes() {
    let rig = Rig::new();
    let board = rig.board("Plans <b>");
    rig.captain(board, thread("m-1"));
    ask(&rig, board, "ib-1", "Which region?");
    ask(&rig, board, "ib-2", "Already with captain");
    rig.run(InboxCommand::Hold {
        board,
        item: "ib-2".into(),
        held: true,
    });
    let login = card(&rig, board, "Login <script>", ColumnRole::InProgress);
    rig.agent(login, |a| {
        a.link = Some("https://app.t3.codes/x".into());
        a.status = AgentStatus::Waiting;
        a.waiting_request = Some("Approve npm install".into());
        a.pull_requests = vec![pull()];
    });
    let html = page(&rig, board);
    for part in [
        "Needs you <span class=\"n\">2</span>",
        "Approve npm install",
        "Needs input",
        "href=\"https://app.t3.codes/x\"",
        "href=\"https://github.com/a/b/pull/31\"",
        "EU (recommended)",
        "Login &lt;script&gt;",
        "Plans &lt;b&gt;",
    ] {
        assert!(html.contains(part), "{part}");
    }
    for not in ["Already with captain", "<script", "clawban://"] {
        assert!(!html.contains(not), "{not}");
    }
}

#[test]
fn what_the_captain_hasnt_looked_at_isnt_the_users_yet() {
    let rig = Rig::new();
    let board = rig.board("Plans");
    ask(&rig, board, "ib-1", "Which region?");
    rig.captain(board, thread("m-1"));
    rig.minion(board, thread("n-1"));
    let html = page(&rig, board);
    assert!(html.contains("Nothing needs you right now") && !html.contains("Which region?"));
}

#[test]
fn a_pull_request_says_what_github_says() {
    let mut known = PrDetails::open(31, "https://github.com/a/b/pull/31", "Title");
    (known.checks, known.review) = (PrChecks::Failing, PrReview::Approved);
    let shown = pull_link(&pull(), Some(&known));
    assert!(
        shown.contains("#31 · checks failing · approved") && shown.contains("class=\"pr bad\""),
        "{shown}"
    );
    assert!(pull_link(&pull(), None).contains(">#31<"));
}

#[test]
fn a_long_column_folds_and_a_hidden_one_stays_out() {
    let rig = Rig::new();
    let board = rig.board("Plans");
    for at in 0..15 {
        rig.card(board, &format!("T{at}."), "");
    }
    card(&rig, board, "Secret", ColumnRole::Backlog);
    card(&rig, board, "Shipped", ColumnRole::Done);
    let view = rig.engine.view();
    let backlog = view
        .board(board)
        .unwrap()
        .column_for(ColumnRole::Backlog)
        .unwrap()
        .id;
    rig.run(BoardCommand::EditColumn {
        board,
        column: backlog,
        field: ColumnField::Hidden(true),
    });
    let html = page(&rig, board);
    assert!(html.contains("Show 7 more") && html.contains("Shipped"));
    assert!(html.contains("Empty: In Progress, In Review"), "{html}");
    assert!(!html.contains("Secret"));
    let order: Vec<_> = rig
        .engine
        .view()
        .cards_on(board)
        .filter(|c| c.title.starts_with('T'))
        .cloned()
        .collect();
    let mut order = order;
    order.sort_by(|a, b| a.sort_order.total_cmp(&b.sort_order));
    let at: Vec<_> = order
        .iter()
        .map(|c| html.find(&format!(">{}<", c.title)).unwrap())
        .collect();
    assert!(at.is_sorted(), "{at:?}");
}

#[test]
fn only_web_links_are_linked() {
    for to in [Some("javascript:alert(1)"), Some("clawban://card/1"), None] {
        assert!(!link("x", to, "").contains("href"));
    }
    let quoted = link("x", Some("https://a.example/\"onclick=\"1"), "");
    assert!(
        quoted.contains("href=\"https://a.example/&quot;onclick=&quot;1\""),
        "{quoted}"
    );
}

#[test]
fn a_captain_gets_its_own_board_in_a_private_file() {
    use std::os::unix::fs::PermissionsExt as _;

    let rig = Rig::new();
    let board = rig.board("Plans");
    rig.board("Other");
    rig.captain(board, thread("m-1"));
    let answer = rig.ok(From::T3("m-1"), "clawban_show_board", json!({}));
    let told = data(&answer);
    let path = std::path::Path::new(told["path"].as_str().unwrap());
    assert!(answer.contains("html_render") && path.starts_with(rig.engine.root().path()));
    assert_eq!(told["title"], "Plans board");
    assert!(
        std::fs::read_to_string(path)
            .unwrap()
            .contains("<title>Plans</title>")
    );
    let mode = std::fs::metadata(path).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
}

#[test]
fn the_demo_board_has_a_page() {
    let rig = Rig::demo();
    let view = rig.engine.view();
    let board = view
        .boards()
        .into_iter()
        .find(|b| b.name == "Trailhead")
        .unwrap()
        .id;
    assert!(page(&rig, board).contains("Weather forecast for the trip dates"));
}

#[test]
fn captains_learn_to_show_the_board_and_minions_dont() {
    use clawban_domain::coordinator::updates::{Role, message};

    let told = |role| message(Some(11), role).unwrap_or_default();
    assert!(told(Role::Captain).contains("clawban_show_board"));
    assert!(!told(Role::Minion).contains("clawban_show_board"));
}
