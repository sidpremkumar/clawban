//! PullRequestTests, and the GitHub half of PRProofTests: reading `gh`'s answers, and a board's filter and order.

use clawban_domain::pr::status::{Badge, WithDetails, badges};
use clawban_domain::pr::{PrChecks, PrMergeable, PrReview};
use serde_json::json;

use super::*;
use crate::github::GhError;
use crate::github::cache::PrCache;
use crate::github::list::{self, Aggregate, Counts, PrFilter, PrItem};
use crate::github::pr::{self, Batch, FIELDS, Fetched};

const BATCH: &str = include_str!("../../../fixtures/github/batch.json");
const OPEN_PRS: &str = include_str!("../../../fixtures/github/open_prs.json");

/// The links the batch fixture answers: five pull requests, one that is gone and one whose repo is.
fn batch_urls() -> Vec<String> {
    let mut urls: Vec<String> = [34, 35, 36, 32, 40, 99].map(url).to_vec();
    urls.push("https://github.com/demo/gone/pull/1".to_owned());
    urls
}

fn fetch(answer: &'static str, urls: &[String]) -> Result<Fetched, GhError> {
    let batch = Batch::build(urls.iter().map(String::as_str));
    batch.fetch(&Fake::says(answer).client)
}

/// One pull request, from these fields and a number and link.
fn read(fields: serde_json::Value) -> PrDetails {
    let mut node = json!({"number": 1, "url": url(1)});
    node.as_object_mut()
        .unwrap()
        .extend(fields.as_object().unwrap().clone());
    let answer = json!({"data": {"r0": {"p0": node}}}).to_string();
    let fake = Fake::new(move |_| Ok(Output::ok(answer.clone())));
    pr::by_number(&fake.client, &pr_id("demo/trailhead#1")).unwrap()
}

#[test]
fn parse_fixture() {
    let urls = batch_urls();
    let fetched = fetch(BATCH, &urls).unwrap();
    let prs: Vec<&PrDetails> = urls.iter().filter_map(|u| fetched.details.get(u)).collect();
    let numbers: Vec<u64> = prs.iter().map(|pr| pr.number).collect();
    assert_eq!(numbers, [34, 35, 36, 32, 40]);

    let failing = prs[0];
    assert_eq!(failing.title, "Search: filter by distance and difficulty");
    assert_eq!(failing.state, PrState::Open);
    assert!(!failing.is_draft);
    assert_eq!(failing.review, PrReview::ReviewRequired);
    assert_eq!(failing.checks, PrChecks::Failing, "rollup FAILURE");
    assert_eq!((failing.additions, failing.deletions), (Some(21), Some(24)));
    assert_eq!(
        failing.head_ref_name.as_deref(),
        Some("clawban/trl-15-search")
    );
    assert_eq!(failing.merged_at, None);
    assert!(!failing.in_merge_queue && !failing.auto_merge);
    assert_eq!(failing.queue_position, None);

    assert_eq!(prs[1].review, PrReview::Approved);
    assert_eq!(prs[1].checks, PrChecks::Pending, "rollup PENDING");
    assert!(prs[1].in_merge_queue && prs[1].auto_merge);
    assert_eq!(prs[1].queue_position, Some(2));
    assert!(prs[2].is_draft);
    assert_eq!(prs[2].review, PrReview::None);
    assert_eq!(prs[2].checks, PrChecks::None);
    assert_eq!(prs[3].state, PrState::Merged);
    assert_eq!(prs[3].checks, PrChecks::Passing, "rollup SUCCESS");
    let merged_at = "2026-12-03T16:15:49Z".parse().unwrap();
    assert_eq!(prs[3].merged_at, Some(merged_at));
    assert_eq!(prs[4].state, PrState::Closed);
    assert_eq!(prs[4].review, PrReview::ChangesRequested);
    assert_eq!(prs[4].checks, PrChecks::Failing, "rollup ERROR");
}

#[test]
fn parse_rejects_garbage() {
    let urls = [url(1)];
    assert_eq!(fetch("not json", &urls), Err(GhError::Unreadable));
    let limited = r#"{"data":null,"errors":[{"type":"RATE_LIMITED"}]}"#;
    assert!(fetch(limited, &urls).is_err());

    let no_number = r#"{"data":{"r0":{"p0":{"title":"no number"}}}}"#;
    assert_eq!(fetch(no_number, &urls).unwrap().missing, urls);

    let bare = read(json!({
        "state": "OPEN",
        "commits": {"nodes": [{"commit": {"statusCheckRollup": null}}]},
    }));
    assert_eq!(bare.checks, PrChecks::None);
    assert_eq!(bare.state, PrState::Open);
}

#[test]
fn check_rollup_states() {
    for (state, expected) in [
        ("SUCCESS", PrChecks::Passing),
        ("FAILURE", PrChecks::Failing),
        ("ERROR", PrChecks::Failing),
        ("PENDING", PrChecks::Pending),
        ("EXPECTED", PrChecks::Pending),
        ("SOMETHING_NEW", PrChecks::None),
    ] {
        let commit = json!({"commit": {"statusCheckRollup": {"state": state}}});
        let pr = read(json!({"commits": {"nodes": [commit]}}));
        assert_eq!(pr.checks, expected, "{state}");
    }
}

#[test]
fn parse_merge_queue_and_auto_merge() {
    let plain = read(json!({"autoMergeRequest": null}));
    assert!(!plain.auto_merge && !plain.in_merge_queue);
    let auto = read(json!({"autoMergeRequest": {"enabledAt": "2026-01-01T00:00:00Z"}}));
    assert!(auto.auto_merge);

    let queued = read(json!({"isInMergeQueue": true, "mergeQueueEntry": {"position": 3}}));
    assert!(queued.in_merge_queue);
    assert_eq!(queued.queue_position, Some(3));
    let entry_only = read(json!({"isInMergeQueue": false, "mergeQueueEntry": {"position": 1}}));
    assert!(entry_only.in_merge_queue, "an entry means queued");
    let not_queued = read(json!({"isInMergeQueue": false, "mergeQueueEntry": null}));
    assert_eq!(not_queued.queue_position, None);
}

#[test]
fn mergeability_and_words_github_adds_later() {
    let conflicting = read(json!({"mergeable": "CONFLICTING"}));
    assert_eq!(conflicting.mergeable, PrMergeable::Conflicting);
    let new = read(json!({"mergeable": "PERHAPS", "reviewDecision": "PONDERED"}));
    assert_eq!(new.mergeable, PrMergeable::Unknown);
    assert_eq!(new.review, PrReview::None);
}

// PRProofTests

#[test]
fn the_query_reads_the_body_and_head_ref_oid() {
    assert!(FIELDS.contains(" body "), "{FIELDS}");
    assert!(FIELDS.contains(" headRefOid "), "{FIELDS}");
}

#[test]
fn details_take_the_proof_section_only() {
    let body = "## Summary\nWrites GPX.\n\n## Proof\n1. Exported Trail 4.\n2. It opened.\n\n## Notes\nnone";
    let pr = read(json!({"body": body}));
    assert_eq!(
        pr.proof_text.as_deref(),
        Some("1. Exported Trail 4.\n2. It opened.")
    );
    let without = [
        json!({}),
        json!({"body": null}),
        json!({"body": "## Summary\nNo proof here."}),
    ];
    for fields in without {
        assert_eq!(read(fields).proof_text, None);
    }
}

#[test]
fn details_parse_head_ref_oid_into_head_sha() {
    let sha = "abc1234567890def1234567890abcdef12345678";
    let pr = read(json!({"headRefOid": sha, "body": "## Proof\nSaw it work."}));
    assert_eq!(pr.head_sha.as_deref(), Some(sha));
    assert_eq!(pr.proof_text.as_deref(), Some("Saw it work."));
    for fields in [
        json!({}),
        json!({"headRefOid": null}),
        json!({"headRefOid": "   "}),
    ] {
        assert_eq!(read(fields).head_sha, None);
    }
}

// Open pull requests, and by branch

#[test]
fn open_prs_are_read_to_the_last_page() {
    let fake = Fake::new(|run| {
        let after = variable(&run.args_text(), "after");
        let (number, page) = match after.as_deref() {
            None => (2, r#"{"hasNextPage":true,"endCursor":"c1"}"#),
            Some("c1") => (1, r#"{"hasNextPage":false,"endCursor":"c2"}"#),
            other => panic!("asked for {other:?}"),
        };
        let node = json!({"number": number, "url": url(number)});
        Ok(Output::ok(format!(
            r#"{{"data":{{"repository":{{"pullRequests":{{"nodes":[{node}],"pageInfo":{page}}}}}}}}}"#
        )))
    });
    let listed = pr::open_prs(&fake.client, &repo("demo/trailhead")).unwrap();
    let numbers: Vec<u64> = listed.items.iter().map(|pr| pr.number).collect();
    assert_eq!(numbers, [2, 1]);
    assert!(!listed.is_cut);
    let first = &fake.calls()[0];
    assert_eq!(first[..2], ["api", "graphql"]);
    assert_eq!(variable(first, "owner").as_deref(), Some("demo"));
    assert_eq!(variable(first, "name").as_deref(), Some("trailhead"));
}

#[test]
fn a_list_that_never_ends_is_cut() {
    let fake = Fake::says(
        r#"{"data":{"repository":{"pullRequests":{"nodes":[],"pageInfo":{"hasNextPage":true,"endCursor":"c"}}}}}"#,
    );
    let listed = pr::open_prs(&fake.client, &repo("demo/trailhead")).unwrap();
    assert!(listed.is_cut);
    assert_eq!(fake.calls().len(), 20);
}

#[test]
fn the_open_prs_fixture_has_every_state_the_pane_shows() {
    let listed = pr::open_prs(&Fake::says(OPEN_PRS).client, &repo("demo/trailhead")).unwrap();
    let numbers: Vec<u64> = listed.items.iter().map(|pr| pr.number).collect();
    assert_eq!(numbers, [41, 38, 36, 35, 34]);
    assert!(listed.items[0].proof_text.as_ref().unwrap().contains("312"));
    assert!(listed.items[2].is_draft);
}

#[test]
fn by_branch_passes_the_branch_as_a_variable() {
    let fake = Fake::says(OPEN_PRS);
    let prs = pr::by_branch(&fake.client, &repo("demo/trailhead"), "feat/\"x").unwrap();
    assert_eq!(prs.len(), 5);
    let call = &fake.calls()[0];
    assert_eq!(variable(call, "branch").as_deref(), Some("feat/\"x"));
    assert!(!variable(call, "query").unwrap().contains("feat/"));
}

// The colour of a card's pull requests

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

// A board's filter and order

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
fn the_cache_takes_seeded_details_without_asking() {
    let fake = Fake::says("");
    let cache = PrCache::new(fake.client.clone());
    cache.seed([details(1)]);
    assert_eq!(cache.details(&url(1)).map(|d| d.number), Some(1));
    assert_eq!(cache.details(&url(2)), None);
    assert!(fake.calls().is_empty());
}

#[test]
fn a_pull_request_link_names_its_repo() {
    let id = pr_id("https://github.com/acme/web/pull/25292");
    assert_eq!((id.repo.owner(), id.repo.name()), ("acme", "web"));
    assert_eq!(id.number, 25292);
    assert_eq!(PrId::parse("https://github.com/acme/web"), None);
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
