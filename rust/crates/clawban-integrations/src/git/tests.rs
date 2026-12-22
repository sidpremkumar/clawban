use clawban_domain::mission::validator::RepoFiles;

use super::*;
use crate::process::FakeRunner;

/// Answers each git command by its arguments after `-C <folder>`; anything else fails.
fn git_says(answers: &'static [(&'static str, &'static str)]) -> FakeRunner {
    FakeRunner::new(move |run| {
        let asked = run.args_text()[2..].join(" ");
        Ok(match answers.iter().find(|(args, _)| *args == asked) {
            Some((_, said)) => Output::ok(*said),
            None => Output::failed(128, "fatal: no such thing\n"),
        })
    })
}

const HEAD: &str = "rev-parse --abbrev-ref HEAD";
const ORIGIN_HEAD: &str = "symbolic-ref --short refs/remotes/origin/HEAD";

#[test]
fn asks_in_its_folder_without_prompting() {
    let runner = git_says(&[("rev-parse --show-toplevel", "/code/trail head\n")]);
    let git = Git::new(&runner, "/code/trail head/src");
    assert_eq!(git.root(), Ok(PathBuf::from("/code/trail head")));
    let call = &runner.calls()[0];
    assert_eq!(call.tool, Tool::Git);
    assert_eq!(call.args_text()[..2], ["-C", "/code/trail head/src"]);
    assert!(call.env.contains(&("GIT_TERMINAL_PROMPT", "0".into())));
}

#[test]
fn branches_and_the_one_to_start_from() {
    let runner = git_says(&[
        (HEAD, "feat/export\n"),
        (ORIGIN_HEAD, "origin/trunk\n"),
        (
            "for-each-ref --sort=-committerdate --format=%(refname:short) refs/heads",
            "feat/export\ntrunk\n",
        ),
    ]);
    let git = Git::new(&runner, "/code");
    assert_eq!(git.current_branch(), Ok(Some("feat/export".to_owned())));
    assert_eq!(git.default_branch(), Ok(Some("trunk".to_owned())));
    assert_eq!(git.branches().unwrap(), ["feat/export", "trunk"]);

    let no_remote = git_says(&[(HEAD, "main\n")]);
    let git = Git::new(&no_remote, "/code");
    assert_eq!(git.default_branch(), Ok(Some("main".to_owned())));

    let detached = git_says(&[(HEAD, "HEAD\n")]);
    assert_eq!(Git::new(&detached, "/code").current_branch(), Ok(None));
}

#[test]
fn the_tree_lists_every_tracked_file() {
    let runner = git_says(&[(
        "ls-tree -r -z --name-only --full-tree HEAD",
        "README.md\0src/a b.rs\0docs/\u{e9}t\u{e9}.md\0",
    )]);
    let tree = RepoTree::read(&Git::new(&runner, "/code")).unwrap();
    assert_eq!(
        tree.tracked().unwrap(),
        ["README.md", "src/a b.rs", "docs/\u{e9}t\u{e9}.md"]
    );
    assert_eq!(runner.calls()[0].timeout, LIST_FILES);
}

#[test]
fn failures_say_what_went_wrong() {
    let nowhere = FakeRunner::always(Ok(Output::failed(
        128,
        "fatal: not a git repository (or any of the parent directories): .git\n",
    )));
    let git = Git::new(&nowhere, "/tmp");
    assert_eq!(git.root(), Err(GitError::NotARepository));
    assert_eq!(git.is_repo(), Ok(false));
    assert_eq!(git.default_branch(), Err(GitError::NotARepository));

    let none = FakeRunner::always(Err(ProcessError::NotInstalled(Tool::Git)));
    assert_eq!(
        Git::new(&none, "/tmp").is_repo(),
        Err(GitError::NotInstalled)
    );

    let odd = git_says(&[]);
    assert_eq!(
        Git::new(&odd, "/tmp").origin_url(),
        Err(GitError::Failed("fatal: no such thing".to_owned()))
    );
}

#[test]
fn branch_names_that_could_mean_something_else_are_refused() {
    for good in ["main", "feat/a-1", "v1.2.3", "clawban/x_y"] {
        assert!(is_valid_ref(good), "{good}");
    }
    let long = "a".repeat(121);
    for bad in [
        "", "-rf", "../up", "a..b", "a//b", "a/", "a.", "a.lock", "a.lock/b", "a/.b", "a b",
        "a@{1}", "h\u{e9}", "a\n", &long,
    ] {
        assert!(!is_valid_ref(bad), "{bad:?}");
    }
}
