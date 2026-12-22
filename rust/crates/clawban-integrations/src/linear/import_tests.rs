//! From `LinearImportTests` and `LinkLinearIssueTests`: the rules. Whether an issue already has a card is the store's.

use clawban_domain::card::Priority;
use clawban_domain::ids::BoardId;

use super::*;
use crate::linear::dates::UTC;
use crate::linear::fixtures::{at, detail, linear_board, link, now, personal_board};
use crate::linear::model::Parent;

fn placing(column: Option<ColumnId>) -> Placing {
    Placing {
        id: CardId::from_bytes([1; 16]),
        column,
        sort_order: 3.0,
        now: now(),
    }
}

fn import(issue: &IssueDetail, board: &Board) -> Result<Card, ImportError> {
    card_from_issue(issue, board, placing(None), &UTC)
}

fn column(board: &Board, state: &str) -> ColumnId {
    let state = Some(state.into());
    let mut columns = board.columns.iter();
    columns.find(|c| c.linear_state_id == state).unwrap().id
}

/// A local-only card in To Do, like a session started without a ticket.
fn local_card(board: &Board) -> Card {
    let mut card = Card::new(
        CardId::from_bytes([2; 16]),
        board.id,
        board.columns[0].id,
        "My session",
        now(),
    );
    card.notes = "the prompt".to_owned();
    card.local_only = true;
    card.title_follows_thread = true;
    card
}

fn link_card(card: &Card, issue: &IssueDetail, board: &Board) -> Result<Card, ImportError> {
    linked(card, issue, board, true, |_| -1.0, now(), &UTC)
}

#[test]
fn parse_reference_reads_identifiers_and_addresses() {
    let read = |text| parse_reference(text).unwrap_or_default();
    assert_eq!(read("ENG-123"), "ENG-123");
    assert_eq!(read("  eng-7 \n"), "ENG-7");
    assert_eq!(
        read("https://linear.app/acme/issue/PLA-1548/explore-a-thing"),
        "PLA-1548"
    );
    assert_eq!(read("https://linear.app/acme/issue/ENG-9"), "ENG-9");
    assert_eq!(
        read("linear.app/acme/issue/eng-10/slug?foo=bar#c"),
        "ENG-10"
    );
    assert_eq!(read("https://linear.app/acme/issue//ENG-11"), "ENG-11");
    for other in [
        "",
        "login bug",
        "link the card",
        "ENG-",
        "123",
        "https://example.com/acme/issue/ENG-1",
        "https://linear.app/acme/project/foo",
    ] {
        assert_eq!(parse_reference(other), None, "{other}");
    }
}

#[test]
fn local_board_mapping() {
    let board = personal_board("Home");
    let issue = IssueDetail {
        description: "word ".repeat(2000),
        due: "2026-12-31".parse().ok(),
        ..detail()
    };
    let card = import(&issue, &board).unwrap();
    assert_eq!(card.title, "Fix the login bug");
    assert_eq!(card.priority, Priority::High);
    assert_eq!(card.labels, ["bug", "auth"]);
    assert_eq!(card.column_id, board.columns[0].id);
    assert!((card.sort_order - 3.0).abs() < f64::EPSILON);
    assert_eq!(card.due_date, Some(at("2026-12-31T12:00:00Z")));
    assert!(card.linear.is_none() && !card.dirty);
    assert_eq!(card.imported_from.unwrap().identifier, "ENG-42");
    assert!(card.notes.chars().count() < NOTES_LIMIT + 200);
    assert!(
        card.notes
            .ends_with("is in Linear: https://linear.app/acme/issue/ENG-42/slug)")
    );

    let done = board.columns[2].id;
    let placed = card_from_issue(&detail(), &board, placing(Some(done)), &UTC).unwrap();
    assert_eq!(
        (placed.column_id, &placed.notes[..]),
        (done, "Steps to reproduce")
    );
}

#[test]
fn notes_keep_short_text_whole() {
    assert_eq!(notes("  short  ", "u", NOTES_LIMIT), "short");
    assert_eq!(notes("", "u", NOTES_LIMIT), "");
    assert!(notes(&"a".repeat(50), "u", 10).starts_with("aaaaaaaaaa\n\n…"));
    assert!(notes(&"é".repeat(50), "u", 10).starts_with("éééééééééé\n\n…"));
    assert!(notes("12345678 abcdef", "u", 10).starts_with("12345678\n\n…"));
}

#[test]
fn linear_board_mapping() {
    let board = linear_board(None);
    let issue = IssueDetail {
        description: "word ".repeat(2000),
        ..detail()
    };
    let asked = placing(Some(board.columns[0].id));
    let card = card_from_issue(&issue, &board, asked, &UTC).unwrap();
    assert_eq!(card.linear.unwrap().identifier, "ENG-42");
    assert!(card.imported_from.is_none() && !card.dirty);
    assert_eq!(card.column_id, column(&board, "s-prog"));
    assert_eq!(card.notes, issue.description);
}

#[test]
fn wrong_team_and_project_are_refused() {
    let mut elsewhere = detail();
    elsewhere.team.id = "other".into();
    elsewhere.team.name = "Design".to_owned();
    let refused = import(&elsewhere, &linear_board(None))
        .unwrap_err()
        .to_string();
    assert_eq!(
        refused,
        "ENG-42 is in team Design, but this board syncs Eng. Import it onto a Design board or a personal board."
    );
    let board = linear_board(Some("p1"));
    let in_project = |project: &str| IssueDetail {
        project: Some(project.into()),
        ..detail()
    };
    let refused = import(&in_project("p2"), &board).unwrap_err().to_string();
    assert!(
        refused.contains("isn't in this board's project (Auth)"),
        "{refused}"
    );
    assert!(import(&in_project("p1"), &board).is_ok());
}

#[test]
fn link_sets_issue_clears_local_only_and_stays_clean() {
    let board = linear_board(None);
    let issue = IssueDetail {
        due: "2026-12-31".parse().ok(),
        ..detail()
    };
    let card = link_card(&local_card(&board), &issue, &board).unwrap();
    let to = card.linear.unwrap();
    assert_eq!(
        (to.issue_id.as_str(), &to.identifier[..]),
        ("issue-1", "ENG-42")
    );
    assert_eq!(to.url, "https://linear.app/acme/issue/ENG-42/slug");
    assert_eq!(to.remote_updated_at, Some(at("2026-12-01T10:00:00Z")));
    assert!(!card.local_only && !card.dirty);
    // It mirrors the issue, so a later push doesn't send stale fields.
    assert_eq!(
        (&card.notes[..], card.priority),
        ("Steps to reproduce", Priority::High)
    );
    assert_eq!(card.labels, ["bug", "auth"]);
    assert_eq!(card.due_date, Some(at("2026-12-31T12:00:00Z")));
    assert_eq!(card.column_id, column(&board, "s-prog"));
    let moved = card.last_move.unwrap();
    assert_eq!((&moved.from[..], &moved.to[..]), ("Todo", "In Progress"));
}

#[test]
fn use_ticket_title() {
    let board = linear_board(None);
    let card = link_card(&local_card(&board), &detail(), &board).unwrap();
    assert_eq!(
        (&card.title[..], card.title_follows_thread),
        ("Fix the login bug", false)
    );
}

#[test]
fn keep_card_title() {
    let board = linear_board(None);
    let card = linked(
        &local_card(&board),
        &detail(),
        &board,
        false,
        |_| 0.0,
        now(),
        &UTC,
    )
    .unwrap();
    assert_eq!(
        (&card.title[..], card.title_follows_thread),
        ("My session", true)
    );
    assert!(!card.dirty);
}

#[test]
fn a_card_that_cant_be_linked_says_why() {
    let board = linear_board(None);
    let card = link_card(&local_card(&board), &detail(), &board).unwrap();
    let again = link_card(&card, &detail(), &board).unwrap_err().to_string();
    assert_eq!(again, "This card is already linked to ENG-42.");
    let mut design = detail();
    design.team.id = "design".into();
    design.team.name = "Design".to_owned();
    let refused = link_card(&local_card(&board), &design, &board).unwrap_err();
    assert!(refused.to_string().contains("is in team Design"));
    let board = linear_board(Some("p1"));
    let refused = link_card(&local_card(&board), &detail(), &board).unwrap_err();
    assert!(
        refused
            .to_string()
            .contains("isn't in this board's project")
    );
    let home = personal_board("Home");
    let refused = link_card(&local_card(&home), &detail(), &home);
    assert_eq!(refused, Err(ImportError::NotALinearBoard));
}

#[test]
fn a_reference_on_a_personal_board_keeps_the_cards_details() {
    let board = personal_board("Misc");
    let mut card = local_card(&board);
    card.local_only = false;
    let linked = referenced(&card, &detail(), false, now()).unwrap();
    assert_eq!(linked.linear_issue().unwrap().identifier, "ENG-42");
    let unlinked = Card {
        imported_from: None,
        ..linked
    };
    assert_eq!(unlinked, card);
    let titled = referenced(&card, &detail(), true, now()).unwrap();
    assert_eq!(
        (&titled.title[..], titled.title_follows_thread),
        ("Fix the login bug", false)
    );
    assert_eq!(titled.notes, "the prompt");
}

#[test]
fn syncing_board_lookup() {
    let board = |id: u8, name: &str, team: &str, project: Option<&str>| {
        let mut board = linear_board(project);
        board.id = BoardId::from_bytes([id; 16]);
        name.clone_into(&mut board.name);
        board.linear.as_mut().unwrap().team_id = team.into();
        board
    };
    let boards = [
        personal_board("Misc"),
        board(1, "Design", "design", None),
        board(2, "Platform", "t", None),
        board(3, "Infra", "t", Some("p1")),
        board(4, "Other", "t", Some("p2")),
    ];
    let find = |project: Option<&str>, boards: &[Board]| {
        let issue = IssueDetail {
            project: project.map(Into::into),
            ..detail()
        };
        syncing_board(&issue, boards).map(|b| b.name.clone())
    };
    assert_eq!(find(None, &boards).as_deref(), Some("Platform"));
    assert_eq!(find(Some("p1"), &boards).as_deref(), Some("Infra"));
    assert_eq!(find(Some("p3"), &boards).as_deref(), Some("Platform"));
    assert_eq!(find(Some("p1"), &boards[4..]), None);
    assert_eq!(find(None, &boards[..2]), None);
}

#[test]
fn search_hit_scope() {
    let link = link(Some("p1"));
    let fits = |team: Option<&str>, project: Option<&str>| {
        let hit = IssueHit {
            id: "i".into(),
            identifier: "ENG-1".to_owned(),
            title: "x".to_owned(),
            state: None,
            team: team.map(Into::into),
            project: project.map(Into::into),
        };
        in_scope(&hit, &link)
    };
    assert!(fits(Some("t"), Some("p1")));
    assert!(!fits(Some("other"), Some("p1")));
    assert!(!fits(Some("t"), Some("p2")));
    assert!(!fits(Some("t"), None));
    assert!(fits(None, None));
}

#[test]
fn a_saved_card_without_an_import_still_decodes() {
    let mut card = local_card(&personal_board("Misc"));
    let saved = serde_json::to_string(&card).unwrap();
    assert!(!saved.contains("importedFrom"));
    let read: Card = serde_json::from_str(&saved).unwrap();
    assert_eq!(read, card);
    assert_eq!(read.linear_issue(), None);

    card = referenced(&card, &detail(), false, now()).unwrap();
    let read: Card = serde_json::from_str(&serde_json::to_string(&card).unwrap()).unwrap();
    assert_eq!(read.linear_issue().unwrap().identifier, "ENG-42");
}

#[test]
fn an_imported_sub_issue_names_its_parent() {
    let board = personal_board("P");
    let mut issue = detail();
    assert_eq!(import(&issue, &board).unwrap().parent_identifier, None);
    issue.parent = Some(Parent {
        identifier: "ENG-1".to_owned(),
    });
    let card = import(&issue, &board).unwrap();
    assert_eq!(card.parent_identifier.as_deref(), Some("ENG-1"));
}
