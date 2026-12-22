//! PRReviewTests, the parts that talk to GitHub: what a reviewer reads and sends.

use clawban_domain::pr::{PrChecks, PrMergeable, PrReview};
use serde_json::{Value, json};

use super::*;
use crate::github::GhError;
use crate::github::diff::Side;
use crate::github::review::linear::LinearReview;
use crate::github::review::queue::{self, Section};
use crate::github::review::{
    self, CheckOutcome, DraftComment, MergeMethod, MergeState, PrSummary, ReviewState, Reviewer,
    ReviewerName, Verdict, WorkflowRun,
};

const DETAIL: &str = include_str!("../../../fixtures/github/review_detail.json");
const SEARCH: &str = include_str!("../../../fixtures/github/review_search.json");
const FILES: &str = include_str!("../../../fixtures/github/files.json");
const LINEAR: &str = include_str!("../../../fixtures/github/linear_search.json");

fn searches(list: &[&str]) -> Vec<String> {
    list.iter().map(|q| (*q).to_owned()).collect()
}

/// The one pull request a search finds, with these fields on top of the least it can have.
fn found(fields: Value) -> PrSummary {
    let mut node =
        json!({"number": 1, "title": "x", "url": "https://github.com/o/r/pull/1", "state": "OPEN"});
    node.as_object_mut()
        .unwrap()
        .extend(fields.as_object().unwrap().clone());
    let answer = json!({"data": {"search": {"nodes": [node]}}}).to_string();
    let fake = Fake::new(move |_| Ok(Output::ok(answer.clone())));
    let queue = queue::load(&fake.client, &searches(&["x"]), &[]).unwrap();
    queue.prs.into_iter().next().unwrap()
}

#[test]
fn key_from_link_and_shorthand() {
    let read = |text| PrId::parse(text).map(|id| id.to_string());
    let link = read("https://github.com/acme/web/pull/42");
    assert_eq!(link.as_deref(), Some("acme/web#42"));
    assert_eq!(
        pr_id("acme/web#7").url(),
        "https://github.com/acme/web/pull/7"
    );
    assert_eq!(read("web#7"), None, "no owner to read from");
    assert_eq!(read("https://github.com/acme/web/tree/main"), None);
}

#[test]
fn detail_parsing() {
    let fake = Fake::says(DETAIL);
    let d = review::detail(&fake.client, &pr_id("o/r#9")).unwrap();
    let call = &fake.calls()[0];
    assert!(
        call.windows(2).any(|w| w == ["-F", "number=9"]),
        "a number, not text"
    );
    assert_eq!(d.summary.title, "Add thing");
    assert_eq!(d.summary.id, pr_id("o/r#9"));
    assert_eq!(d.viewer, "me");
    assert_eq!(d.head_sha, "abc123");
    assert_eq!((d.base.as_str(), d.head.as_str()), ("main", "feat"));
    assert_eq!(d.mergeable, PrMergeable::Mergeable);
    assert_eq!(d.merge_state, MergeState::Blocked);
    assert!(d.can_merge_as_admin);
    let labels: Vec<_> = d.summary.labels.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(labels, ["datalake"]);
    // Those asked come first; someone who reviewed and was asked again counts as asked.
    let reviewers: Vec<_> = d.reviewers.iter().map(named).collect();
    assert_eq!(
        reviewers,
        [
            ("rev", None),
            ("team core", None),
            ("ann", Some(ReviewState::Approved))
        ]
    );
    // A commit status is a check as much as a check run is.
    assert_eq!(d.checks.len(), 5);
    assert_eq!(d.count(CheckOutcome::Failed), 2);
    assert_eq!(d.count(CheckOutcome::Pending), 1);
    assert_eq!(d.count(CheckOutcome::Passed), 1);
    assert_eq!(d.count(CheckOutcome::Skipped), 1);
    let build = d.checks.iter().find(|c| c.name == "build").unwrap();
    assert!(build.is_required);
    assert_eq!(build.took, Some(Span::seconds(65)));
    // The empty review and the one not sent stay out; the rest is in order.
    let timeline: Vec<_> = d.timeline.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(timeline, ["R2", "C1"]);
    assert_eq!(d.timeline[0].review, Some(ReviewState::Approved));
    assert_eq!(d.threads[0].line, Some(12));
    assert_eq!(d.threads[0].side, Side::Right);
    let author = d.threads[0].comments[0].author.as_ref().unwrap();
    assert_eq!(author.login, "x");
}

fn named(reviewer: &Reviewer) -> (&str, Option<ReviewState>) {
    let name = match &reviewer.who {
        ReviewerName::Person(person) => person.login.as_str(),
        ReviewerName::Team(team) if team == "core" => "team core",
        ReviewerName::Team(team) => panic!("unknown team {team}"),
    };
    (name, reviewer.review)
}

#[test]
fn a_pr_that_is_gone_is_not_found() {
    let fake = Fake::says(r#"{"data":{"viewer":{"login":"me"},"repository":null}}"#);
    let result = review::detail(&fake.client, &pr_id("o/r#9"));
    assert_eq!(result, Err(GhError::NotFound));
}

#[test]
fn search_parsing() {
    let fake = Fake::says(SEARCH);
    let queue = queue::load(&fake.client, &searches(&["x"]), &[]).unwrap();
    assert_eq!(queue.viewer, "me");
    assert_eq!(queue.prs.len(), 1, "an issue comes back empty");
    let pr = &queue.prs[0];
    assert_eq!(pr.checks, PrChecks::Pending);
    assert_eq!(pr.comments, 4);
    assert_eq!(Section::of(pr), Section::Drafts);
}

#[test]
fn queue_sections() {
    let section = |fields| Section::of(&found(fields));
    assert_eq!(section(json!({})), Section::ToReview);
    let approved = json!({"reviewDecision": "APPROVED"});
    assert_eq!(section(approved), Section::Approved);
    let changes = json!({"reviewDecision": "CHANGES_REQUESTED"});
    assert_eq!(section(changes), Section::ChangesRequested);
    let merged = json!({"state": "MERGED", "reviewDecision": "APPROVED"});
    assert_eq!(section(merged), Section::Done);
    assert_eq!(section(json!({"isDraft": true})), Section::Drafts);
}

#[test]
fn files_parsing() {
    let fake = Fake::says(FILES);
    let files = review::files(&fake.client, &pr_id("o/r#9")).unwrap();
    assert!(!files.is_cut);
    let letters: String = files.items.iter().map(|f| f.status.letter()).collect();
    assert_eq!(letters, "MAR");
    assert_eq!(files.items[1].patch, None);
    assert_eq!(files.items[2].previous_path.as_deref(), Some("old.txt"));
    assert_eq!(
        fake.calls()[0][1],
        "repos/o/r/pulls/9/files?per_page=100&page=1"
    );
}

#[test]
fn many_files_are_read_a_page_at_a_time_up_to_five() {
    let page: Vec<_> = (0..100)
        .map(|n| json!({"filename": format!("{n}.txt")}))
        .collect();
    let page = Value::Array(page).to_string();
    let fake = Fake::new(move |_| Ok(Output::ok(page.clone())));
    let files = review::files(&fake.client, &pr_id("o/r#9")).unwrap();
    assert_eq!((files.items.len(), files.is_cut), (500, true));
    assert!(fake.calls()[4][1].ends_with("page=5"));
}

// Sending

fn body(fake: &Fake) -> Value {
    serde_json::from_str(&fake.sent()).unwrap()
}

fn draft(line: u32, start_line: u32, side: Side) -> DraftComment {
    DraftComment {
        path: "a.swift".to_owned(),
        line,
        start_line: Some(start_line),
        side,
        body: "why?".to_owned(),
    }
}

#[test]
fn submit_review_sends_one_review_with_its_comments() {
    let fake = Fake::says("{}");
    let comments = [draft(12, 10, Side::Right)];
    let verdict = Verdict::RequestChanges;
    review::submit(
        &fake.client,
        &pr_id("o/r#4"),
        "sha",
        verdict,
        "see below",
        &comments,
    )
    .unwrap();
    let args = [
        "api",
        "-X",
        "POST",
        "repos/o/r/pulls/4/reviews",
        "--input",
        "-",
    ];
    assert_eq!(fake.calls(), [args]);
    let comment = json!({
        "path": "a.swift", "line": 12, "side": "RIGHT", "start_line": 10, "start_side": "RIGHT", "body": "why?",
    });
    assert_eq!(
        body(&fake),
        json!({"event": "REQUEST_CHANGES", "commit_id": "sha", "body": "see below", "comments": [comment]})
    );
}

#[test]
fn an_approval_without_words_sends_none() {
    let fake = Fake::says("{}");
    let id = pr_id("o/r#4");
    review::submit(&fake.client, &id, "", Verdict::Approve, "", &[]).unwrap();
    assert_eq!(body(&fake), json!({"event": "APPROVE"}));
}

#[test]
fn single_line_comment_has_no_start_line() {
    let fake = Fake::says("{}");
    let comment = draft(3, 3, Side::Left);
    review::line_comment(&fake.client, &pr_id("o/r#4"), "sha", &comment).unwrap();
    assert_eq!(fake.calls()[0][3], "repos/o/r/pulls/4/comments");
    assert_eq!(
        body(&fake),
        json!({"commit_id": "sha", "path": "a.swift", "line": 3, "side": "LEFT", "body": "why?"})
    );
}

#[test]
fn merge_arguments() {
    let fake = Fake::says("");
    review::merge(&fake.client, &pr_id("o/r#4"), MergeMethod::Squash, true).unwrap();
    let link = "https://github.com/o/r/pull/4";
    assert_eq!(fake.calls(), [["pr", "merge", link, "--squash", "--admin"]]);
}

#[test]
fn reviewer_request_arguments() {
    let fake = Fake::says("");
    let id = pr_id("o/r#4");
    review::request_reviewers(&fake.client, &id, &searches(&["ann"])).unwrap();
    let path = "repos/o/r/pulls/4/requested_reviewers";
    let args = ["api", "-X", "POST", path, "--input", "-"];
    assert_eq!(fake.calls(), [args]);
    assert_eq!(body(&fake), json!({"reviewers": ["ann"]}));
    review::remove_reviewers(&fake.client, &id, &searches(&["bob"])).unwrap();
    assert_eq!(fake.calls()[1][2], "DELETE");
    review::request_reviewers(&fake.client, &id, &[]).unwrap();
    assert_eq!(fake.calls().len(), 2, "asking nobody makes no call");
}

#[test]
fn threads_and_workflow_runs() {
    let fake = Fake::says(r#"{"data":{}}"#);
    review::reply(&fake.client, "T1", "done").unwrap();
    review::set_resolved(&fake.client, "T1", false).unwrap();
    let calls = fake.calls();
    assert_eq!(variable(&calls[0], "body").as_deref(), Some("done"));
    let query = variable(&calls[1], "query").unwrap();
    assert!(query.contains("unresolveReviewThread"));

    let check = "https://github.com/o/r/actions/runs/123/job/456";
    let run = WorkflowRun::of_check(check).unwrap();
    review::rerun_failed(&fake.client, &run).unwrap();
    let args = ["run", "rerun", "123", "--failed", "--repo", "o/r"];
    assert_eq!(fake.calls()[2], args);
    for elsewhere in [
        "https://ci.example.com/o/r/actions/runs/1",
        "https://github.com/o/r",
    ] {
        assert_eq!(WorkflowRun::of_check(elsewhere), None);
    }
}

#[test]
fn assignable_users() {
    let fake = Fake::says(
        r#"{"data":{"repository":{"assignableUsers":{"nodes":[{"login":"ann","avatarUrl":"a"}]}}}}"#,
    );
    let users = review::assignable_users(&fake.client, &repo("o/r")).unwrap();
    assert_eq!(users[0].login, "ann");
}

// The queue

#[test]
fn queue_normalizes_and_dedupes() {
    let fake = Fake::says(SEARCH);
    let asked = searches(&["review-requested:@me", "is:pr author:@me", " "]);
    let queue = queue::load(&fake.client, &asked, &[]).unwrap();
    assert_eq!(queue.prs.len(), 1, "two searches found the same one");
    let sent: Vec<_> = fake.calls().iter().map(|c| variable(c, "q")).collect();
    assert_eq!(
        sent,
        [
            Some("is:pr review-requested:@me".to_owned()),
            Some("is:pr author:@me".to_owned())
        ]
    );
}

#[test]
fn pinned_prs_are_read_by_name() {
    let query = queue::pinned_query(&[&pr_id("o/r#1")]);
    assert!(query.contains(r#"p0:repository(owner:"o",name:"r"){pullRequest(number:1){...S}}"#));
    assert_eq!(PrId::parse("o/\"; evil#2"), None, "can't be asked for");

    let fake = Fake::says(
        r#"{"data":{"viewer":{"login":"me"},"p1":null,"p0":{"pullRequest":
        {"number":1,"title":"T","state":"OPEN","url":"https://github.com/o/r/pull/1"}}}}"#,
    );
    let pinned = [pr_id("o/r#1"), pr_id("o/gone#2")];
    let queue = queue::load(&fake.client, &[], &pinned).unwrap();
    assert_eq!((queue.prs.len(), queue.viewer.as_str()), (1, "me"));
}

#[test]
fn a_queue_with_something_to_show_carries_its_error() {
    let fake = Fake::new(|run| {
        Ok(match variable(&run.args_text(), "q").as_deref() {
            Some("is:pr good") => Output::ok(SEARCH),
            _ => Output::failed(1, "HTTP 502"),
        })
    });
    let error = GhError::Failed("HTTP 502".to_owned());
    let queue = queue::load(&fake.client, &searches(&["bad", "good"]), &[]).unwrap();
    assert_eq!((queue.prs.len(), queue.error), (1, Some(error.clone())));
    let nothing = queue::load(&fake.client, &searches(&["bad"]), &[]);
    assert_eq!(nothing, Err(error));
}

#[test]
fn summary_reads_labels() {
    let pr = found(json!({"labels": {"nodes": [{"name": "bug", "color": "d73a4a"}]}}));
    assert_eq!(pr.labels[0].name, "bug");
    assert_eq!(pr.labels[0].color.unwrap().to_string(), "#D73A4A");
    assert_eq!(pr.review, PrReview::None);
}

#[test]
fn reviewed_by_me_needs_a_review_and_no_open_request() {
    let is_reviewed = |fields| found(fields).is_reviewed_by_viewer;
    assert!(!is_reviewed(json!({})));
    let review = |state| json!({"viewerLatestReview": {"state": state}});
    assert!(is_reviewed(review("APPROVED")));
    assert!(!is_reviewed(review("PENDING")));
    let mut asked_again = review("COMMENTED");
    asked_again["viewerLatestReviewRequest"] = json!({"id": "r"});
    assert!(!is_reviewed(asked_again));
}

#[test]
fn open_threads_counts_only_unresolved_by_opener() {
    let thread = |is_resolved, login| json!({"isResolved": is_resolved, "comments": {"nodes": [{"author": {"login": login}}]}});
    let threads = [
        thread(false, "cursor"),
        thread(false, "cursor[bot]"),
        thread(true, "cursor"),
        thread(false, "Alice"),
    ];
    let pr = found(json!({"reviewThreads": {"nodes": threads}}));
    assert_eq!(pr.open_threads["cursor"], 2);
    assert_eq!(pr.open_threads["alice"], 1);
    assert_eq!(pr.open_threads_by(["cursor"]), 2);
    assert_eq!(pr.open_threads_by(["coderabbitai"]), 0);
}

/// `gh` fails when GitHub refuses a part, and still prints the rest.
fn partly(stdout: &'static str) -> Fake {
    Fake::new(move |_| {
        Ok(Output {
            status: Some(1),
            ..Output::ok(stdout)
        })
    })
}

#[test]
fn a_refusal_next_to_an_empty_search_is_no_empty_queue() {
    let refused = r#"{"data":{"viewer":{"login":"me"},"search":null},
        "errors":[{"type":"FORBIDDEN","message":"No access."}]}"#;
    let error = GhError::Failed("No access.".to_owned());
    let fake = partly(refused);
    let queue = queue::load(&fake.client, &searches(&["x"]), &[]);
    assert_eq!(queue, Err(error.clone()));
    let found = LinearReview::parse(REVIEW).unwrap().find(&fake.client);
    assert_eq!(found, Err(error));
}

#[test]
fn a_queue_says_when_a_pinned_pr_is_refused() {
    let fake = partly(
        r#"{"data":{"viewer":{"login":"me"},"p1":null,"p0":{"pullRequest":
        {"number":1,"title":"T","state":"OPEN","url":"https://github.com/o/r/pull/1"}}},
        "errors":[{"type":"NOT_FOUND","message":"Could not resolve to a Repository"}]}"#,
    );
    let pinned = [pr_id("o/r#1"), pr_id("o/gone#2")];
    let queue = queue::load(&fake.client, &[], &pinned).unwrap();
    assert_eq!((queue.prs.len(), queue.error), (1, Some(GhError::NotFound)));
}

/// Every GraphQL read here shares the low-budget pause with the cache of pull requests.
#[test]
fn reads_for_review_note_a_low_budget() {
    type Read = fn(&Client);
    let reads: [(&str, Read); 4] = [
        (r#""search":{"nodes":[]}"#, |client| {
            queue::load(client, &searches(&["x"]), &[]).unwrap();
        }),
        (r#""p0":null"#, |client| {
            queue::load(client, &[], &[pr_id("o/r#1")]).unwrap();
        }),
        (r#""repository":null"#, |client| {
            review::detail(client, &pr_id("o/r#1")).unwrap_err();
        }),
        (
            r#""repository":{"assignableUsers":{"nodes":[]}}"#,
            |client| {
                review::assignable_users(client, &repo("o/r")).unwrap();
            },
        ),
    ];
    for (data, read) in reads {
        let fake = Fake::new(move |run| {
            let query = variable(&run.args_text(), "query").unwrap();
            assert!(query.contains("rateLimit"), "{query}");
            let limit = r#""rateLimit":{"remaining":50,"resetAt":"2030-01-01T00:00:00Z"}"#;
            Ok(Output::ok(format!(r#"{{"data":{{{limit},{data}}}}}"#)))
        });
        read(&fake.client);
        let until = "2030-01-01T00:00:00Z".parse().unwrap();
        let limited = GhError::RateLimited { until };
        assert_eq!(fake.client.paused(), Some(limited), "{data}");
    }
}

// Linear's links

const REVIEW: &str = "https://linear.app/demo/review/fixci-run-the-argo-cd-render-check-as-its-own-step-when-k8s-changes-0e69d18e2464";
const TITLE: &str = "FixCI: run the Argo CD render check as its own step when k8s changes";

#[test]
fn linear_link_parses_only_reviews() {
    assert!(LinearReview::parse(REVIEW).is_some());
    for other in [
        "https://linear.app/demo/issue/ABC-12/something",
        "https://github.com/o/r/pull/1",
    ] {
        assert_eq!(LinearReview::parse(other), None);
    }
}

#[test]
fn linear_link_matches_a_title() {
    let review = LinearReview::parse(REVIEW).unwrap();
    assert!(review.is_titled(TITLE), "without the id at the end");
    assert!(review.is_titled(&format!("{TITLE} (again)")), "cut short");
    assert!(!review.is_titled("Something else entirely"));
}

#[test]
fn linear_link_resolves_through_a_search() {
    let fake = Fake::says(LINEAR);
    let found = LinearReview::parse(REVIEW).unwrap().find(&fake.client);
    assert_eq!(found, Ok(pr_id("o/infra#42")));
    assert_eq!(
        variable(&fake.calls()[0], "q").as_deref(),
        Some("is:pr involves:@me fixci run the argo cd render check as in:title")
    );
}
