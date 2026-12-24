//! GitHubPRDiscoveryTests: the repo behind a git remote, and the pull requests of agents' branches.

use super::*;
use crate::git::Git;
use crate::github::GhError;
use crate::github::discovery::{discover, query};

const FOUND: &str = include_str!("../../../fixtures/github/discovery.json");

fn branches(names: &[&str]) -> Vec<String> {
    names.iter().map(|n| (*n).to_owned()).collect()
}

#[test]
fn the_repo_is_read_from_the_origin_remote() {
    let git = FakeRunner::always(Ok(Output::ok("git@github.com:demo/trailhead.git\n")));
    let origin = Git::new(&git, "/code").origin_url().unwrap();
    assert_eq!(RepoId::from_remote(&origin), Some(repo("demo/trailhead")));
}

#[test]
fn branch_names_are_variables_only() {
    let fake = Fake::says(FOUND);
    let names = ["feat/one", "feat/two", "../ignored", "feat/one"];
    discover(&fake.client, &repo("demo/trailhead"), &branches(&names)).unwrap();
    let call = &fake.calls()[0];
    let query = variable(call, "query").unwrap();
    assert!(!query.contains("feat/"), "{query}");
    assert!(query.contains("$b0:String!") && query.contains("$b1:String!"));
    assert!(query.contains("headRefName:$b0") && query.contains("headRefName:$b1"));
    assert!(
        !query.contains("$b2"),
        "a bad name and a repeated one are left out"
    );
    assert_eq!(variable(call, "b0").as_deref(), Some("feat/one"));
    assert_eq!(variable(call, "b1").as_deref(), Some("feat/two"));
}

#[test]
fn reads_every_state_and_shares_the_pause() {
    let fake = Fake::says(FOUND);
    let reset: Timestamp = "2026-12-15T22:00:00Z".parse().unwrap();
    *fake.clock.0.lock().unwrap() = reset - Span::hours(1);
    let trailhead = repo("demo/trailhead");
    let found = discover(&fake.client, &trailhead, &branches(&["feat/a", "feat/b"])).unwrap();
    let states: Vec<_> = found["feat/a"].iter().map(|pr| pr.state).collect();
    assert_eq!(states, [Some(PrState::Open), Some(PrState::Closed)]);
    let merged = &found["feat/b"][0];
    assert_eq!(merged.state, Some(PrState::Merged));
    assert_eq!(merged.number, 102);
    assert_eq!(merged.repository.as_deref(), Some("demo/trailhead"));

    // 50 points are left, so everything that polls waits.
    let limited = GhError::RateLimited { until: reset };
    assert_eq!(fake.client.paused(), Some(limited.clone()));
    let again = discover(&fake.client, &trailhead, &branches(&["feat/a"]));
    assert_eq!(again, Err(limited));
    assert_eq!(fake.calls().len(), 1);
}

#[test]
fn a_forks_branch_with_the_same_name_is_left_out() {
    let node = |number: u64, more: &str| {
        let url = url(number);
        format!(r#"{{"number":{number},"url":"{url}","state":"MERGED"{more}}}"#)
    };
    let nodes = [
        node(3, r#","isCrossRepository":true"#),
        node(2, r#","isCrossRepository":false"#),
        node(1, ""),
    ];
    let answer = format!(
        r#"{{"data":{{"repository":{{"p0":{{"nodes":[{}]}},"p1":{{"nodes":[{}]}}}}}}}}"#,
        nodes.join(","),
        nodes[0]
    );
    let fake = Fake::new(move |_| Ok(Output::ok(answer.clone())));
    let names = branches(&["feat/a", "feat/b"]);
    let found = discover(&fake.client, &repo("demo/trailhead"), &names).unwrap();
    let numbers: Vec<u64> = found["feat/a"].iter().map(|pr| pr.number).collect();
    assert_eq!(numbers, [2], "nor one GitHub says nothing about");
    assert_eq!(found["feat/b"], [], "asked, and it has none of its own");
    let query = variable(&fake.calls()[0], "query").unwrap();
    assert_eq!(query.matches("isCrossRepository").count(), 2);
}

#[test]
fn many_branches_take_several_calls_and_none_takes_none() {
    let fake = Fake::says(r#"{"data":{"repository":{"p0":{"nodes":[]}}}}"#);
    let names: Vec<String> = (0..45).map(|n| format!("feat/{n}")).collect();
    let found = discover(&fake.client, &repo("demo/trailhead"), &names).unwrap();
    assert_eq!(fake.calls().len(), 3);
    assert_eq!(found["feat/20"], [], "asked, and it has none");
    assert_eq!(query(1).matches("pullRequests").count(), 1);

    let none = discover(&fake.client, &repo("demo/trailhead"), &[]);
    assert_eq!(none.unwrap().len(), 0);
    assert_eq!(fake.calls().len(), 3);
}

#[test]
fn a_failure_is_an_error_when_nothing_was_found() {
    let gone = Fake::says(include_str!("../../../fixtures/github/not_found.json"));
    let found = discover(&gone.client, &repo("demo/nowhere"), &branches(&["a"]));
    assert_eq!(found, Err(GhError::NotFound));
}
