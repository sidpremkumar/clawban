//! What `gh` and the user's shell are asked for each act.

use std::sync::Arc;

use clawban_domain::pr::action::{Context, expand};
use clawban_domain::pr::ids::RepoId;
use clawban_integrations::github::review::Side;
use clawban_integrations::process::{FakeRunner, Output, Tool};
use serde_json::{Value, json};

use super::*;
use crate::outbound::fakes::FakeHands;
use crate::outbound::live::{LiveRefused, Permit, ShippedApp};
use crate::outbound::{Answer, Fate, Hands, OutboundError};
use crate::ports::fakes::FakeClock;
use crate::testing::T0;

fn pr() -> PrId {
    PrId::parse("https://github.com/acme/trailhead/pull/4").unwrap()
}

fn draft() -> DraftComment {
    DraftComment {
        path: "src/map.rs".to_owned(),
        line: 12,
        start_line: Some(10),
        side: Side::Right,
        body: "why?".to_owned(),
    }
}

fn logins() -> Vec<String> {
    vec!["ann".to_owned(), "bo".to_owned()]
}

fn command() -> ShellCommand {
    let context = Context {
        pr: pr(),
        head: "map-tiles".to_owned(),
        base: "main".to_owned(),
        title: "Tiles; rm -rf /".to_owned(),
    };
    expand("review {url} --title {title}", &context)
}

/// One of each act, with what the log says of it and what is then run: the start of its arguments, and what goes in
/// by stdin.
fn every_act() -> Vec<(GitHubAct, &'static str, Vec<&'static str>, Option<Value>)> {
    let post = |path| vec!["api", "-X", "POST", path, "--input", "-"];
    let reviewers = "repos/acme/trailhead/pulls/4/requested_reviewers";
    let link = "https://github.com/acme/trailhead/pull/4";
    let thread = "PRRT_1".to_owned();
    let resolved = |resolved| GitHubAct::SetResolved {
        pr: pr(),
        thread: "PRRT_1".to_owned(),
        resolved,
    };
    let line = json!({
        "path": "src/map.rs", "line": 12, "side": "RIGHT", "start_line": 10, "start_side": "RIGHT", "body": "why?",
    });
    let mut line_at_head = line.clone();
    line_at_head["commit_id"] = json!("sha");
    vec![
        (
            GitHubAct::Comment {
                pr: pr(),
                body: "Nice".to_owned(),
            },
            "comment on acme/trailhead#4: Nice",
            post("repos/acme/trailhead/issues/4/comments"),
            Some(json!({"body": "Nice"})),
        ),
        (
            GitHubAct::LineComment {
                pr: pr(),
                head_sha: "sha".to_owned(),
                comment: draft(),
            },
            "comment on acme/trailhead#4 at src/map.rs:12: why?",
            post("repos/acme/trailhead/pulls/4/comments"),
            Some(line_at_head),
        ),
        (
            GitHubAct::SubmitReview {
                pr: pr(),
                head_sha: "sha".to_owned(),
                verdict: Verdict::RequestChanges,
                summary: "See below".to_owned(),
                comments: vec![draft()],
            },
            "request changes on acme/trailhead#4 with 1 line comments: See below",
            post("repos/acme/trailhead/pulls/4/reviews"),
            Some(json!({
                "event": "REQUEST_CHANGES", "commit_id": "sha", "body": "See below", "comments": [line],
            })),
        ),
        (
            GitHubAct::Reply {
                pr: pr(),
                thread,
                body: "Done".to_owned(),
            },
            "reply to PRRT_1 on acme/trailhead#4: Done",
            vec!["api", "graphql"],
            None,
        ),
        (
            resolved(true),
            "resolve PRRT_1 on acme/trailhead#4",
            vec!["api", "graphql"],
            None,
        ),
        (
            resolved(false),
            "reopen PRRT_1 on acme/trailhead#4",
            vec!["api", "graphql"],
            None,
        ),
        (
            GitHubAct::RequestReviewers {
                pr: pr(),
                logins: logins(),
            },
            "ask ann, bo to review acme/trailhead#4",
            post(reviewers),
            Some(json!({"reviewers": ["ann", "bo"]})),
        ),
        (
            GitHubAct::RemoveReviewers {
                pr: pr(),
                logins: logins(),
            },
            "stop asking ann, bo to review acme/trailhead#4",
            vec!["api", "-X", "DELETE", reviewers, "--input", "-"],
            Some(json!({"reviewers": ["ann", "bo"]})),
        ),
        (
            GitHubAct::RerunFailed(WorkflowRun {
                repo: RepoId::new("acme", "trailhead").unwrap(),
                id: 77,
            }),
            "rerun the failed jobs of run 77 in acme/trailhead",
            vec!["run", "rerun", "77", "--failed", "--repo", "acme/trailhead"],
            None,
        ),
        (
            GitHubAct::Merge {
                pr: pr(),
                method: MergeMethod::Squash,
                as_admin: true,
            },
            "merge acme/trailhead#4 as admin: Squash and merge",
            vec!["pr", "merge", link, "--squash", "--admin"],
            None,
        ),
        (
            GitHubAct::RunAction {
                pr: pr(),
                command: command(),
            },
            "run for acme/trailhead#4: review \"${CLAWBAN_PR_URL}\" --title \"${CLAWBAN_PR_TITLE}\"",
            vec![
                "-lc",
                "review \"${CLAWBAN_PR_URL}\" --title \"${CLAWBAN_PR_TITLE}\"",
            ],
            None,
        ),
    ]
}

/// An act of several calls, so it isn't in [`every_act`].
fn post_image(placement: Placement, png: &[u8]) -> GitHubAct {
    GitHubAct::PostImage {
        pr: pr(),
        picture: Picture {
            png: png.into(),
            name: "Plan".to_owned(),
            alt: "The plan".to_owned(),
            caption: Some("Where it stands".to_owned()),
        },
        placement,
    }
}

/// A gate with leave, and a `gh` for [`post_image`]: the repo has no assets branch yet, and storing a picture ends with
/// `stored`.
fn live_for_images(stored: i32) -> (Outbound, Arc<FakeRunner>) {
    let runner = Arc::new(FakeRunner::new(move |call| {
        let args = call.args_text().join(" ");
        Ok(if args.contains("git/ref/heads") {
            Output::failed(1, "gh: Not Found (HTTP 404)")
        } else if args.contains("PUT") && stored != 0 {
            Output::failed(stored, "gh: Resource not accessible (HTTP 403)")
        } else {
            Output::ok(r#"{"sha": "abc", "body": "Fixes it."}"#)
        })
    }));
    let clock = Arc::new(FakeClock::at(T0));
    let hands = FakeHands::on_github(runner.clone(), clock.clone());
    (hands.live(clock), runner)
}

/// A gate with leave, whose programs answer `output`.
fn live(status: i32, output: &str) -> (Outbound, Arc<FakeRunner>) {
    let runner = Arc::new(FakeRunner::always(Ok(Output {
        status: Some(status),
        stdout: output.into(),
        stderr: Vec::new(),
    })));
    let clock = Arc::new(FakeClock::at(T0));
    let hands = FakeHands::on_github(runner.clone(), clock.clone());
    (hands.live(clock), runner)
}

#[test]
fn a_dry_run_writes_each_github_act_down_and_sends_nothing() {
    let out = Outbound::dry_run(Arc::new(FakeClock::at(T0)));
    for (act, says, ..) in every_act() {
        assert_eq!(out.change_github(&act), Ok(Answer::DryRun));
        let entry = out.entries().pop().unwrap();
        assert_eq!(entry.fate, Fate::DryRun);
        assert_eq!(entry.act.to_string(), says);
    }
    assert_eq!(out.entries().len(), every_act().len());
    assert_eq!(out.summary(), "dry-run, 0 sent");
}

#[test]
fn with_leave_each_github_act_is_sent_once_and_written_down() {
    for (act, says, args, stdin) in every_act() {
        let (out, runner) = live(0, r#"{"data": {}}"#);
        let done = out.change_github(&act).unwrap().done().unwrap();
        let calls = runner.calls();
        let [call] = &calls[..] else {
            panic!("{says}: {calls:?}")
        };
        let given: Vec<_> = call.args.iter().map(|a| a.to_str().unwrap()).collect();
        assert_eq!(given[..args.len()], args, "{says}");
        if let Some(stdin) = stdin {
            let sent: Value = serde_json::from_slice(call.stdin.as_ref().unwrap()).unwrap();
            assert_eq!(sent, stdin, "{says}");
        }
        let is_action = matches!(act, GitHubAct::RunAction { .. });
        assert_eq!(call.tool, if is_action { Tool::Zsh } else { Tool::Gh });
        assert_eq!(matches!(done, GitHubDone::Ran(_)), is_action, "{says}");

        let entries = out.entries();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].fate, Fate::Done);
        assert_eq!(entries[0].act.to_string(), says);
        assert_eq!(out.summary(), "live, 1 sent");
    }
}

#[test]
fn a_thread_is_answered_resolved_and_reopened_by_its_id() {
    let sent = |act: &GitHubAct| {
        let (out, runner) = live(0, r#"{"data": {}}"#);
        out.change_github(act).unwrap();
        let call = runner.calls().remove(0);
        format!("{:?} {:?}", call.args, call.stdin.map(String::from_utf8))
    };
    let of_threads: Vec<String> = every_act()
        .iter()
        .filter(|(_, _, args, _)| args[..] == ["api", "graphql"])
        .map(|(act, ..)| sent(act))
        .collect();
    let [reply, resolve, reopen] = &of_threads[..] else {
        panic!("{of_threads:?}")
    };
    assert!(of_threads.iter().all(|sent| sent.contains("PRRT_1")));
    assert!(reply.contains("Done") && reply.contains("addPullRequestReviewThreadReply"));
    assert!(resolve.contains("resolveReviewThread") && !resolve.contains("unresolveReviewThread"));
    assert!(reopen.contains("unresolveReviewThread"));
}

#[test]
fn a_review_command_gets_its_values_as_variables_and_says_how_it_went() {
    let (out, runner) = live(3, "two problems\n");
    let act = GitHubAct::RunAction {
        pr: pr(),
        command: command(),
    };
    let done = out.change_github(&act);
    let outcome = action::Outcome {
        failure: Some("exited with status 3".to_owned()),
        output: "two problems".to_owned(),
    };
    assert_eq!(done, Ok(Answer::Done(GitHubDone::Ran(outcome))));
    let call = runner.calls().remove(0);
    assert!(!format!("{:?}", call.args).contains("rm -rf"));
    let title = ("CLAWBAN_PR_TITLE", "Tiles; rm -rf /".into());
    assert!(call.env.contains(&title), "{:?}", call.env);
}

#[test]
fn githubs_refusal_comes_back() {
    let (out, _) = live(1, r#"{"message": "Validation Failed"}"#);
    let act = &every_act()[0].0;
    let refused = out.change_github(act);
    assert!(
        matches!(refused, Err(OutboundError::Failed(_))),
        "{refused:?}"
    );
}

#[test]
fn a_github_act_is_held_once_the_shipped_app_opens_its_data() {
    let app = Arc::new(crate::outbound::fakes::FakeApp::default());
    let permit = Permit::ask(
        Arc::new(|| crate::outbound::live::Origin::ImportedFromReal),
        Arc::clone(&app) as Arc<dyn ShippedApp>,
    );
    let hands = FakeHands::shared();
    let out = Outbound::live(
        Arc::clone(&hands) as Arc<dyn Hands>,
        permit.unwrap(),
        Arc::new(FakeClock::at(T0)),
    );
    *app.has_lock.lock().unwrap() = true;
    let held = out.change_github(&every_act()[0].0);
    assert_eq!(held, Err(OutboundError::Held(LiveRefused::DataInUse)));
    assert!(hands.take().is_empty());
}

#[test]
fn a_dry_run_posts_no_picture() {
    let out = Outbound::dry_run(Arc::new(FakeClock::at(T0)));
    for (placement, says) in [
        (Placement::Comment, "comment"),
        (Placement::Description, "description"),
    ] {
        let act = post_image(placement, b"png");
        assert_eq!(out.change_github(&act), Ok(Answer::DryRun));
        let entry = out.entries().pop().unwrap();
        assert_eq!(entry.fate, Fate::DryRun);
        assert_eq!(
            entry.act.to_string(),
            format!("put the picture Plan on acme/trailhead#4 ({says}): Where it stands")
        );
    }
    assert_eq!(out.summary(), "dry-run, 0 sent");
}

#[test]
fn with_leave_a_picture_is_stored_then_posted_and_written_down_without_its_bytes() {
    let post = |path: &str| format!("api -X POST repos/acme/trailhead/{path} --input -");
    let link = "https://github.com/acme/trailhead/pull/4";
    let ends = [
        (Placement::Comment, vec![post("issues/4/comments")]),
        (
            Placement::Description,
            vec![
                format!("pr view {link} --json body"),
                format!("pr edit {link} --body-file -"),
            ],
        ),
    ];
    for (placement, end) in ends {
        let (out, runner) = live_for_images(0);
        let act = post_image(placement, b"png");
        let done = out.change_github(&act).unwrap().done().unwrap();
        let GitHubDone::Posted(posted) = done else {
            panic!("{done:?}")
        };
        let path = pictures::asset_path(4, "Plan", b"png");
        assert_eq!(posted.url, pictures::image_url(&pr().repo, &path));
        let markdown = format!("Where it stands\n\n![The plan]({})", posted.url);
        assert_eq!(posted.markdown, markdown);

        let mut calls = vec![
            "api repos/acme/trailhead/git/ref/heads/clawban-assets --silent".to_owned(),
            post("git/trees"),
            post("git/commits"),
            post("git/refs"),
            format!("api -X PUT repos/acme/trailhead/contents/{path} --input -"),
        ];
        calls.extend(end);
        let ran = runner.calls();
        let ran: Vec<_> = ran.iter().map(|call| call.args_text().join(" ")).collect();
        assert_eq!(ran, calls);

        let entries = out.entries();
        let [entry] = &entries[..] else {
            panic!("{entries:?}")
        };
        assert_eq!(entry.fate, Fate::Done);
        assert_eq!(entry.act, Act::ChangeGitHub(post_image(placement, b"")));
        assert_eq!(out.summary(), "live, 1 sent");
    }
}

#[test]
fn a_picture_that_isnt_stored_or_is_too_large_is_not_posted() {
    let (out, runner) = live_for_images(1);
    let refused = out.change_github(&post_image(Placement::Comment, b"png"));
    let said = refused.unwrap_err().to_string();
    assert!(said.contains("storing the picture") && said.contains("403"));
    let last = runner.calls().pop().unwrap().args_text();
    assert!(last.contains(&"PUT".to_owned()), "{last:?}");

    let (out, runner) = live_for_images(0);
    let large = vec![0; pictures::SIZE_LIMIT + 1];
    let refused = out.change_github(&post_image(Placement::Comment, &large));
    assert!(refused.unwrap_err().to_string().contains("smaller"));
    assert!(runner.calls().is_empty());
}
