mod action;
mod board_list;
mod card_list;
mod demo;
mod ids;
mod labels;
mod watches;

use super::link::{GitHubRef, PrLink};
use super::status::card_line;
use super::*;
use crate::board::fixtures::pr;

// PRCardTitleTests

#[test]
fn formats_number_repo_and_title() {
    let link = PrLink {
        owner: "curlimages".into(),
        repo: "curl".into(),
        number: 26918,
    };
    assert_eq!(link.card_title("8.24.0"), "#26918 curlimages/curl 8.24.0");
}

#[test]
fn recognizes_pr_links_only() {
    let is_link = |text| PrLink::pasted(text).is_some();
    assert!(is_link("https://github.com/curlimages/curl/pull/26918"));
    assert!(is_link(
        "  https://github.com/curlimages/curl/pull/26918/files \n"
    ));
    assert!(!is_link("https://github.com/curlimages/curl/issues/26918"));
    assert!(!is_link("https://example.com/curlimages/curl/pull/26918"));
    assert!(!is_link("Fix the login bug"));
}

// QuietCardTests

#[test]
fn pr_line_names_what_matters() {
    let details = |number, review, checks| {
        let mut d = PrDetails::open(
            number,
            format!("https://github.com/demo/x/pull/{number}"),
            "t",
        );
        d.review = review;
        d.checks = checks;
        d
    };
    let (open, merged) = (Some(PrState::Open), Some(PrState::Merged));
    let approved = details(1, PrReview::Approved, PrChecks::Passing);
    let failing = details(1, PrReview::ReviewRequired, PrChecks::Failing);
    let passing = details(2, PrReview::ReviewRequired, PrChecks::Passing);
    assert_eq!(card_line(&[(&pr(1, open), None)]), "PR #1 open");
    assert_eq!(
        card_line(&[(&pr(1, open), Some(&approved))]),
        "PR #1 open, approved"
    );
    let two = [
        (&pr(1, open), Some(&failing)),
        (&pr(2, open), Some(&passing)),
    ];
    assert_eq!(card_line(&two), "2 PRs open, 1 failing");
    assert_eq!(
        card_line(&[(&pr(1, open), None), (&pr(2, merged), None)]),
        "1 PR open, 1 merged"
    );
    assert_eq!(card_line(&[(&pr(1, merged), None)]), "Merged · PR #1");
}

#[test]
fn github_refs_parse_links_and_shorthand() {
    let pull = |repo: &str, number| {
        Some(GitHubRef::PullRequest {
            repo: repo.into(),
            number,
        })
    };
    assert_eq!(
        GitHubRef::parse("https://github.com/o/r/pull/12/files"),
        pull("o/r", 12)
    );
    assert_eq!(GitHubRef::parse("o/r#12"), pull("o/r", 12));
    assert_eq!(GitHubRef::parse("r#12"), pull("r", 12));
    let branch = GitHubRef::Branch {
        repo: "o/r".into(),
        name: "feat/x".into(),
    };
    assert_eq!(
        GitHubRef::parse("https://github.com/o/r/tree/feat/x"),
        Some(branch)
    );
    assert_eq!(GitHubRef::parse("12"), None);
}
