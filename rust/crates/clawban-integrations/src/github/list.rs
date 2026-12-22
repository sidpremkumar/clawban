//! Ordering, filtering and searching the pull requests on a board or a card.

use std::collections::HashSet;

use clawban_domain::ids::CardId;
use clawban_domain::pr::link;
use clawban_domain::pr::status::{ShownState, WithDetails, is_failing, shown_state};
use clawban_domain::pr::{PrChecks, PrDetails, PrReview, PullRequestRef};

/// A pull request with the card it belongs to, and GitHub's details once they were read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PrItem {
    pub card: CardId,
    pub pr: PullRequestRef,
    pub details: Option<PrDetails>,
}

impl PrItem {
    fn pair(&self) -> WithDetails<'_> {
        (&self.pr, self.details.as_ref())
    }

    fn state(&self) -> ShownState {
        shown_state(self.pair())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PrFilter {
    All,
    /// Open, a draft, or not known yet.
    Open,
    NeedsReview,
    Failing,
    Merged,
    Closed,
}

impl PrFilter {
    pub const ALL: [Self; 6] = [
        Self::All,
        Self::Open,
        Self::NeedsReview,
        Self::Failing,
        Self::Merged,
        Self::Closed,
    ];

    pub const fn title(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Open => "Open",
            Self::NeedsReview => "Needs review",
            Self::Failing => "Failing",
            Self::Merged => "Merged",
            Self::Closed => "Closed",
        }
    }

    pub fn matches(self, item: &PrItem) -> bool {
        match self {
            Self::All => true,
            Self::Open => item.state().is_live(),
            Self::NeedsReview => needs_review(item.pair()),
            Self::Failing => is_failing(item.pair()),
            Self::Merged => item.state() == ShownState::Merged,
            Self::Closed => item.state() == ShownState::Closed,
        }
    }
}

fn awaits_review(d: &PrDetails) -> bool {
    matches!(d.review, PrReview::ReviewRequired | PrReview::None)
}

/// Open, not a draft, its checks aren't failing, and nobody approved it or asked for changes. One without details
/// counts.
pub fn needs_review(pr: WithDetails<'_>) -> bool {
    shown_state(pr) == ShownState::Open && !is_failing(pr) && pr.1.is_none_or(awaits_review)
}

/// Most urgent first: failing, waiting on review, changes requested, the rest of what's open, drafts, merged, closed.
fn rank(pr: WithDetails<'_>) -> u8 {
    if is_failing(pr) {
        return 0;
    }
    match shown_state(pr) {
        ShownState::Open if pr.1.is_none_or(awaits_review) => 1,
        ShownState::Open if pr.1.is_some_and(|d| d.review == PrReview::ChangesRequested) => 2,
        ShownState::Open | ShownState::Unknown => 3,
        ShownState::Draft => 4,
        ShownState::Merged => 5,
        ShownState::Closed => 6,
    }
}

/// Most urgent first, then the highest number.
pub fn sort(items: &mut [PrItem]) {
    items.sort_by_key(|item| (rank(item.pair()), std::cmp::Reverse(item.pr.number)));
}

/// How many pull requests each filter keeps.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub all: usize,
    pub open: usize,
    pub needs_review: usize,
    pub failing: usize,
    pub merged: usize,
    pub closed: usize,
}

impl Counts {
    pub fn of(items: &[PrItem]) -> Self {
        let count = |filter: PrFilter| items.iter().filter(|i| filter.matches(i)).count();
        Self {
            all: items.len(),
            open: count(PrFilter::Open),
            needs_review: count(PrFilter::NeedsReview),
            failing: count(PrFilter::Failing),
            merged: count(PrFilter::Merged),
            closed: count(PrFilter::Closed),
        }
    }

    pub const fn get(&self, filter: PrFilter) -> usize {
        match filter {
            PrFilter::All => self.all,
            PrFilter::Open => self.open,
            PrFilter::NeedsReview => self.needs_review,
            PrFilter::Failing => self.failing,
            PrFilter::Merged => self.merged,
            PrFilter::Closed => self.closed,
        }
    }

    /// The filters a card's list offers: those that narrow it, after `All`. None when nothing would.
    pub fn card_filters(&self) -> Vec<PrFilter> {
        let mut out = vec![PrFilter::All];
        out.extend(
            [
                PrFilter::Open,
                PrFilter::Failing,
                PrFilter::Merged,
                PrFilter::Closed,
            ]
            .into_iter()
            .filter(|f| (1..self.all).contains(&self.get(*f))),
        );
        if out.len() == 1 {
            out.clear();
        }
        out
    }

    /// "12 open · 2 failing · 186 merged"
    pub fn summary(&self) -> String {
        [
            (self.open, "open"),
            (self.failing, "failing"),
            (self.merged, "merged"),
            (self.closed, "closed"),
        ]
        .into_iter()
        .filter(|(n, _)| *n > 0)
        .map(|(n, what)| format!("{n} {what}"))
        .collect::<Vec<_>>()
        .join(" · ")
    }
}

/// The items a filter and a search keep, most urgent first. Every word of `query` has to be in the number, title,
/// repository, branch or link.
pub fn visible(items: &[PrItem], filter: PrFilter, query: &str) -> Vec<PrItem> {
    let query = query.to_lowercase();
    let words: Vec<&str> = query.split_whitespace().collect();
    let mut kept: Vec<PrItem> = items
        .iter()
        .filter(|item| filter.matches(item) && has_words(item, &words))
        .cloned()
        .collect();
    sort(&mut kept);
    kept
}

fn has_words(item: &PrItem, words: &[&str]) -> bool {
    if words.is_empty() {
        return true;
    }
    let details = item.details.as_ref();
    let places = [
        format!("#{}", item.pr.number),
        details.map(|d| d.title.to_lowercase()).unwrap_or_default(),
        link::repository(&item.pr)
            .unwrap_or_default()
            .to_lowercase(),
        details
            .and_then(|d| d.head_ref_name.as_ref())
            .map(|b| b.to_lowercase())
            .unwrap_or_default(),
        item.pr.url.to_lowercase(),
    ];
    words
        .iter()
        .all(|word| places.iter().any(|place| place.contains(word)))
}

/// One card's pull requests.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PrGroup {
    pub card: CardId,
    pub items: Vec<PrItem>,
}

/// The items a filter keeps, by card. The card with the most urgent one comes first.
pub fn groups(items: &[PrItem], filter: PrFilter) -> Vec<PrGroup> {
    let mut out: Vec<PrGroup> = Vec::new();
    for item in visible(items, filter, "") {
        match out.iter_mut().find(|g| g.card == item.card) {
            Some(group) => group.items.push(item),
            None => out.push(PrGroup {
                card: item.card,
                items: vec![item],
            }),
        }
    }
    out
}

/// What a card's pull requests come to together.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Aggregate {
    Failing,
    Open,
    Draft,
    Merged,
    Closed,
}

/// The one state to colour a card's pull requests by. `None` without any.
pub fn aggregate(prs: &[WithDetails<'_>]) -> Option<Aggregate> {
    let any = |test: fn(ShownState) -> bool| prs.iter().any(|pr| test(shown_state(*pr)));
    if prs.is_empty() {
        None
    } else if prs.iter().any(|pr| is_failing(*pr)) {
        Some(Aggregate::Failing)
    } else if any(|s| matches!(s, ShownState::Open | ShownState::Unknown)) {
        Some(Aggregate::Open)
    } else if any(|s| s == ShownState::Draft) {
        Some(Aggregate::Draft)
    } else if any(|s| s == ShownState::Merged) {
        Some(Aggregate::Merged)
    } else {
        Some(Aggregate::Closed)
    }
}

/// "PR #12 · Approved · In merge queue #2 · +1 more open PR": the most urgent of a card's live pull requests. `None`
/// without a live one.
pub fn review_line(prs: &[WithDetails<'_>]) -> Option<String> {
    let live = || prs.iter().filter(|pr| shown_state(**pr).is_live());
    let top = *live().min_by_key(|pr| (rank(**pr), std::cmp::Reverse(pr.0.number)))?;
    let mut parts = vec![format!("PR #{}", top.0.number)];
    if let Some(d) = top.1 {
        if d.is_draft {
            parts.push("Draft".to_owned());
        }
        parts.push(
            match d.review {
                PrReview::Approved => "Approved",
                PrReview::ChangesRequested => "Changes requested",
                PrReview::ReviewRequired | PrReview::None => "Review pending",
            }
            .to_owned(),
        );
        if d.checks == PrChecks::Failing {
            parts.push("Checks failing".to_owned());
        }
        match d.queue_position {
            Some(place) if d.in_merge_queue => parts.push(format!("In merge queue #{place}")),
            None if d.in_merge_queue => parts.push("In merge queue".to_owned()),
            _ if d.auto_merge => parts.push("Auto-merge".to_owned()),
            _ => {}
        }
    }
    match live().count() - 1 {
        0 => {}
        1 => parts.push("+1 more open PR".to_owned()),
        n => parts.push(format!("+{n} more open PRs")),
    }
    Some(parts.join(" · "))
}

/// The links to read again, the live ones first.
pub fn refresh_order(prs: &[WithDetails<'_>]) -> Vec<String> {
    let (live, rest): (Vec<&WithDetails<'_>>, Vec<&WithDetails<'_>>) =
        prs.iter().partition(|pr| shown_state(**pr).is_live());
    live.into_iter()
        .chain(rest)
        .map(|pr| pr.0.url.clone())
        .collect()
}

/// Each link once, as it was first seen.
pub fn deduplicated(prs: Vec<PullRequestRef>) -> Vec<PullRequestRef> {
    let mut seen = HashSet::new();
    prs.into_iter()
        .filter(|pr| seen.insert(pr.url.clone()))
        .collect()
}

/// They belong to more than one repository, so a list has to name it.
pub fn has_multiple_repos(prs: &[PullRequestRef]) -> bool {
    let mut repos = prs.iter().map(link::repository);
    let first = repos.next();
    repos.any(|repo| Some(repo) != first)
}
