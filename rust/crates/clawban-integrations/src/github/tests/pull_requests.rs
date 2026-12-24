//! PullRequestTests, and the GitHub half of PRProofTests: reading `gh`'s answers.

use clawban_domain::pr::labels::Label;
use clawban_domain::pr::{PrChecks, PrMergeable, PrReview};
use serde_json::json;

use super::*;
use crate::github::GhError;
use crate::github::cache::PrCache;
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

#[test]
fn details_have_the_labels_and_their_colours() {
    let nodes = json!([{"name": "bug", "color": "d73a4a"}, null, {"name": "odd", "color": "?"}]);
    let labels = read(json!({"labels": {"nodes": nodes}})).labels;
    let said = |label: &Label| (label.name.clone(), label.color.map(|c| c.to_string()));
    let said: Vec<_> = labels.iter().map(said).collect();
    let expected = [("bug", Some("#D73A4A")), ("odd", None)];
    let expected = expected.map(|(name, color)| (name.to_owned(), color.map(str::to_owned)));
    assert_eq!(said, expected);
    assert!(read(json!({"labels": null})).labels.is_empty());
    assert!(FIELDS.contains("labels(first: 6)"), "{FIELDS}");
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
    let labels: Vec<_> = listed.items[0].labels.iter().map(|l| &l.name).collect();
    assert_eq!(labels, ["enhancement"]);
}

#[test]
fn by_branch_passes_the_branch_as_a_variable() {
    let fake = Fake::says(OPEN_PRS);
    pr::by_branch(&fake.client, &repo("demo/trailhead"), "feat/\"x").unwrap();
    let call = &fake.calls()[0];
    assert_eq!(variable(call, "branch").as_deref(), Some("feat/\"x"));
    assert!(!variable(call, "query").unwrap().contains("feat/"));
}

#[test]
fn by_branch_leaves_out_a_forks_branch_with_the_same_name() {
    let nodes = json!([
        {"number": 3, "url": url(3), "isCrossRepository": true},
        {"number": 2, "url": url(2), "isCrossRepository": false},
        {"number": 1, "url": url(1)},
    ]);
    let answer = json!({"data": {"repository": {"pullRequests": {"nodes": nodes}}}}).to_string();
    let fake = Fake::new(move |_| Ok(Output::ok(answer.clone())));
    let prs = pr::by_branch(&fake.client, &repo("demo/trailhead"), "feat/x").unwrap();
    let numbers: Vec<u64> = prs.iter().map(|pr| pr.number).collect();
    assert_eq!(numbers, [2], "nor one GitHub says nothing about");
    let query = variable(&fake.calls()[0], "query").unwrap();
    assert!(query.contains("isCrossRepository"));
}

// The colour of a card's pull requests

// A board's filter and order

#[test]
fn the_cache_takes_seeded_details_without_asking() {
    let fake = Fake::says("");
    let cache = PrCache::new(fake.client.clone());
    cache.seed([details(1)]);
    assert_eq!(cache.details(&url(1)).map(|d| d.number), Some(1));
    assert_eq!(cache.details(&url(2)), None);
    assert!(fake.calls().is_empty());
}
