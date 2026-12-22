//! PullRequestTests: the colour of a card's pull requests, and a board's filter and order.

use super::demo::*;
use crate::pr::list::{self, Aggregate, Counts, PrFilter, PrItem};
use crate::pr::status::{Badge, WithDetails, badges};
use crate::pr::{PrChecks, PrDetails, PrReview, PrState, PullRequestRef};

#[test]
fn aggregates() {
    let of = |prs: &[(PullRequestRef, Option<PrDetails>)]| {
        let pairs: Vec<WithDetails<'_>> = prs.iter().map(|(pr, d)| (pr, d.as_ref())).collect();
        list::aggregate(&pairs)
    };
    let (open, merged, closed) = (PrState::Open, PrState::Merged, PrState::Closed);
    let with = |n, change: fn(&mut PrDetails)| {
        let mut d = details(n);
        change(&mut d);
        Some(d)
    };
    let draft = |d: &mut PrDetails| d.is_draft = true;

    assert_eq!(of(&[]), None);
    // What the runtime knows alone.
    assert_eq!(of(&[(pr(1, open), None)]), Some(Aggregate::Open));
    let both_merged = [(pr(1, merged), None), (pr(2, merged), None)];
    assert_eq!(of(&both_merged), Some(Aggregate::Merged));
    let one_open = [(pr(1, merged), None), (pr(2, open), None)];
    assert_eq!(of(&one_open), Some(Aggregate::Open));
    assert_eq!(of(&[(pr(1, closed), None)]), Some(Aggregate::Closed));
    let one_closed = [(pr(1, merged), None), (pr(2, closed), None)];
    assert_eq!(of(&one_closed), Some(Aggregate::Merged));
    // Failing checks on any live one win.
    let one_failing = [
        (pr(1, open), with(1, |_| {})),
        (pr(2, open), with(2, |d| d.checks = PrChecks::Failing)),
        (pr(3, merged), with(3, |d| d.state = PrState::Merged)),
    ];
    assert_eq!(of(&one_failing), Some(Aggregate::Failing));
    let failed_then_merged = with(1, |d| {
        d.state = PrState::Merged;
        d.checks = PrChecks::Failing;
    });
    assert_eq!(
        of(&[(pr(1, merged), failed_then_merged)]),
        Some(Aggregate::Merged)
    );
    let drafts = [(pr(1, open), with(1, draft)), (pr(2, open), with(2, draft))];
    assert_eq!(of(&drafts), Some(Aggregate::Draft));
    let one_ready = [
        (pr(1, open), with(1, draft)),
        (pr(2, open), with(2, |_| {})),
    ];
    assert_eq!(of(&one_ready), Some(Aggregate::Open));
    // GitHub's state wins over an old one.
    let since_merged = [(pr(1, open), with(1, |d| d.state = PrState::Merged))];
    assert_eq!(of(&since_merged), Some(Aggregate::Merged));
}

fn board_items() -> Vec<PrItem> {
    let item = |card, number, state: PrState, change: Option<fn(&mut PrDetails)>| PrItem {
        card: card_id(card),
        pr: pr(number, state),
        details: change.map(|change| {
            let mut d = details(number);
            d.review = PrReview::ReviewRequired;
            d.checks = PrChecks::Passing;
            change(&mut d);
            d
        }),
    };
    vec![
        item(1, 10, PrState::Merged, Some(|d| d.state = PrState::Merged)),
        item(
            1,
            11,
            PrState::Open,
            Some(|d| d.review = PrReview::Approved),
        ),
        item(1, 12, PrState::Open, Some(|d| d.is_draft = true)),
        item(2, 20, PrState::Open, Some(|d| d.checks = PrChecks::Failing)),
        item(2, 21, PrState::Open, Some(|_| {})),
        item(
            2,
            22,
            PrState::Open,
            Some(|d| d.review = PrReview::ChangesRequested),
        ),
        item(2, 23, PrState::Closed, None),
        item(1, 13, PrState::Open, None),
    ]
}

fn numbers(items: &[PrItem]) -> Vec<u64> {
    items.iter().map(|item| item.pr.number).collect()
}

#[test]
fn filters() {
    let items = board_items();
    let kept = |filter| numbers(&list::visible(&items, filter, ""));
    assert_eq!(kept(PrFilter::Open), [20, 21, 13, 22, 11, 12]);
    assert_eq!(
        kept(PrFilter::NeedsReview),
        [21, 13],
        "waiting on a review, or open with nothing known"
    );
    assert_eq!(kept(PrFilter::Failing), [20]);
    assert_eq!(kept(PrFilter::Merged), [10]);
    assert_eq!(kept(PrFilter::All).len(), items.len());
    let counts = Counts::of(&items);
    for filter in PrFilter::ALL {
        assert_eq!(counts.get(filter), kept(filter).len(), "{}", filter.title());
    }
    assert_eq!(counts.open, 6);
}

#[test]
fn sort_puts_failing_then_needs_review_first() {
    let mut items = board_items();
    list::sort(&mut items);
    assert_eq!(numbers(&items), [20, 21, 13, 22, 11, 12, 10, 23]);
}

#[test]
fn groups_follow_the_most_urgent_pr() {
    let items = board_items();
    let groups = list::groups(&items, PrFilter::All);
    let cards: Vec<_> = groups.iter().map(|g| g.card).collect();
    assert_eq!(cards, [card_id(2), card_id(1)], "it has the failing one");
    assert_eq!(numbers(&groups[0].items), [20, 21, 22, 23]);
    assert_eq!(numbers(&groups[1].items), [13, 11, 12, 10]);
    let merged = list::groups(&items, PrFilter::Merged);
    assert_eq!(merged.len(), 1);
    assert_eq!(merged[0].card, card_id(1));
    assert!(list::groups(&[], PrFilter::Open).is_empty());
}

#[test]
fn badges_of_open_prs() {
    let of = |all: &[&PrDetails]| {
        let refs: Vec<_> = all.iter().map(|d| pr(d.number, d.state)).collect();
        badges(
            &refs
                .iter()
                .zip(all.iter().copied().map(Some))
                .collect::<Vec<_>>(),
        )
    };
    let mut queued = details(1);
    queued.review = PrReview::Approved;
    queued.in_merge_queue = true;
    queued.queue_position = Some(3);
    let in_queue = Badge::Queued {
        position: Some(3),
        count: 1,
    };
    assert_eq!(of(&[&queued]), [in_queue, Badge::Approved(1)]);

    let mut auto = details(2);
    auto.auto_merge = true;
    assert_eq!(of(&[&auto]), [Badge::AutoMerge(1)]);

    let mut changes = details(3);
    changes.review = PrReview::ChangesRequested;
    assert_eq!(
        of(&[&queued, &changes, &auto]),
        [
            in_queue,
            Badge::Approved(1),
            Badge::ChangesRequested(1),
            Badge::AutoMerge(1)
        ]
    );
    let mut merged = details(4);
    merged.state = PrState::Merged;
    merged.review = PrReview::Approved;
    assert_eq!(of(&[&merged]), [], "only open ones get badges");
    assert_eq!(badges(&[(&pr(5, PrState::Open), None)]), []);
}
