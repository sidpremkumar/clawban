//! What is written on a review board and not sent.

use super::*;
use crate::screens::pr_review::state::Pull;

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
    rig.update(|app, _| app.reviews_mut().chat.question = typed());
    assert!(rig.app().has_open_draft());
    rig.update(|app, _| app.reviews_mut().chat.question = TextEdit::default());

    rig.update(AppState::open_review_settings);
    assert!(!rig.app().has_open_draft(), "nothing is changed in it yet");
    rig.update(|app, _| app.board_form().searches = typed());
    assert!(rig.app().has_open_draft());
}
