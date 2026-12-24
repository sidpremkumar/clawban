//! Nothing asks GitHub for a window that nobody can see.

use std::sync::atomic::{AtomicUsize, Ordering};

use clawban_domain::pr::ids::RepoId;
use clawban_integrations::github::GhError;
use clawban_integrations::github::pr::Listed;
use clawban_integrations::github::review::linear::LinearReview;
use clawban_integrations::github::review::queue::Queue;
use clawban_integrations::github::review::{ChangedFile, Person, PrDetail};

use super::super::github::Reads;
use super::*;

/// The demo's, and how often each was asked for.
#[derive(Default)]
struct Counted {
    queues: AtomicUsize,
    details: AtomicUsize,
    files: AtomicUsize,
}

impl Counted {
    fn asked(&self) -> [usize; 3] {
        [&self.queues, &self.details, &self.files].map(|count| count.load(Ordering::SeqCst))
    }
}

impl Reads for Counted {
    fn queue(&self, searches: &[String], pinned: &[PrId]) -> Result<Queue, GhError> {
        self.queues.fetch_add(1, Ordering::SeqCst);
        Demo.queue(searches, pinned)
    }

    fn detail(&self, pr: &PrId) -> Result<PrDetail, GhError> {
        self.details.fetch_add(1, Ordering::SeqCst);
        Demo.detail(pr)
    }

    fn files(&self, pr: &PrId) -> Result<Listed<ChangedFile>, GhError> {
        self.files.fetch_add(1, Ordering::SeqCst);
        Demo.files(pr)
    }

    fn people(&self, repo: &RepoId) -> Result<Vec<Person>, GhError> {
        Demo.people(repo)
    }

    fn linear_pull(&self, link: &LinearReview) -> Result<PrId, GhError> {
        Demo.linear_pull(link)
    }
}

fn counted() -> (Rig, Arc<Counted>) {
    let mut rig = open();
    let counted = Arc::new(Counted::default());
    let source = counted.clone();
    rig.update(|app, _| app.reviews_mut().source = Some(source));
    (rig, counted)
}

fn show(rig: &mut Rig, is_visible: bool) {
    rig.update(|app, tx| app.show_window(is_visible, tx));
}

/// So many seconds on the window's clock, without ticking headless spinners 30 times per virtual second.
fn pass(rig: &mut Rig, seconds: usize) {
    let mut remaining = seconds;
    while remaining > 0 {
        let step = remaining.min(5);
        rig.rt.frame_after_gap(step as f64);
        remaining -= step;
    }
}

/// While the window is hidden nothing polls, so coarse covered-window gaps advance the clock an hour in 12 frames.
fn pass_hidden(rig: &mut Rig, seconds: usize) {
    let mut remaining = seconds;
    while remaining > 0 {
        let step = remaining.min(300);
        rig.rt.frame_after_gap(step as f64);
        remaining -= step;
    }
}

#[test]
fn an_hour_hidden_asks_nothing_and_showing_reads_the_queue_and_the_open_one_once() {
    let (mut rig, counted) = counted();
    pass(&mut rig, 50);
    assert_eq!(counted.asked(), [1, 2, 0], "it polls while it can be seen");
    show(&mut rig, false);
    pass_hidden(&mut rig, 60 * 60);
    assert_eq!(counted.asked(), [1, 2, 0]);
    show(&mut rig, true);
    pass(&mut rig, 10);
    assert_eq!(counted.asked(), [2, 3, 0]);
    pass(&mut rig, 40);
    assert_eq!(counted.asked(), [3, 5, 0], "and goes on from there");
}

#[test]
fn a_moment_hidden_reads_nothing_early_and_keeps_the_pace() {
    let (mut rig, counted) = counted();
    show(&mut rig, false);
    pass(&mut rig, 5);
    show(&mut rig, true);
    assert_eq!(counted.asked(), [0; 3]);
    pass(&mut rig, 50);
    assert_eq!(counted.asked(), [1, 2, 0]);
}

/// An agent changes what the board searches for, and picks another pull request, while the window is covered.
#[test]
fn what_changes_meanwhile_is_read_when_it_can_be_seen() {
    let (mut rig, counted) = counted();
    show(&mut rig, false);
    let other = pr(43);
    rig.update(|app, tx| {
        app.edit_review(ReviewEdit::Queries(vec!["is:open".to_owned()]), tx);
        app.reviews_changed(tx);
        app.show_pull(&other, tx);
    });
    pass(&mut rig, 60);
    assert_eq!(counted.asked(), [0; 3]);
    show(&mut rig, true);
    pass(&mut rig, 1);
    assert_eq!(counted.asked(), [1; 3]);
    assert!(pull(&rig).detail.is_some() && !pull(&rig).files.is_empty());
}
