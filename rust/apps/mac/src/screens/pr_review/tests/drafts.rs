//! What is written on a review board and not sent, and what goes when its pull request leaves the queue.

use clawban_domain::ids::BoardId;
use clawban_engine::events::Change;

use super::chat::{elsewhere, write_question};
use super::*;
use crate::screens::pr_review::github::Reads;
use crate::screens::pr_review::state::Pull;
use crate::shell::command::Command;

/// An update that nobody asked for waits for each of these.
#[test]
fn what_is_written_about_a_pull_request_is_a_draft() {
    let mut rig = open();
    let typed = || TextEdit::new("Half a thought");
    assert!(!rig.app().has_open_draft());
    let writes: [fn(&mut Pull, TextEdit); 3] = [
        |pull, typed| pull.comment = typed,
        |pull, typed| pull.form.summary = typed,
        |pull, typed| pull.reply = Some(("thread".to_owned(), typed)),
    ];
    for write in writes {
        rig.update(|app, _| write(app.pull_mut(&pr(37)), typed()));
        assert!(rig.app().has_open_draft());
        rig.update(|app, _| write(app.pull_mut(&pr(37)), TextEdit::default()));
        assert!(!rig.app().has_open_draft());
    }
    write_question(&mut rig, "Half a thought");
    assert!(rig.app().has_open_draft());
    write_question(&mut rig, "");

    rig.update(AppState::open_review_settings);
    assert!(!rig.app().has_open_draft(), "nothing is changed in it yet");
    rig.update(|app, _| app.board_form().searches = typed());
    assert!(rig.app().has_open_draft());
}

/// Once its board is gone nobody can go back to a question, so an update doesn't wait for it.
#[test]
fn a_question_is_a_draft_while_its_board_is_there() {
    let mut rig = open();
    let board = rig.app().selected.unwrap();
    write_question(&mut rig, "Half a thought");
    let other = elsewhere(&mut rig, true);
    rig.run(Command::OpenBoard(other));
    assert!(rig.app().has_open_draft(), "it is kept for its board");
    rig.update(|app, tx| {
        app.apply(BoardCommand::Delete(board), tx);
    });
    assert!(!rig.app().has_open_draft());
}

/// Writes a comment on a pull request that was opened, and leaves it unsent.
fn comment_on(rig: &mut Rig, number: u64) {
    rig.update(|app, _| app.pull_mut(&pr(number)).comment = TextEdit::new("Not sent yet"));
    assert!(rig.app().has_open_draft());
}

fn delete(rig: &mut Rig, board: BoardId) {
    rig.update(|app, tx| {
        app.apply(BoardCommand::Delete(board), tx).unwrap();
    });
}

/// Nobody can go back to a comment once its board is gone, so an update doesn't wait for it.
#[test]
fn a_comment_goes_with_its_deleted_board() {
    // The one on show, and one that was opened before it.
    for number in [37, 43] {
        let mut rig = opened(&[43, 37]);
        let board = shown(&rig).board;
        comment_on(&mut rig, number);
        delete(&mut rig, board);
        assert!(!rig.app().has_open_draft(), "{number}");
        rig.update(|app, tx| app.changed(&Change::BoardsChanged, tx));
        assert!(!is_kept(&rig, number), "{number}");
    }
}

#[test]
fn a_comment_goes_when_its_board_stops_being_for_reviews() {
    for number in [37, 43] {
        let mut rig = opened(&[43, 37]);
        let board = shown(&rig).board;
        comment_on(&mut rig, number);
        rig.update(AppState::stop_reviewing);
        assert!(!rig.app().has_open_draft(), "{number}");
        rig.update(|app, tx| app.changed(&Change::BoardChanged(board), tx));
        assert!(!is_kept(&rig, number), "{number}");
    }
}

/// It can still be sent there, also when another board is on show or goes, and when the pull request left the queue.
#[test]
fn a_comment_on_a_living_review_board_is_kept_and_holds_an_update_back() {
    let mut rig = opened(&[43, 37]);
    let board = shown(&rig).board;
    comment_on(&mut rig, 43);
    read_queue_from(&mut rig, Bent::EmptyQueue);
    let other = elsewhere(&mut rig, true);
    rig.run(Command::OpenBoard(other));
    settle(&mut rig);
    let is_safe = |rig: &Rig| {
        let pull = rig.app().pull(&pr(43));
        pull.is_some_and(|pull| pull.comment.text == "Not sent yet") && rig.app().has_open_draft()
    };
    assert!(is_safe(&rig), "another board is on show");
    delete(&mut rig, other);
    rig.update(|app, tx| app.changed(&Change::BoardsChanged, tx));
    assert!(is_safe(&rig), "another board is gone");
    delete(&mut rig, board);
    rig.update(|app, tx| app.changed(&Change::BoardsChanged, tx));
    assert!(!is_kept(&rig, 43) && !rig.app().has_open_draft());
}

/// A pull request has one comment field, whichever of its boards it is opened on.
#[test]
fn a_comment_on_a_pull_request_of_two_boards_lives_as_long_as_either() {
    let mut rig = opened(&[43]);
    let first = shown(&rig).board;
    comment_on(&mut rig, 43);
    let second = elsewhere(&mut rig, true);
    rig.run(Command::OpenBoard(second));
    settle(&mut rig);
    // It was never opened on the second board, which lists it.
    assert_ne!(on_show(&rig), pr(43));
    delete(&mut rig, first);
    assert!(rig.app().has_open_draft());
    rig.update(|app, tx| app.changed(&Change::BoardsChanged, tx));
    assert!(is_kept(&rig, 43) && rig.app().has_open_draft());

    // Opened there, it stays when it leaves that board's queue too.
    rig.update(|app, tx| app.show_pull(&pr(43), tx));
    rig.update(|app, tx| app.show_pull(&pr(37), tx));
    read_queue_from(&mut rig, Bent::EmptyQueue);
    assert!(is_kept(&rig, 43) && rig.app().has_open_draft());
    delete(&mut rig, second);
    assert!(!rig.app().has_open_draft());
}

/// Turned on again, or brought back, a board starts without the sheet and the question it had.
#[test]
fn a_board_that_stops_being_for_reviews_forgets_its_sheet_and_questions() {
    let (rig, _) = live_rig();
    let mut rig = scene_on(rig, "pr_review/open");
    link_project(&mut rig);
    let board = rig.app().selected.unwrap();
    let other = elsewhere(&mut rig, true);
    let about = pr(37);
    // One sheet and one question on each board.
    let fill = |rig: &mut Rig, on| {
        rig.run(Command::OpenBoard(on));
        rig.update(AppState::open_review_settings);
        rig.update(|app, _| {
            let chat = &mut app.reviews_mut().chat;
            chat.asking_mut(on, &about).question = TextEdit::new("Is it safe?");
        });
    };
    fill(&mut rig, other);
    fill(&mut rig, board);
    let kept = |rig: &Rig, on| {
        let reviews = rig.app().reviews().unwrap();
        let question = reviews.chat.asking(on, &pr(37)).is_some();
        [reviews.sheets.contains_key(&Some(on)), question]
    };
    assert_eq!(kept(&rig, board), [true; 2]);

    // A start that fails after that leaves nothing behind either.
    let held = rig.hold_back();
    rig.update(|app, tx| app.start_review_chat("What are the risks?", tx));
    rig.update(AppState::stop_reviewing);
    rig.update(|app, tx| app.changed(&Change::BoardChanged(board), tx));
    assert_eq!(kept(&rig, board), [false; 2]);
    held.catch_up();
    rig.frames();
    assert_eq!(kept(&rig, board), [false; 2]);
    assert_eq!(kept(&rig, other), [true; 2]);

    rig.update(|app, tx| {
        app.apply_in_background(BoardCommand::Delete(other), tx);
    });
    held.catch_up();
    rig.frames();
    rig.update(|app, tx| app.changed(&Change::BoardsChanged, tx));
    assert_eq!(kept(&rig, other), [false; 2]);
}

/// Opens these one after the other, so that what was read of each is kept.
fn opened(numbers: &[u64]) -> Rig {
    let mut rig = open();
    for number in numbers {
        let next = pr(*number);
        rig.update(|app, tx| app.show_pull(&next, tx));
    }
    rig
}

fn read_queue_from(rig: &mut Rig, source: Bent) {
    rig.update(|app, tx| {
        app.reviews_mut().source = Some(Arc::new(source));
        app.read_queue(true, tx);
    });
}

fn is_kept(rig: &Rig, number: u64) -> bool {
    rig.app().pull(&pr(number)).is_some()
}

#[test]
fn one_that_left_the_queue_is_let_go_of_with_its_diffs() {
    let mut rig = opened(&[36, 43, 37]);
    assert!(!rig.app().pull(&pr(43)).unwrap().diffs.is_empty());
    rig.update(|app, tx| app.read_queue(true, tx));
    assert!(
        [36, 37, 43].iter().all(|n| is_kept(&rig, *n)),
        "still there"
    );
    read_queue_from(&mut rig, Bent::NoQueue);
    assert!(is_kept(&rig, 43), "a read that failed says nothing");

    read_queue_from(&mut rig, Bent::EmptyQueue);
    assert!(!is_kept(&rig, 36) && !is_kept(&rig, 43));
    assert_eq!(on_show(&rig), pr(37));
    assert!(pull(&rig).detail.is_some(), "the one on show stays");
}

#[test]
fn what_the_user_wrote_is_never_let_go_of() {
    let mut rig = opened(&[36, 43, 37]);
    rig.update(|app, _| app.pull_mut(&pr(43)).comment = TextEdit::new("Not sent yet"));
    read_queue_from(&mut rig, Bent::EmptyQueue);
    assert!(!is_kept(&rig, 36));
    let kept = rig.app().pull(&pr(43)).unwrap();
    assert_eq!(kept.comment.text, "Not sent yet");

    rig.update(|app, _| app.pull_mut(&pr(43)).comment = TextEdit::default());
    rig.update(|app, tx| app.read_queue(true, tx));
    assert!(!is_kept(&rig, 43), "once it is sent, it goes");
}

#[test]
fn a_deleted_board_takes_its_queue_and_pull_requests_with_it() {
    let mut rig = opened(&[36, 43, 37]);
    let board = shown(&rig).board;
    let kept = |rig: &Rig| {
        let has_queue = rig.app().reviews().unwrap().queues.contains_key(&board);
        has_queue || [36, 43, 37].iter().any(|n| is_kept(rig, *n))
    };
    assert!(kept(&rig));
    rig.update(|app, tx| {
        app.apply(BoardCommand::Delete(board), tx).unwrap();
        app.changed(&Change::BoardsChanged, tx);
    });
    assert!(!kept(&rig));

    // An answer that was on its way.
    let late = Bent::EmptyQueue.queue(&[], &[]);
    rig.update(|app, tx| app.hear_queue(board, late, tx));
    assert!(!kept(&rig));
}
