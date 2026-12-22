//! What a card says about its pull requests.

use super::{PrChecks, PrDetails, PrReview, PrState, PullRequestRef};

/// What the UI shows for one pull request: GitHub's state when known, else the runtime's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ShownState {
    Open,
    Draft,
    Merged,
    Closed,
    Unknown,
}

impl ShownState {
    /// Still in flight: open, a draft, or not known yet.
    pub const fn is_live(self) -> bool {
        matches!(self, Self::Open | Self::Draft | Self::Unknown)
    }
}

/// A pull request with GitHub's details, when they've been fetched.
pub type WithDetails<'a> = (&'a PullRequestRef, Option<&'a PrDetails>);

/// The state to show for a pull request.
pub fn shown_state((pr, details): WithDetails<'_>) -> ShownState {
    match details.map(|d| d.state).or(pr.state) {
        Some(PrState::Merged) => ShownState::Merged,
        Some(PrState::Closed) => ShownState::Closed,
        Some(PrState::Open) if details.is_some_and(|d| d.is_draft) => ShownState::Draft,
        Some(PrState::Open) => ShownState::Open,
        None => ShownState::Unknown,
    }
}

/// Its checks are failing and it can still change.
pub fn is_failing(pr: WithDetails<'_>) -> bool {
    pr.1.is_some_and(|d| d.checks == PrChecks::Failing) && shown_state(pr).is_live()
}

/// The approval and queue state of a card's open pull requests, with how many are in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Badge {
    Approved(usize),
    ChangesRequested(usize),
    Queued {
        /// Known only when a single one is queued.
        position: Option<u32>,
        count: usize,
    },
    AutoMerge(usize),
}

/// The badges for a card's open pull requests.
pub fn badges(prs: &[WithDetails<'_>]) -> Vec<Badge> {
    let live: Vec<&PrDetails> = prs
        .iter()
        .filter(|pr| shown_state(**pr) == ShownState::Open)
        .filter_map(|pr| pr.1)
        .collect();
    let count = |test: fn(&PrDetails) -> bool| live.iter().filter(|d| test(d)).count();
    let mut out = Vec::new();
    let queued: Vec<_> = live.iter().filter(|d| d.in_merge_queue).collect();
    match queued.as_slice() {
        [] => {}
        [one] => out.push(Badge::Queued {
            position: one.queue_position,
            count: 1,
        }),
        many => out.push(Badge::Queued {
            position: None,
            count: many.len(),
        }),
    }
    for (n, badge) in [
        (
            count(|d| d.review == PrReview::Approved),
            Badge::Approved as fn(usize) -> Badge,
        ),
        (
            count(|d| d.review == PrReview::ChangesRequested),
            Badge::ChangesRequested,
        ),
        (
            count(|d| d.auto_merge && !d.in_merge_queue),
            Badge::AutoMerge,
        ),
    ] {
        if n > 0 {
            out.push(badge(n));
        }
    }
    out
}

/// The card's line about its pull requests: how many, then what GitHub says that matters, such as
/// "3 PRs open, 1 merged, 1 failing".
pub fn card_line(prs: &[WithDetails<'_>]) -> String {
    let with = |state| {
        prs.iter()
            .map(|pr| pr.0)
            .filter(move |pr| pr.state == Some(state))
            .collect::<Vec<_>>()
    };
    let (open, merged) = (with(PrState::Open), with(PrState::Merged));
    let mut out = match (open.as_slice(), merged.as_slice()) {
        ([], []) => return none_open_or_merged(prs),
        ([], [one]) => return format!("Merged · PR #{}", one.number),
        ([], many) => return format!("{} PRs merged", many.len()),
        ([one], []) => vec![format!("PR #{} open", one.number)],
        (many, []) => vec![format!("{} PRs open", many.len())],
        (o, m) => {
            vec![
                format!("{} PR{} open", o.len(), if o.len() == 1 { "" } else { "s" }),
                format!("{} merged", m.len()),
            ]
        }
    };
    let single = prs.len() == 1;
    match prs.iter().filter(|pr| is_failing(**pr)).count() {
        0 => {}
        _ if single => out.push("checks failing".to_owned()),
        n => out.push(format!("{n} failing")),
    }
    out.extend(badges(prs).into_iter().map(|badge| match badge {
        Badge::Approved(_) if single => "approved".to_owned(),
        Badge::Approved(n) => format!("{n} approved"),
        Badge::ChangesRequested(_) => "changes requested".to_owned(),
        Badge::Queued {
            position: Some(p), ..
        } => format!("in merge queue #{p}"),
        Badge::Queued { position: None, .. } => "in merge queue".to_owned(),
        Badge::AutoMerge(_) => "auto-merge on".to_owned(),
    }));
    out.join(", ")
}

fn none_open_or_merged(prs: &[WithDetails<'_>]) -> String {
    let closed = prs
        .iter()
        .filter(|pr| shown_state(**pr) == ShownState::Closed)
        .count();
    match prs {
        [only] if closed == 1 => format!("Closed · PR #{}", only.0.number),
        [only] => format!("PR #{}", only.0.number),
        _ if closed > 0 && closed == prs.len() => format!("{closed} PRs closed"),
        _ => format!("{} PRs", prs.len()),
    }
}
