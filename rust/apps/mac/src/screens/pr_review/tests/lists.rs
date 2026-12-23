//! The queue on the left: what it shows, and how often that is made.

use std::rc::Rc;

use clawban_domain::time::Span;
use clawban_integrations::github::review::PrSummary;

use super::*;
use crate::shell::command::{Command, ZoomStep};

/// The lines of the demo's queue: two repos and five pull requests.
const LINES: usize = 7;
/// The first one GitHub names.
const FIRST: u64 = 37;

/// The queue as a screen reader hears it, top to bottom.
fn listed(rig: &mut Rig) -> Vec<String> {
    settle(rig);
    let elements = rig.rt.elements();
    let of = elements.iter().filter(|e| {
        let key = e.key.as_deref().unwrap_or_default();
        key.starts_with("review-row-") || key.starts_with("review-repo-")
    });
    of.filter_map(|e| e.accessible_name.clone()).collect()
}

/// How often the queue was made while `act` ran and in the redraws after it, and how many lines were built.
fn redone(rig: &mut Rig, act: impl FnOnce(&mut Rig)) -> (u64, usize) {
    let so_far = |rig: &Rig| {
        let lists = &rig.app().reviews().unwrap().lists;
        (lists.count(), lists.built.get())
    };
    let before = so_far(rig);
    act(rig);
    rig.redraw();
    let now = so_far(rig);
    (now.0 - before.0, now.1 - before.1)
}

/// Changes what the queue says of its first pull request.
fn change_first(rig: &mut Rig, change: impl FnOnce(&mut PrSummary)) {
    let board = shown(rig).board;
    rig.update(|app, _| {
        let queue = app.reviews_mut().queues.get_mut(&board).unwrap();
        let prs = Rc::make_mut(&mut queue.prs);
        change(prs.iter_mut().find(|each| each.id == pr(37)).unwrap());
    });
}

#[test]
fn the_queue_is_this_in_this_order() {
    let mut rig = open();
    let all = [
        "demo/trailhead, 4 pull requests",
        "Pull request #37, Undo deleting a trip, by ada, CI: passing",
        "Pull request #36, Save a search and run it again, by grace, CI: failing",
        "Pull request #43, Update the map tiles library, by margaret, draft, CI: pending",
        "Pull request #38, Ask before deleting a trip, by linus, approved, CI: passing",
        "demo/trailhead-docs, 1 pull request",
        "Pull request #12, Explain how grades are worked out, by grace, CI: passing",
    ];
    assert_eq!(listed(&mut rig), all);
    rig.click("review-repo-demo/trailhead");
    assert_eq!(listed(&mut rig), [all[0], all[5], all[6]]);
}

#[test]
fn a_redraw_makes_no_queue_again() {
    let mut rig = open();
    rig.click(&row_key(&pr(37)));
    settle(&mut rig);
    assert_eq!(redone(&mut rig, |_| {}), (0, 0), "drawn again");
    let zoom = |rig: &mut Rig| rig.run(Command::Zoom(ZoomStep::Bigger));
    assert_eq!(redone(&mut rig, zoom), (0, LINES), "another look");
    // The board says which one is selected.
    let down = |rig: &mut Rig| rig.key(Key::Down, NONE);
    let (_, built) = redone(&mut rig, down);
    assert_eq!(built, 2, "the row left and the next");
    rig.click(SEARCH);
    let typed = |rig: &mut Rig| rig.rt.paste("search");
    assert_eq!(redone(&mut rig, typed), (1, 2), "a search");
    assert_eq!(listed(&mut rig).len(), 2);
}

/// With nothing picked, the first of the queue is on show, whatever the search leaves.
#[test]
fn a_redraw_looks_for_no_first_pull_request_again() {
    let mut rig = open();
    let board = shown(&rig).board;
    rig.update(|app, tx| app.edit_review_on(board, ReviewEdit::Selected(None), tx));
    settle(&mut rig);
    let on_show = |rig: &Rig| rig.app().review_pull(&shown(rig));
    let filtered = |rig: &Rig| rig.app().reviews().unwrap().lists.filtered.get();
    let before = filtered(&rig);
    assert_eq!(redone(&mut rig, |_| {}), (0, 0));
    assert_eq!(filtered(&rig), before);
    assert_eq!(on_show(&rig), Some(pr(FIRST)));

    rig.click(SEARCH);
    rig.rt.paste("grades");
    rig.redraw();
    assert_eq!(on_show(&rig), Some(pr(FIRST)));
    rig.update(|app, tx| app.hide_pull(&pr(FIRST), tx));
    let next = rig.app().review_queue(&shown(&rig))[0].id.clone();
    assert_ne!(next, pr(FIRST));
    assert_eq!(on_show(&rig), Some(next));
}

#[test]
fn a_row_shows_what_changed_behind_it() {
    let mut rig = open();
    let retitle = |rig: &mut Rig| change_first(rig, |pr| "Zeppelin".clone_into(&mut pr.title));
    assert_eq!(redone(&mut rig, retitle), (1, 1), "GitHub");
    assert!(listed(&mut rig)[1].contains("Zeppelin"));

    let now = rig.app().now();
    change_first(&mut rig, |pr| pr.updated_at = Some(now));
    rig.redraw();
    let wait = |minutes| move |rig: &mut Rig| rig.fakes().clock.advance(Span::minutes(minutes));
    assert_eq!(redone(&mut rig, wait(5)), (0, 1), "five minutes on");
    assert!(has(&rig, "5m"));
    let seconds = |rig: &mut Rig| rig.fakes().clock.advance(Span::seconds(30));
    assert_eq!(redone(&mut rig, seconds), (0, 0), "still five");
}

#[test]
fn a_dragged_repo_marks_only_where_it_lands() {
    let mut rig = open();
    let over = |rig: &mut Rig| {
        rig.update(|app, _| app.reviews_mut().drop_on = Some("demo/trailhead".to_owned()));
    };
    assert_eq!(redone(&mut rig, over), (0, 1));
}

/// What the tree of changed files lists, top to bottom.
fn tree(rig: &Rig) -> Vec<String> {
    let elements = rig.rt.elements();
    let rows = elements.iter().filter(|e| e.role == "treeitem");
    rows.filter_map(|e| e.accessible_name.clone()).collect()
}

/// How often the tree was built, and the files under each folder listed.
fn trees(rig: &Rig) -> [u64; 2] {
    pull(rig).tree.counts()
}

#[test]
fn a_redraw_builds_no_tree_of_files_again() {
    let mut rig = scene("pr_review/files");
    let (all, before) = (tree(&rig), trees(&rig));
    assert!(all.len() > 2);
    rig.redraw();
    assert_eq!(trees(&rig), before, "drawn again");

    let last = pull(&rig).files.last().unwrap().path.clone();
    let on = on_show(&rig);
    rig.update(|app, _| app.pull_mut(&on).filter = TextEdit::new(&last));
    rig.redraw();
    assert_eq!(trees(&rig), [before[0] + 1, before[1]], "a filter");
    let found = tree(&rig);
    assert!(found.len() < all.len());
    assert!(found.iter().any(|row| row.starts_with(&last)));

    // GitHub has one file less.
    rig.update(|app, _| {
        let pull = app.pull_mut(&on);
        pull.filter = TextEdit::default();
        Arc::make_mut(&mut pull.files).pop();
    });
    assert!(!tree(&rig).iter().any(|row| row.starts_with(&last)));
}

#[test]
fn a_folder_counts_the_files_that_are_viewed() {
    let mut rig = scene("pr_review/files");
    let folder = |rig: &Rig| {
        let rows = tree(rig).into_iter();
        rows.filter(|row| row.ends_with(" viewed") && row.contains(" of "))
            .collect::<Vec<_>>()
    };
    let before = folder(&rig);
    let path = pull(&rig).files[0].path.clone();
    let (made, built) = (trees(&rig), path.contains('/'));
    assert!(built, "the scene's files are in folders");
    rig.update(|app, tx| app.toggle_viewed(&path, tx));
    assert_ne!(folder(&rig), before);
    assert_eq!(trees(&rig), made, "no file changed");
}
