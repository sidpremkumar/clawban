use clawban_domain::ids::{BoardId, SectionId};

use crate::command::{BoardCommand, CommandError, Made, SectionCommand};
use crate::events::Change;
use crate::testing::{Rig, changes};

fn add(rig: &Rig, name: &str) -> SectionId {
    match rig
        .run(SectionCommand::Add {
            name: name.to_owned(),
        })
        .made
    {
        Made::Section(id) => id,
        other => panic!("{other:?}"),
    }
}

fn names(rig: &Rig) -> Vec<String> {
    let view = rig.view();
    let sections = view.sections().into_iter();
    sections.map(|s| s.name.clone()).collect()
}

fn on(rig: &Rig, section: SectionId) -> Vec<BoardId> {
    let sections = rig.view().board_list().sections;
    let found = sections.into_iter().find(|(id, _)| *id == section);
    found.unwrap().1
}

#[test]
fn sections_group_boards_and_deleting_one_returns_them() {
    let rig = Rig::new();
    let [a, b] = ["A", "B"].map(|n| rig.personal(n));
    let section = add(&rig, "Daily");
    rig.heard();
    rig.run(SectionCommand::File {
        board: b,
        section: Some(section),
    });
    assert!(changes(&rig.heard()).contains(&Change::BoardsChanged));
    assert_eq!(rig.view().board_list().personal, [a]);
    assert_eq!(on(&rig, section), [b]);
    let name = " Today ".to_owned();
    rig.run(SectionCommand::Rename { section, name });
    assert_eq!(names(&rig), ["Today"]);
    rig.run(SectionCommand::Delete(section));
    assert_eq!(rig.view().board_list().personal, [a, b]);
    assert_eq!(names(&rig), [""; 0]);
}

#[test]
fn boards_move_between_sections_and_sections_are_reordered() {
    let rig = Rig::new();
    let [a, b] = ["A", "B"].map(|n| rig.personal(n));
    let [one, two] = ["One", "Two"].map(|n| add(&rig, n));
    let place = |board, section, before| {
        rig.run(SectionCommand::PlaceBoard {
            board,
            section,
            before,
        });
    };
    place(a, Some(one), None);
    place(b, Some(one), Some(a));
    assert_eq!(on(&rig, one), [b, a]);
    place(a, None, None);
    assert_eq!(on(&rig, one), [b]);
    assert_eq!(rig.view().board_list().personal, [a]);
    let shift = |section, before| rig.run(SectionCommand::Move { section, before });
    shift(two, Some(one));
    assert_eq!(names(&rig), ["Two", "One"]);
    shift(two, None);
    assert_eq!(names(&rig), ["One", "Two"]);
    assert_eq!(shift(two, Some(two)).changes, []);
}

#[test]
fn a_section_that_is_gone_or_has_no_name_is_refused() {
    let rig = Rig::new();
    let board = rig.personal("A");
    let gone = SectionId::from_bytes([1; 16]);
    let named = |name: &str| SectionCommand::Add {
        name: name.to_owned(),
    };
    assert!(matches!(rig.refuse(named(" ")), CommandError::NoName));
    for command in [
        SectionCommand::Rename {
            section: gone,
            name: "x".to_owned(),
        },
        SectionCommand::Delete(gone),
        SectionCommand::Move {
            section: gone,
            before: None,
        },
        SectionCommand::PlaceBoard {
            board,
            section: Some(gone),
            before: None,
        },
        SectionCommand::File {
            board,
            section: Some(gone),
        },
    ] {
        assert!(matches!(rig.refuse(command), CommandError::SectionGone));
    }
}

#[test]
fn completed_boards_leave_their_group() {
    let rig = Rig::new();
    let [a, b] = ["A", "B"].map(|n| rig.personal(n));
    let work = add(&rig, "Work");
    rig.run(SectionCommand::File {
        board: b,
        section: Some(work),
    });
    assert_eq!(rig.view().board_list().completed, []);
    rig.heard();
    rig.run(BoardCommand::SetCompleted(a, true));
    assert!(changes(&rig.heard()).contains(&Change::BoardsChanged));
    rig.fakes
        .clock
        .advance(clawban_domain::time::Span::seconds(1));
    rig.run(BoardCommand::SetCompleted(b, true));
    let list = rig.view().board_list();
    assert_eq!((list.personal, on(&rig, work)), (vec![], vec![]));
    assert_eq!(list.completed, [b, a], "the latest first");
    rig.run(BoardCommand::SetCompleted(b, false));
    assert_eq!(on(&rig, work), [b], "back in its section");
    assert_eq!(rig.view().board_list().completed, [a]);
}
