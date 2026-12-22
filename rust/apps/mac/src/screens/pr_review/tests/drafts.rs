//! What is written on a review board and not sent.

use super::chat::{elsewhere, write_question};
use super::*;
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
