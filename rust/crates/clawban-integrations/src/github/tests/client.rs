//! What each way `gh` can fail turns into. The messages are the ones gh 2.75 prints.

use super::*;
use crate::github::review::{self, Verdict};
use crate::github::{GhError, pr};
use crate::process::Tool;

fn open_prs(fake: &Fake) -> Result<pr::Listed<PrDetails>, GhError> {
    pr::open_prs(&fake.client, &repo("demo/nowhere"))
}

#[test]
fn a_missing_gh_is_not_installed_and_holds_polling_back() {
    let fake = Fake::new(|_| Err(ProcessError::NotInstalled(Tool::Gh)));
    assert_eq!(open_prs(&fake), Err(GhError::NotInstalled));
    assert_eq!(fake.client.paused(), Some(GhError::NotInstalled));
    fake.clock.advance(Span::minutes(10));
    assert_eq!(fake.client.paused(), None, "looked for again by then");
}

#[test]
fn a_gh_without_a_login_is_not_logged_in() {
    let never = Fake::fails(
        4,
        "To get started with GitHub CLI, please run:  gh auth login\n",
    );
    let expired = Fake::new(|_| {
        Ok(Output {
            status: Some(1),
            stdout: br#"{"message":"Bad credentials","status":"401"}"#.to_vec(),
            stderr: b"gh: Bad credentials (HTTP 401)\n".to_vec(),
        })
    });
    for fake in [never, expired] {
        assert_eq!(open_prs(&fake), Err(GhError::NotLoggedIn));
        assert_eq!(fake.client.paused(), Some(GhError::NotLoggedIn));
        fake.client.resume();
        assert_eq!(fake.client.paused(), None);
    }
}

#[test]
fn a_login_that_works_again_ends_the_wait() {
    let signed_in = Arc::new(Mutex::new(false));
    let is_in = signed_in.clone();
    let fake = Fake::new(move |_| {
        Ok(if *is_in.lock().unwrap() {
            Output::ok(include_str!("../../../fixtures/github/open_prs.json"))
        } else {
            Output::failed(4, "please run:  gh auth login")
        })
    });
    assert_eq!(open_prs(&fake), Err(GhError::NotLoggedIn));
    *signed_in.lock().unwrap() = true;
    assert!(
        open_prs(&fake).is_ok(),
        "asked for by hand, so it goes ahead"
    );
    assert_eq!(fake.client.paused(), None);
}

#[test]
fn a_missing_repo_is_not_found() {
    let graphql = Fake::new(|_| {
        Ok(Output {
            status: Some(1),
            stdout: include_bytes!("../../../fixtures/github/not_found.json").to_vec(),
            stderr: b"gh: Could not resolve to a Repository with the name 'demo/nowhere'.\n"
                .to_vec(),
        })
    });
    assert_eq!(open_prs(&graphql), Err(GhError::NotFound));
    let rest = Fake::fails(1, "gh: Not Found (HTTP 404)\n");
    let files = review::files(&rest.client, &pr_id("demo/nowhere#1"));
    assert_eq!(files, Err(GhError::NotFound));
    assert_eq!(rest.client.paused(), None);
}

#[test]
fn a_used_up_rate_limit_says_until_when() {
    // PRFetchTests.testRateLimitErrorText
    for said in [
        "gh: API rate limit exceeded for user ID 1.",
        "gh: You have exceeded a secondary rate limit. (HTTP 403)",
        "HTTP 429: Too Many Requests",
    ] {
        let fake = Fake::fails(1, said);
        let until = fake.clock.time() + Span::minutes(10);
        assert_eq!(
            open_prs(&fake),
            Err(GhError::RateLimited { until }),
            "{said}"
        );
        assert_eq!(fake.client.paused(), Some(GhError::RateLimited { until }));
    }
    let missing = Fake::fails(
        1,
        "gh: Could not resolve to a PullRequest with the number of 9.",
    );
    assert_eq!(open_prs(&missing), Err(GhError::NotFound));

    let structured = Fake::says(r#"{"data":null,"errors":[{"type":"RATE_LIMITED"}]}"#);
    assert!(matches!(
        open_prs(&structured),
        Err(GhError::RateLimited { .. })
    ));
}

#[test]
fn a_pull_request_about_rate_limits_is_no_rate_limit() {
    let fake = Fake::new(|_| {
        let words = r#"{"data":{"repository":{"pullRequests":{"nodes":[{"number":1,"url":"u",
            "title":"Handle HTTP 429 and gh auth login"}]}}}}"#;
        Ok(Output {
            status: Some(1),
            ..Output::ok(words)
        })
    });
    assert_eq!(open_prs(&fake).unwrap().items.len(), 1);
    assert_eq!(fake.client.paused(), None);
}

#[test]
fn other_failures_keep_what_was_said() {
    // PRReviewTests.testFailureCarriesGHsMessage
    let refused = Fake::fails(1, "HTTP 403: Resource not accessible\n");
    let result = review::comment(&refused.client, &pr_id("o/r#1"), "x");
    let error = result.unwrap_err();
    assert_eq!(error.to_string(), "HTTP 403: Resource not accessible");

    let silent = Fake::fails(1, "");
    let said = GhError::Failed("gh exited with status 1.".to_owned());
    assert_eq!(open_prs(&silent), Err(said));

    let slow = Fake::new(|run| {
        Err(ProcessError::TimedOut {
            tool: run.tool,
            after: run.timeout,
            partial: Box::default(),
        })
    });
    assert_eq!(open_prs(&slow), Err(GhError::TimedOut));
    assert_eq!(
        open_prs(&Fake::says("<html>")),
        Err(GhError::Unreadable),
        "a proxy's page, say"
    );
}

#[test]
fn a_refused_part_of_a_mutation_is_a_failure() {
    let fake = Fake::says(
        r#"{"data":{"resolveReviewThread":null},"errors":[{"type":"FORBIDDEN","message":"No access."}]}"#,
    );
    let result = review::set_resolved(&fake.client, "T1", true);
    assert_eq!(result, Err(GhError::Failed("No access.".to_owned())));
}

#[test]
fn gh_never_prompts_and_text_to_post_stays_off_the_command_line() {
    let fake = Fake::says("{}");
    let id = pr_id("o/r#4");
    review::submit(&fake.client, &id, "sha", Verdict::Comment, "secret", &[]).unwrap();
    let call = &fake.gh.calls()[0];
    assert_eq!(call.tool, Tool::Gh);
    assert!(call.env.contains(&("GH_PROMPT_DISABLED", "1".into())));
    assert!(call.env.contains(&("NO_COLOR", "1".into())));
    assert!(!call.args_text().join(" ").contains("secret"));
}
