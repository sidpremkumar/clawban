//! From `DueTodayTests`: the rules. When to look, and starting the captain, are the engine's.

use clawban_domain::card::Priority;

use super::*;
use crate::linear::dates::UTC;
use crate::linear::fixtures::{detail, ids, now, personal_board, state};

const DAY: &str = "2026-12-10";

fn issue(number: u8, priority: Priority) -> IssueDetail {
    IssueDetail {
        id: LinearIssueId::new(number.to_string()),
        identifier: format!("ENG-{number}"),
        priority,
        state: state("s", "Todo", LinearStateKind::Unstarted).state,
        ..detail()
    }
}

fn due(issues: &[IssueDetail]) -> Due {
    Due {
        issues: issues.to_vec(),
        states: BTreeMap::new(),
    }
}

fn request(day: &str) -> Request {
    Request::new(day.parse().unwrap())
}

fn run(request: &Request, due: &Due, boards: &[Board], cards: &[Card]) -> Refreshed {
    refresh(request, due, boards, cards, &mut ids(), now(), &UTC).unwrap()
}

fn t3() -> T3Workspace {
    let json = r#"{"projectID":"p","projectTitle":"P","workspaceRoot":"/tmp/p"}"#;
    serde_json::from_str(json).unwrap()
}

fn misc() -> Board {
    let mut misc = personal_board("Misc");
    misc.t3 = Some(t3());
    misc
}

fn identifiers(cards: &[Card]) -> Vec<&str> {
    let links = cards.iter().filter_map(Card::linear_issue);
    links.map(|l| &l.identifier[..]).collect()
}

#[test]
fn new_board_copies_linear_states_and_places_cards_by_state() {
    use LinearStateKind::{Canceled, Completed, Started, Unstarted};
    let mut in_review = issue(7, Priority::None);
    in_review.state = state("s3", "In Review", Started).state;
    let mut due = due(&[issue(1, Priority::None), in_review]);
    let mut states = vec![
        state("s5", "Done", Completed),
        state("s1", "Todo", Unstarted),
        state("s3", "In Review", Started),
        state("s2", "In Progress", Started),
        state("s6", "Canceled", Canceled),
    ];
    states[2].position = 1.0;
    due.states.insert("t".into(), states);
    // A second team's states of the same names add no columns, only a colour that was missing.
    let mut todo = state("x1", "todo", Unstarted);
    todo.color = clawban_domain::color::HexColor::parse("#123456");
    due.states.insert("u".into(), vec![todo]);

    let out = run(&request(DAY), &due, &[], &[]);
    let columns = &out.board.columns;
    let names: Vec<_> = columns.iter().map(|c| &c.name[..]).collect();
    assert_eq!(
        names,
        ["Todo", "In Progress", "In Review", "Done", "Canceled"]
    );
    assert!(columns[4].hidden && columns[0].color_from_linear);
    assert_eq!(out.added[0].column_id, columns[0].id);
    assert_eq!(out.added[1].column_id, columns[2].id);
}

#[test]
fn no_states_keeps_personal_columns() {
    let out = run(&request(DAY), &due(&[issue(1, Priority::None)]), &[], &[]);
    let names: Vec<_> = out.board.columns.iter().map(|c| &c.name[..]).collect();
    assert_eq!(names, ["To Do", "Doing", "Done"]);
}

#[test]
fn a_deleted_ticket_stays_off_top_ups_and_resync_brings_it_back() {
    let mut issues: Vec<_> = (1..=3).map(|n| issue(n, Priority::None)).collect();
    let first = run(&request(DAY), &due(&issues), &[], &[]);
    let (mut board, mut cards) = (first.board, first.added);
    // The user deletes ENG-2.
    cards.remove(1);
    board.due_today.as_mut().unwrap().dismissed_issue_ids = vec!["2".into()];

    let boards = [board.clone()];
    assert!(
        run(&request(DAY), &due(&issues), &boards, &cards)
            .added
            .is_empty()
    );

    issues.push(issue(4, Priority::None));
    let missing = missing(&board, &cards, issues.clone());
    let found: Vec<_> = missing
        .iter()
        .map(|m| (&m.issue.identifier[..], m.was_removed))
        .collect();
    assert_eq!(found, [("ENG-2", true), ("ENG-4", false)]);

    let chosen = [missing[0].issue.clone()];
    let back = add(
        &mut board,
        &cards,
        &chosen,
        Take::Chosen,
        &mut ids(),
        now(),
        &UTC,
    );
    assert_eq!(identifiers(&back), ["ENG-2"]);
    assert!(
        board
            .due_today
            .as_ref()
            .unwrap()
            .dismissed_issue_ids
            .is_empty()
    );
    cards.extend(back);
    let top_up = run(&request(DAY), &due(&issues), &[board], &cards);
    assert_eq!(identifiers(&top_up.added), ["ENG-4"]);
    assert_eq!(top_up.summary(), "Added 1 new tickets.");
}

#[test]
fn builds_a_board_most_urgent_first_then_tops_up_without_duplicates() {
    let mut issues = vec![
        issue(2, Priority::Medium),
        issue(1, Priority::Urgent),
        issue(3, Priority::None),
    ];
    let first = run(&request(DAY), &due(&issues), &[], &[]);
    assert!(first.was_created && first.board.linear.is_none());
    assert_eq!(first.board.due_today.as_ref().unwrap().day, DAY);
    assert_eq!(identifiers(&first.added), ["ENG-1", "ENG-2", "ENG-3"]);
    assert!(first.added.is_sorted_by(|a, b| a.sort_order < b.sort_order));
    assert_eq!(first.summary(), "Built Due Thu, Dec 10 with 3 tickets.");

    issues.push(issue(4, Priority::High));
    let second = run(&request(DAY), &due(&issues), &[first.board], &first.added);
    assert!(!second.was_created);
    assert_eq!(
        (identifiers(&second.added), second.total),
        (vec!["ENG-4"], 4)
    );
    assert!(second.added[0].sort_order > first.added[2].sort_order);
}

#[test]
fn nothing_due_makes_no_board() {
    let none = Due::default();
    let refused = refresh(&request(DAY), &none, &[], &[], &mut ids(), now(), &UTC);
    assert_eq!(refused.unwrap_err(), DueTodayError::NothingDue);
}

#[test]
fn a_captain_starts_only_for_a_new_board_with_instructions_and_a_project() {
    let due = due(&[issue(1, Priority::None)]);
    let instructed = Request {
        instructions: Some(" Triage by urgency. ".to_owned()),
        ..request(DAY)
    };
    let first = run(&instructed, &due, &[misc()], &[]);
    assert_eq!(
        first.board.captain_instructions.as_deref(),
        Some("Triage by urgency.")
    );
    assert_eq!(first.board.t3, Some(t3()));
    assert!(first.wants_captain());
    let again = run(&instructed, &due, &[misc(), first.board], &first.added);
    assert!(!again.wants_captain());
    assert!(!run(&instructed, &due, &[], &[]).wants_captain());
}

#[test]
fn no_instructions_means_no_captain() {
    let due = due(&[issue(1, Priority::None)]);
    assert!(!run(&request(DAY), &due, &[misc()], &[]).wants_captain());
}

#[test]
fn a_new_day_inherits_models_and_keeps_the_picked_ones() {
    let model = |name: &str| {
        Some(ThreadModel {
            provider: "codex".to_owned(),
            model: name.to_owned(),
        })
    };
    let mut misc = misc();
    misc.models = Some(ByRole {
        captain: model("a"),
        minion: None,
        agent: model("a"),
    });
    let picked = Request {
        models: ByRole {
            agent: model("b"),
            ..ByRole::default()
        },
        ..request(DAY)
    };
    let out = run(&picked, &due(&[issue(1, Priority::None)]), &[misc], &[]);
    let models = out.board.models.unwrap();
    assert_eq!((models.captain, models.agent), (model("a"), model("b")));
}

#[test]
fn a_new_day_makes_a_new_board() {
    let due = due(&[issue(1, Priority::None)]);
    let first = run(&request(DAY), &due, &[], &[]);
    let boards = [first.board];
    assert!(run(&request("2026-12-11"), &due, &boards, &first.added).was_created);
}

#[test]
fn a_due_day_board_can_be_named_and_given_another_day() {
    let named = Request {
        name: Some("Friday push".to_owned()),
        ..request("2026-12-12")
    };
    let out = run(&named, &due(&[issue(9, Priority::High)]), &[], &[]);
    assert_eq!(out.board.name, "Friday push");
    assert_eq!(out.board.due_today.unwrap().day, "2026-12-12");
}

#[test]
fn a_new_day_board_is_named_for_its_day_with_the_calendar_emoji() {
    let board = new_board(&request(DAY), &BTreeMap::new(), &[], &mut ids(), now());
    assert_eq!(board.name, "Due Thu, Dec 10");
    assert_eq!(board.icon, Some(BoardIcon::Emoji("📅".to_owned())));
    assert_eq!(board_name("not a day"), "Due Today");
}
