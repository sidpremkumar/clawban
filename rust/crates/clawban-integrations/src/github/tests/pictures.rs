//! The tests of CanvasPNGTests that put a picture on a pull request.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Value, json};

use super::*;
use crate::github::GhError;
use crate::github::pictures::{
    DESCRIPTION_MARKER, Picture, Placement, Posted, SIZE_LIMIT, appending, asset_path, image_url,
    markdown, post,
};

fn png(bytes: usize) -> Vec<u8> {
    vec![7; bytes]
}

fn picture(bytes: usize) -> Picture {
    Picture {
        png: png(bytes).into(),
        name: "x".to_owned(),
        alt: "alt".to_owned(),
        caption: None,
    }
}

/// A `gh` that answers the calls whose arguments contain one of `answers`' words so, and the others with nothing.
fn fake(answers: &'static [(&'static str, i32, &'static str)]) -> Fake {
    Fake::new(move |run| {
        let args = run.args_text().join(" ");
        let answer = answers.iter().find(|(words, ..)| args.contains(words));
        Ok(match answer {
            Some((_, 0, said)) => Output::ok(*said),
            Some((_, status, said)) => Output::failed(*status, *said),
            None => Output::ok(""),
        })
    })
}

const NO_BRANCH: (&str, i32, &str) = ("git/ref/heads", 1, "gh: Not Found (HTTP 404)");

fn put(fake: &Fake, placement: Placement) -> Result<Posted, GhError> {
    post(&fake.client, &pr_id("o/r#4"), &picture(40), placement)
}

/// What each call was for: its method and path, or its `gh pr` command.
fn steps(fake: &Fake) -> Vec<String> {
    let calls = fake.calls();
    let step = |args: &Vec<String>| match args[1].as_str() {
        "-X" => args[2..4].join(" "),
        _ => args[..2].join(" "),
    };
    calls.iter().map(step).collect()
}

fn stdin(fake: &Fake, call: usize) -> Vec<u8> {
    fake.gh.calls()[call].stdin.clone().unwrap()
}

fn sent(fake: &Fake, call: usize) -> Value {
    serde_json::from_slice(&stdin(fake, call)).unwrap()
}

fn failure(result: Result<Posted, GhError>) -> String {
    result.unwrap_err().to_string()
}

#[test]
fn a_pull_request_is_named_with_its_repo() {
    assert_eq!(pr_id("https://github.com/o/r/pull/12"), pr_id("o/r#12"));
    assert_eq!(pr_id("o/r#7").number, 7);
    for other in ["r#7", "12", "nope", "https://github.com/o/r/tree/main"] {
        assert_eq!(PrId::parse(other), None, "{other}");
    }
}

#[test]
fn a_path_is_stable_for_each_picture_and_safe() {
    let path = |name, bytes| asset_path(3, name, &png(bytes));
    let plan = "Plan & status: v2!";
    assert_eq!(path(plan, 10), path(plan, 10));
    assert_ne!(
        path(plan, 10),
        path(plan, 11),
        "a new one never overwrites it"
    );
    // The hash is `shasum -a 256` of ten bytes of 7.
    assert_eq!(path(plan, 10), "pr-3/plan-status-v2-bf529434.png");
    assert!(path("../../etc", 40).starts_with("pr-3/etc-"));
    assert!(path("!!!", 40).starts_with("pr-3/image-"));
    assert!(path("Äpfel 2", 40).starts_with("pr-3/äpfel-2-"));
    let long = path(&"a".repeat(60), 40);
    assert!(long.starts_with(&format!("pr-3/{}-", "a".repeat(40))));
}

#[test]
fn markdown_and_what_is_added_to_a_description() {
    assert_eq!(markdown("u", "a [b]", None), "![a (b)](u)");
    assert_eq!(markdown("u", "a", Some(" Before ")), "Before\n\n![a](u)");
    assert_eq!(markdown("u", "a\nb", Some(" ")), "![a b](u)");
    let first = appending("![a](u)", "Fixes it.\n");
    assert_eq!(
        first,
        format!("Fixes it.\n\n{DESCRIPTION_MARKER}\n## Images\n\n![a](u)\n")
    );
    let second = appending("![b](v)", &first);
    assert_eq!(second, format!("{first}\n![b](v)\n"), "under one heading");
    assert!(appending("x", "").starts_with(DESCRIPTION_MARKER));
}

#[test]
fn a_placement_is_read_as_it_is_written() {
    for placement in [Placement::Comment, Placement::Description] {
        assert_eq!(Placement::parse(placement.as_str()), Some(placement));
    }
    assert_eq!(Placement::parse("pin"), None);
}

#[test]
fn the_branch_is_made_the_picture_stored_and_the_comment_added() {
    let fake = fake(&[
        NO_BRANCH,
        ("git/trees", 0, r#"{"sha":"tree1"}"#),
        ("git/commits", 0, r#"{"sha":"commit1"}"#),
    ]);
    let plan = Picture {
        name: "Plan".to_owned(),
        alt: "The plan".to_owned(),
        caption: Some("Where it stands".to_owned()),
        ..picture(40)
    };
    let pr = pr_id("https://github.com/o/r/pull/9");
    let posted = post(&fake.client, &pr, &plan, Placement::Comment).unwrap();

    let path = asset_path(9, "Plan", &png(40));
    assert_eq!(posted.url, image_url(&repo("o/r"), &path));
    assert_eq!(
        posted.url,
        format!("https://github.com/o/r/blob/clawban-assets/{path}?raw=true")
    );
    assert_eq!(
        posted.markdown,
        format!("Where it stands\n\n![The plan]({})", posted.url)
    );
    assert_eq!(
        steps(&fake),
        [
            "api repos/o/r/git/ref/heads/clawban-assets".to_owned(),
            "POST repos/o/r/git/trees".to_owned(),
            "POST repos/o/r/git/commits".to_owned(),
            "POST repos/o/r/git/refs".to_owned(),
            format!("PUT repos/o/r/contents/{path}"),
            "POST repos/o/r/issues/9/comments".to_owned(),
        ]
    );
    let tree = &sent(&fake, 1)["tree"];
    assert_eq!(tree.as_array().unwrap().len(), 1);
    assert_eq!(tree[0]["path"], "README.md");
    // Without parents no workflow runs on it.
    assert_eq!(
        sent(&fake, 2),
        json!({"message": "Start the Clawban image branch", "tree": "tree1", "parents": []})
    );
    assert_eq!(
        sent(&fake, 3),
        json!({"ref": "refs/heads/clawban-assets", "sha": "commit1"})
    );
    let content = STANDARD.encode(png(40));
    assert_eq!(
        sent(&fake, 4),
        json!({"message": "Image for #9", "content": content, "branch": "clawban-assets"})
    );
    assert_eq!(sent(&fake, 5), json!({"body": posted.markdown}));
}

#[test]
fn a_branch_that_is_there_is_left_alone() {
    let fake = fake(&[]);
    put(&fake, Placement::Comment).unwrap();
    let steps = steps(&fake);
    assert_eq!(steps.len(), 3, "{steps:?}");
    assert!(steps[1].starts_with("PUT repos/o/r/contents/pr-4/x-"));
}

#[test]
fn a_branch_somebody_else_just_made_is_fine() {
    let fake = fake(&[
        NO_BRANCH,
        ("git/trees", 0, r#"{"sha":"tree1"}"#),
        ("git/commits", 0, r#"{"sha":"commit1"}"#),
        ("git/refs", 1, "gh: Reference already exists (HTTP 422)"),
    ]);
    put(&fake, Placement::Comment).unwrap();
}

#[test]
fn a_picture_goes_at_the_end_of_the_description() {
    let fake = fake(&[("pr view", 0, r#"{"body":"Fixes the thing.\n"}"#)]);
    let posted = put(&fake, Placement::Description).unwrap();
    let steps = steps(&fake);
    assert_eq!(steps[2..], ["pr view", "pr edit"]);
    let edit = [
        "pr",
        "edit",
        "https://github.com/o/r/pull/4",
        "--body-file",
        "-",
    ];
    assert_eq!(fake.calls()[3], edit);
    assert_eq!(
        String::from_utf8(stdin(&fake, 3)).unwrap(),
        format!(
            "Fixes the thing.\n\n{DESCRIPTION_MARKER}\n## Images\n\n![alt]({})\n",
            posted.url
        )
    );
}

/// As in the Swift app, it doesn't replace the earlier one.
#[test]
fn a_second_picture_goes_under_the_first_ones_heading() {
    let fake = fake(&[(
        "pr view",
        0,
        r#"{"body":"Fixes it.\n\n<!-- clawban-images -->\n## Images\n\n![a](u)\n"}"#,
    )]);
    let posted = put(&fake, Placement::Description).unwrap();
    assert_eq!(
        String::from_utf8(stdin(&fake, 3)).unwrap(),
        format!(
            "Fixes it.\n\n{DESCRIPTION_MARKER}\n## Images\n\n![a](u)\n\n![alt]({})\n",
            posted.url
        )
    );
}

#[test]
fn a_picture_that_isnt_stored_is_not_linked_to() {
    let refused = "gh: Resource not accessible (HTTP 403)\nmore";
    for placement in [Placement::Comment, Placement::Description] {
        let fake = Fake::new(move |run| {
            Ok(if run.args_text().contains(&"PUT".to_owned()) {
                Output::failed(1, refused)
            } else {
                Output::ok("")
            })
        });
        assert_eq!(
            failure(put(&fake, placement)),
            "GitHub refused while storing the picture: gh: Resource not accessible (HTTP 403)"
        );
        assert_eq!(steps(&fake).len(), 2, "nothing after the store");
    }
}

#[test]
fn a_picture_over_the_limit_is_refused_before_any_call() {
    let fake = fake(&[]);
    let pr = pr_id("o/r#1");
    let large = picture(SIZE_LIMIT + 1);
    let said = failure(post(&fake.client, &pr, &large, Placement::Comment));
    assert!(said.contains("smaller"), "{said}");
    assert!(fake.calls().is_empty());
    post(&fake.client, &pr, &picture(SIZE_LIMIT), Placement::Comment).unwrap();
}

#[test]
fn a_picture_stored_before_is_not_an_error() {
    let fake = fake(&[(
        "contents/",
        1,
        "gh: Invalid request.\n\n\"sha\" wasn't supplied. (HTTP 422)",
    )]);
    put(&fake, Placement::Comment).unwrap();
    assert_eq!(steps(&fake)[2], "POST repos/o/r/issues/4/comments");
}

#[test]
fn each_failure_says_what_failed_and_ends_it() {
    let cases: [(&'static [_], _, _, _); 6] = [
        (
            &[("git/ref/heads", 1, "gh: Server Error (HTTP 502)")],
            Placement::Comment,
            "checking the clawban-assets branch",
            1,
        ),
        (
            &[NO_BRANCH, ("git/trees", 1, "gh: Git Repository is empty.")],
            Placement::Comment,
            "creating the clawban-assets branch",
            2,
        ),
        (
            &[NO_BRANCH, ("git/trees", 0, "oops")],
            Placement::Comment,
            "creating the clawban-assets branch",
            2,
        ),
        (
            &[("issues/4", 1, "gh: Not Found (HTTP 404)")],
            Placement::Comment,
            "adding the comment",
            3,
        ),
        (
            &[("pr view", 1, "no")],
            Placement::Description,
            "reading the description",
            3,
        ),
        (
            &[("pr view", 0, r#"{"body":""}"#), ("pr edit", 1, "no")],
            Placement::Description,
            "updating the description",
            4,
        ),
    ];
    for (answers, placement, doing, calls) in cases {
        let fake = fake(answers);
        let said = failure(put(&fake, placement));
        let start = format!("GitHub refused while {doing}: ");
        assert!(said.starts_with(&start), "{said}");
        assert_eq!(fake.calls().len(), calls, "{doing}");
    }
    let signed_out = fake(&[("git/ref/heads", 4, "please run: gh auth login")]);
    let refused = put(&signed_out, Placement::Comment);
    assert_eq!(refused, Err(GhError::NotLoggedIn));
}
