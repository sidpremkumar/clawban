mod acts;
mod lifecycle;
mod moving;
mod pulls;
mod real;
mod rounds;
mod telling;
mod tidy;

use std::time::Duration;

use clawban_domain::pr::{PrState, PullRequestRef};

use crate::testing::pr;

fn open_pr() -> PullRequestRef {
    pr(7, PrState::Open)
}

fn merged_pr() -> PullRequestRef {
    pr(7, PrState::Merged)
}

/// Waits for another thread to get somewhere, however long a busy machine makes that take.
fn until(is_so: impl Fn() -> bool) {
    while !is_so() {
        std::thread::sleep(Duration::from_millis(1));
    }
}
