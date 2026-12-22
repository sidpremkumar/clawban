//! What is written on a review board and not sent, and what goes when its pull request leaves the queue.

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
