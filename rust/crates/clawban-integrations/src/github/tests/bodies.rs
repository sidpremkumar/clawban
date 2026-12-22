//! PRReviewTests, the parts without GitHub: descriptions, diffs, the file tree and review commands.

use std::collections::HashSet;

use super::*;
use crate::github::action::{self, Context};
use crate::github::body::{Block, blocks, image_urls, proof};
use crate::github::diff::{self, RowKind, Side};
use crate::github::review::{ChangedFile, FileStatus};
use crate::github::tree::{self, Node};
use crate::process::Tool;

fn text(text: &str) -> Block {
    Block::Text(text.to_owned())
}

fn image(url: &str, alt: &str) -> Block {
    Block::Image {
        url: url.to_owned(),
        alt: alt.to_owned(),
    }
}

#[test]
fn body_uses_signed_picture_addresses() {
    let markdown = "Intro\n\n![x](https://github.com/user-attachments/assets/abc)\n\nOutro";
    let html = r#"<p><img class="emoji" src="https://e/1.png"><a href="x"><img
        src="https://private-user-images.githubusercontent.com/1/2.png?jwt=a&amp;b=c" alt="x"></a></p>"#;
    let signed = "https://private-user-images.githubusercontent.com/1/2.png?jwt=a&b=c";
    assert_eq!(
        blocks(markdown, html),
        [text("Intro"), image(signed, "x"), text("Outro")]
    );
}

#[test]
fn body_keeps_addresses_when_counts_differ() {
    let markdown = "![a](https://x/a.png) ![b](https://x/b.png \"title\")";
    let html = r#"<img src="https://s/only.png">"#;
    assert_eq!(
        image_urls(markdown, html),
        ["https://x/a.png", "https://x/b.png"]
    );
}

#[test]
fn body_cleans_html_and_comments() {
    let markdown = "<!-- template -->\n<details><summary>More</summary>\n\nHidden **text**\n</details>\n\
        [![badge](https://b/x.svg)](https://link)";
    assert_eq!(
        blocks(markdown, ""),
        [
            text("**More**\n\n\nHidden **text**"),
            image("https://b/x.svg", "badge")
        ]
    );
}

#[test]
fn body_img_tag_without_markdown() {
    let tag = r#"<IMG width="400" data-src="no" alt="shot" src="https://user-images/x.png">"#;
    assert_eq!(
        blocks(tag, ""),
        [image("https://user-images/x.png", "shot")]
    );
}

#[test]
fn body_keeps_what_only_looks_like_html_or_a_picture() {
    let plain = "a < b, <https://x.y>, <pre>c</pre>, !important, ![open, link, <img>, é";
    assert_eq!(blocks(plain, ""), [text(plain)]);
    assert_eq!(blocks("![local](file:///etc/passwd)", ""), []);
    assert_eq!(blocks("one<br/>two", ""), [text("one\ntwo")]);
    assert_eq!(blocks("<!-- never closed", ""), [text("<!-- never closed")]);
}

#[test]
fn body_gives_missions_their_proof() {
    let section = proof("## What\nx\n\n## Proof\n1. Ran it.\n\n## Notes\n");
    assert_eq!(section.as_deref(), Some("1. Ran it."));
}

// Diffs

#[test]
fn diff_numbers_and_anchors() {
    let patch = "@@ -10,3 +20,4 @@ func f()\n keep\n-gone\n+new1\n+new2\n tail\n\\ No newline at end of file";
    let rows = diff::parse(patch);
    let kinds: Vec<_> = rows.iter().map(|r| r.kind).collect();
    assert_eq!(
        kinds,
        [
            RowKind::Hunk,
            RowKind::Context { old: 10, new: 20 },
            RowKind::Removed { old: 11 },
            RowKind::Added { new: 21 },
            RowKind::Added { new: 22 },
            RowKind::Context { old: 12, new: 23 },
            RowKind::Note,
        ]
    );
    assert_eq!(rows[2].text, "gone");
    assert_eq!(rows[2].anchor(), Some((Side::Left, 11)));
    assert_eq!(rows[3].anchor(), Some((Side::Right, 21)));
    assert_eq!((rows[0].anchor(), rows[6].anchor()), (None, None));
}

#[test]
fn diff_two_hunks_and_trailing_newline() {
    let rows = diff::parse("@@ -1 +1 @@\n-a\n+b\n@@ -50,2 +50,2 @@\n x\n-y\n+z\n");
    let y = rows.iter().find(|r| r.text == "y").unwrap();
    assert_eq!(y.kind, RowKind::Removed { old: 51 });
    assert_eq!(rows.last().unwrap().kind, RowKind::Added { new: 51 });
    assert_eq!(diff::parse(""), []);
}

#[test]
fn excerpt() {
    let rows = diff::parse("@@ -1,2 +1,2 @@\n a\n-b\n+c");
    assert_eq!(diff::excerpt(&rows, Side::Right, 1, 2), " a\n+c");
}

// The file tree

fn file(path: &str) -> ChangedFile {
    ChangedFile {
        path: path.to_owned(),
        previous_path: None,
        status: FileStatus::Modified,
        additions: 1,
        deletions: 0,
        patch: None,
    }
}

fn names(nodes: &[Node]) -> Vec<&str> {
    nodes.iter().map(|n| n.name.as_str()).collect()
}

#[test]
fn tree_collapses_single_folder_chains() {
    let files = [
        "infra/env/prod/b.tf",
        "infra/env/prod/a.tf",
        "infra/projects/SPEC.md",
        "README.md",
    ];
    let tree = tree::build(&files.map(file));
    // infra holds two folders, so it keeps its row; env/prod shares one.
    assert_eq!(names(&tree), ["infra", "README.md"]);
    assert_eq!(names(tree[0].children()), ["env/prod", "projects"]);
    assert_eq!(names(tree[0].children()[0].children()), ["a.tf", "b.tf"]);
    assert_eq!(tree[0].file_count(), 3);
    let folded = HashSet::from(["infra/env/prod".to_owned()]);
    let rows: Vec<_> = tree::rows(&tree, &folded)
        .into_iter()
        .map(|(node, depth)| (node.name.as_str(), depth))
        .collect();
    assert_eq!(
        rows,
        [
            ("infra", 0),
            ("env/prod", 1),
            ("projects", 1),
            ("SPEC.md", 2),
            ("README.md", 0)
        ]
    );
}

#[test]
fn lone_top_folder_merges_into_one_row() {
    let tree = tree::build(&["src/lib/a.ts", "src/lib/b.ts"].map(file));
    assert_eq!(names(&tree), ["src/lib"]);
    assert_eq!(tree[0].path, "src/lib");
    assert_eq!(tree[0].children().len(), 2);
}

#[test]
fn a_file_that_became_a_folder_shows_as_both() {
    let tree = tree::build(&["notes", "notes/today.md"].map(file));
    assert_eq!(names(&tree), ["notes", "notes"]);
    assert_eq!(tree.iter().map(Node::file_count).sum::<usize>(), 2);
}

#[test]
fn filter() {
    let files = ["a/Readme.md", "b/x.swift"].map(file);
    assert_eq!(tree::filtered(&files, "READ"), files[..1]);
    assert_eq!(tree::filtered(&files, "  ").len(), 2);
}

// Review commands

fn context(pr: &str, title: &str) -> Context {
    Context {
        pr: pr_id(pr),
        head: "feat/x".to_owned(),
        base: "main".to_owned(),
        title: title.to_owned(),
    }
}

#[test]
fn review_action_quotes_placeholders() {
    let out = action::expand("echo {repo} {number} {url}", &context("o/r#5", ""));
    assert_eq!(out, "echo 'o/r' '5' 'https://github.com/o/r/pull/5'");
}

#[test]
fn action_placeholders_both_styles() {
    let command = "a {repo} $REPO_NAME ${PR_NUMBER} {head} $BASE_BRANCH {title} {owner} $HOME ${1:-x} {other} é$";
    assert_eq!(
        action::expand(command, &context("o/r#7", "it's")),
        "a 'o/r' 'r' '7' 'feat/x' 'main' 'it'\\''s' 'o' $HOME ${1:-x} {other} é$"
    );
}

#[test]
fn a_title_with_a_placeholder_in_it_stays_a_title() {
    let title = "{name}; $PR_URL";
    let out = action::expand("echo {title}", &context("o/r#7", title));
    assert_eq!(out, "echo '{name}; $PR_URL'");
}

#[test]
fn action_outcome_reports_status_and_tail() {
    let bad = action::outcome(Ok(Output::failed(2, "boom")));
    assert_eq!(bad.failure.as_deref(), Some("exited with status 2"));
    assert_eq!(bad.output, "boom");
    let long: String = (1..=20).map(|n| format!("line {n}\n")).collect();
    let ok = action::outcome(Ok(Output::ok(long)));
    assert_eq!(ok.failure, None);
    assert!(ok.output.starts_with("line 9\n") && ok.output.ends_with("line 20"));
    let slow = action::outcome(Err(ProcessError::TimedOut {
        tool: Tool::Zsh,
        after: Duration::from_secs(300),
        partial: Box::new(Output::ok("so far")),
    }));
    assert_eq!(slow.failure.as_deref(), Some("timed out after 5 min"));
    assert_eq!(slow.output, "so far");

    let zsh = FakeRunner::always(Ok(Output::ok("")));
    action::run(&zsh, "make review");
    assert_eq!(zsh.calls()[0].tool, Tool::Zsh);
    assert_eq!(zsh.calls()[0].args_text(), ["-lc", "make review"]);
}
