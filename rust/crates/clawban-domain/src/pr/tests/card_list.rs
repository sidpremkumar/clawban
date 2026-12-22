//! AgentPRStateTests and CardPRListTests: one card with one to hundreds of pull requests.

use super::demo::*;
use crate::card::agent::{AgentStatus, CardAgent};
use crate::pr::list::{self, Counts, PrFilter, PrItem};
use crate::pr::status::{WithDetails, card_line};
use crate::pr::{PrChecks, PrDetails, PrReview, PrState, PullRequestRef};
use crate::time::Timestamp;

const OPEN: Option<PrState> = Some(PrState::Open);
const MERGED: Option<PrState> = Some(PrState::Merged);
const CLOSED: Option<PrState> = Some(PrState::Closed);

fn agent(states: &[Option<PrState>]) -> CardAgent {
    let mut agent = CardAgent::new("t", AgentStatus::Completed, Timestamp::from_unix(0));
    agent.pull_requests = (1..).zip(states).map(|(n, state)| pr(n, *state)).collect();
    agent
}

#[test]
fn mixed_open_and_merged_is_not_fully_merged() {
    let mixed = agent(&[MERGED, OPEN, OPEN]);
    assert!(mixed.has_merged_pr());
    assert!(!mixed.all_prs_done());
    assert_eq!(mixed.display_state(false), "2 PRs open");
    assert_eq!(agent(&[MERGED, OPEN]).display_state(false), "PR open");
}

#[test]
fn all_merged_is_fully_merged() {
    let merged = agent(&[MERGED, MERGED]);
    assert!(merged.all_prs_done());
    assert_eq!(merged.display_state(false), "PR merged");
}

#[test]
fn merged_plus_closed_is_fully_merged() {
    assert!(agent(&[MERGED, CLOSED]).all_prs_done());
}

#[test]
fn no_prs_or_no_merge_or_unknown_state_is_not_done() {
    assert!(!agent(&[]).all_prs_done());
    assert!(!agent(&[CLOSED]).all_prs_done());
    assert!(!agent(&[MERGED, None]).all_prs_done());
}

// CardPRListTests

fn in_repo(number: u64, state: Option<PrState>, repo: &str) -> PullRequestRef {
    PullRequestRef {
        number,
        url: format!("https://github.com/{repo}/pull/{number}"),
        state,
        repository: Some(repo.to_owned()),
    }
}

/// One GitHub has told about.
fn item(number: u64, state: Option<PrState>, repo: &str, title: &str) -> PrItem {
    let pr = in_repo(number, state, repo);
    let mut details = PrDetails::open(number, pr.url.clone(), title);
    details.state = state.unwrap_or(PrState::Open);
    details.checks = PrChecks::Passing;
    details.review = PrReview::ReviewRequired;
    PrItem {
        card: card_id(1),
        pr,
        details: Some(details),
    }
}

fn with(mut item: PrItem, change: impl FnOnce(&mut PrDetails)) -> PrItem {
    change(item.details.as_mut().unwrap());
    item
}

fn numbers(items: &[PrItem]) -> Vec<u64> {
    items.iter().map(|i| i.pr.number).collect()
}

#[test]
fn counts_offer_only_filters_that_narrow_the_list() {
    let demo = "demo/trailhead";
    let single = Counts::of(&[item(1, OPEN, demo, "Solo")]);
    assert_eq!(single.card_filters(), []);
    assert_eq!(single.summary(), "1 open");

    let merged: Vec<_> = (1..=50).map(|n| item(n, MERGED, demo, "Merged")).collect();
    let merged = Counts::of(&merged);
    assert_eq!((merged.all, merged.merged), (50, 50));
    assert_eq!(merged.card_filters(), [], "every one is merged");
    assert_eq!(merged.summary(), "50 merged");

    let mixed = [
        with(item(1, OPEN, demo, "Failing"), |d| {
            d.checks = PrChecks::Failing;
        }),
        with(item(2, OPEN, demo, "Draft"), |d| d.is_draft = true),
        PrItem {
            details: None,
            ..item(3, None, demo, "")
        },
        item(4, MERGED, demo, "Merged"),
        item(5, CLOSED, demo, "Closed"),
    ];
    let mixed = Counts::of(&mixed);
    let found = (
        mixed.all,
        mixed.open,
        mixed.failing,
        mixed.merged,
        mixed.closed,
    );
    assert_eq!(found, (5, 3, 1, 1, 1));
    assert_eq!(
        mixed.card_filters(),
        [
            PrFilter::All,
            PrFilter::Open,
            PrFilter::Failing,
            PrFilter::Merged,
            PrFilter::Closed
        ]
    );
    assert_eq!(mixed.summary(), "3 open · 1 failing · 1 merged · 1 closed");
}

#[test]
fn all_open_with_some_failing_offers_only_all_and_failing() {
    let items = [
        item(1, OPEN, "a/b", "Green"),
        with(item(2, OPEN, "a/b", "Red"), |d| {
            d.checks = PrChecks::Failing;
        }),
        with(item(3, OPEN, "a/b", "Pending"), |d| {
            d.checks = PrChecks::Pending;
        }),
    ];
    let filters = Counts::of(&items).card_filters();
    assert_eq!(filters, [PrFilter::All, PrFilter::Failing]);
}

#[test]
fn query_matches_number_title_repo_branch_and_every_word() {
    let on = |item, branch: &str| with(item, |d| d.head_ref_name = Some(branch.to_owned()));
    let items = [
        on(
            item(101, OPEN, "acme/web", "Add OAuth login flow"),
            "feat/oauth-login",
        ),
        on(
            item(204, MERGED, "acme/api", "Fix billing webhook retry"),
            "fix/webhook",
        ),
        on(
            item(309, CLOSED, "acme/web", "Old login prototype"),
            "exp/login",
        ),
    ];
    let found = |filter, query| numbers(&list::visible(&items, filter, query));
    let all = |query| found(PrFilter::All, query);
    assert_eq!(all("#204"), [204]);
    assert_eq!(all("101"), [101]);
    assert_eq!(all("webhook"), [204]);
    assert_eq!(all("acme/api"), [204]);
    assert_eq!(all("feat/oauth"), [101]);
    assert_eq!(all("web login"), [101, 309]);
    assert_eq!(found(PrFilter::Open, "login"), [101]);
    assert_eq!(found(PrFilter::Closed, "login"), [309]);
    assert_eq!(found(PrFilter::Merged, "login"), [0; 0]);
}

#[test]
fn deduplicated_preserves_first_seen_order() {
    let kept = list::deduplicated(vec![pr(1, OPEN), pr(2, MERGED), pr(1, MERGED)]);
    assert_eq!(kept, [pr(1, OPEN), pr(2, MERGED)]);
}

#[test]
fn refresh_order_puts_live_prs_first() {
    let prs = [
        pr(1, MERGED),
        pr(2, CLOSED),
        pr(3, OPEN),
        pr(4, MERGED),
        pr(5, None),
    ];
    let pairs: Vec<WithDetails<'_>> = prs.iter().map(|pr| (pr, None)).collect();
    assert_eq!(list::refresh_order(&pairs), [3, 5, 1, 2, 4].map(url));
}

#[test]
fn has_multiple_repos() {
    let of = |repos: &[&str]| {
        let prs: Vec<_> = (1..).zip(repos).map(|(n, r)| in_repo(n, OPEN, r)).collect();
        list::has_multiple_repos(&prs)
    };
    assert!(!of(&[]));
    assert!(!of(&["a/b", "a/b"]));
    assert!(of(&["a/b", "a/c"]));
}

#[test]
fn closed_pr_card_line_fallback() {
    assert_eq!(card_line(&[(&pr(42, CLOSED), None)]), "Closed · PR #42");
    let two = [(&pr(1, CLOSED), None), (&pr(2, CLOSED), None)];
    assert_eq!(card_line(&two), "2 PRs closed");
    assert_eq!(card_line(&[(&pr(7, None), None)]), "PR #7");
}

/// Swift's test also holds this to 250 ms. No clock here, so it checks the answer.
#[test]
fn filtering_and_sorting_five_hundred_prs() {
    let items: Vec<_> = (1..=500)
        .map(|n| {
            let state = match n {
                ..=15 => OPEN,
                16..=490 => MERGED,
                _ => CLOSED,
            };
            let repo = if n % 2 == 0 { "acme/web" } else { "acme/api" };
            with(item(n, state, repo, "Change set"), |d| {
                if n <= 3 {
                    d.checks = PrChecks::Failing;
                }
            })
        })
        .collect();
    let counts = Counts::of(&items);
    assert_eq!(
        counts.summary(),
        "15 open · 3 failing · 475 merged · 10 closed"
    );
    let all = numbers(&list::visible(&items, PrFilter::All, ""));
    assert_eq!(all.len(), 500);
    assert_eq!(all[..3], [3, 2, 1], "failing first, the highest of them");
    let found = numbers(&list::visible(&items, PrFilter::All, "acme/web 42"));
    assert!(found.contains(&42));
}

#[test]
fn the_review_line_is_about_the_most_urgent_pr() {
    let line = |items: &[PrItem]| {
        let pairs: Vec<WithDetails<'_>> =
            items.iter().map(|i| (&i.pr, i.details.as_ref())).collect();
        list::review_line(&pairs)
    };
    assert_eq!(line(&[item(1, MERGED, "a/b", "Done")]), None);
    let queued = with(item(12, OPEN, "a/b", "Queued"), |d| {
        d.review = PrReview::Approved;
        d.in_merge_queue = true;
        d.queue_position = Some(2);
    });
    assert_eq!(
        line(std::slice::from_ref(&queued)).unwrap(),
        "PR #12 · Approved · In merge queue #2"
    );
    let failing = with(item(3, OPEN, "a/b", "Red"), |d| {
        d.checks = PrChecks::Failing;
    });
    let draft = with(item(4, OPEN, "a/b", "Draft"), |d| d.is_draft = true);
    assert_eq!(
        line(&[queued, failing, draft]).unwrap(),
        "PR #3 · Review pending · Checks failing · +2 more open PRs"
    );
}
