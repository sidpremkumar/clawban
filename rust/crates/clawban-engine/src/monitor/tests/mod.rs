mod acts;
mod lifecycle;
mod moving;
mod pulls;
mod real;
mod rounds;
mod telling;

use std::time::Duration;

use clawban_domain::pr::{PrState, PullRequestRef};

use crate::testing::pr;

fn open_pr() -> PullRequestRef {
    pr(7, PrState::Open)
}

fn merged_pr() -> PullRequestRef {
    pr(7, PrState::Merged)
}

/// Waits for another thread to get somewhere.
fn until(what: &str, is_so: impl Fn() -> bool) {
    for _ in 0..10_000 {
        if is_so() {
            return;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    panic!("never {what}");
}
