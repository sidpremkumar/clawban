//! GitHubLabelTests, PRLabelTests and PRLabelEditorTests, as far as `gh` runs. The rules are tested in the domain crate.

use clawban_domain::color::HexColor;
use clawban_domain::pr::labels::Label;

use super::*;
use crate::github::GhError;
use crate::github::labels::{self, LabelError, LabelLists, LabelSource};

const LABELS: &str = include_str!("../../../fixtures/github/labels.json");

fn strings(names: &[&str]) -> Vec<String> {
    names.iter().map(|n| (*n).to_owned()).collect()
}

fn trailhead() -> LabelSource {
    LabelSource::Repo(repo("demo/trailhead"))
}

fn list(fake: &Fake) -> Result<Vec<Label>, LabelError> {
    labels::list(&fake.client, &trailhead())
}

fn failed(message: &str) -> LabelError {
    LabelError::Gh(GhError::Failed(message.to_owned()))
}

// GitHubLabelTests

#[test]
fn parse_sorts_by_name_and_skips_nameless_entries() {
    let found = list(&Fake::says(LABELS)).unwrap();
    let names: Vec<_> = found.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(names, ["ai-generated", "Bug", "enhancement"]);
    let bug = Label {
        name: "Bug".to_owned(),
        color: HexColor::parse("d73a4a"),
        description: "Something isn't working".to_owned(),
    };
    assert_eq!(found[1], bug);
    assert_eq!(list(&Fake::says("[]")), Ok(Vec::new()));
}

#[test]
fn result_from_gh_output() {
    let unreadable = Err(LabelError::Gh(GhError::Unreadable));
    assert_eq!(list(&Fake::says("oops")), unreadable);
    assert_eq!(list(&Fake::says(r#"{"name":"x"}"#)), unreadable);
    assert_eq!(
        list(&Fake::fails(1, "no git remotes found")),
        Err(failed("no git remotes found"))
    );
    assert_eq!(
        list(&Fake::fails(2, "  ")),
        Err(failed("gh exited with status 2."))
    );
}

#[test]
fn lists_run_gh_in_the_repo_folder_once_and_again_when_forced() {
    let works = Arc::new(Mutex::new(false));
    let is_up = works.clone();
    let fake = Fake::new(move |_| {
        Ok(if *is_up.lock().unwrap() {
            Output::ok(LABELS)
        } else {
            Output::failed(1, "HTTP 502")
        })
    });
    let folder = tempfile::tempdir().unwrap();
    let source = LabelSource::Folder(folder.path().to_owned());
    let mut lists = LabelLists::default();
    assert_eq!(
        lists.get(&fake.client, &source, false),
        Err(failed("HTTP 502"))
    );
    *works.lock().unwrap() = true;
    assert_eq!(
        lists.get(&fake.client, &source, false).unwrap().len(),
        3,
        "a failure isn't kept"
    );
    lists.get(&fake.client, &source, false).unwrap();
    assert_eq!(fake.calls().len(), 2);
    lists.get(&fake.client, &source, true).unwrap();
    assert_eq!(fake.calls().len(), 3);

    let args = [
        "label",
        "list",
        "--json",
        "name,color,description",
        "--limit",
        "500",
    ];
    assert_eq!(fake.calls()[0], args);
    assert_eq!(fake.gh.calls()[0].folder.as_deref(), Some(folder.path()));
}

#[test]
fn a_gone_folder_fails_without_running_gh() {
    let fake = Fake::says("[]");
    let gone = LabelSource::Folder("/nonexistent/clawban-repo".into());
    let error = labels::list(&fake.client, &gone).unwrap_err();
    assert_eq!(
        error.to_string(),
        "The project folder /nonexistent/clawban-repo doesn't exist."
    );
    assert!(fake.calls().is_empty());
}

// PRLabelTests

#[test]
fn missing_label_from_gh_error() {
    for (error, missing) in [
        (
            "could not add label: 'security-audit' not found\n",
            &["security-audit"][..],
        ),
        (
            "could not add label: 'help wanted' not found",
            &["help wanted"],
        ),
        ("labels not found: foo, bar", &["foo", "bar"]),
        ("Label not found: 'foo'", &["foo"]),
        (
            "GraphQL: Could not resolve to a PullRequest with the number of 9. (repository.pullRequest)",
            &[],
        ),
        ("HTTP 404: Not Found (https://api.github.com/graphql)", &[]),
        ("", &[]),
    ] {
        assert_eq!(labels::missing_in(error), missing, "{error}");
    }
}

fn add(fake: &Fake, name: &str) -> Result<(), LabelError> {
    labels::add(&fake.client, &pr_id("demo/trailhead#1"), &strings(&[name]))
}

#[test]
fn outcome_of_adding_a_label() {
    assert_eq!(add(&Fake::says("https://github.com/…\n"), "x"), Ok(()));
    let missing = Fake::fails(1, "could not add label: 'ai-generated' not found");
    assert_eq!(
        add(&missing, "ai-generated"),
        Err(LabelError::Missing(strings(&["ai-generated"])))
    );
    let offline = Fake::fails(
        1,
        "error connecting to api.github.com\ncheck your internet connection",
    );
    assert_eq!(
        add(&offline, "x"),
        Err(failed("error connecting to api.github.com"))
    );
    assert_eq!(
        add(&Fake::fails(1, ""), "x"),
        Err(failed("gh exited with status 1."))
    );
    let named = Fake::fails(1, "could not add label: 'rate limit' not found");
    assert_eq!(
        add(&named, "rate limit"),
        Err(LabelError::Missing(strings(&["rate limit"])))
    );
    assert_eq!(named.client.paused(), None);
}

// PRLabelEditorTests

#[test]
fn parses_pr_labels() {
    let on = |fake: Fake| labels::on_pr(&fake.client, &pr_id("o/r#1"));
    let two = r#"{"labels":[{"name":"bug","color":"d73a4a"},{"name":"ai-generated"}]}"#;
    assert_eq!(on(Fake::says(two)).unwrap(), ["bug", "ai-generated"]);
    assert_eq!(on(Fake::says(r#"{"labels":[]}"#)).unwrap(), [""; 0]);
    assert!(on(Fake::says("nope")).is_err());
}

#[test]
fn arguments() {
    let fake = Fake::says("[]");
    let pr = pr_id("o/r#1");
    labels::add(&fake.client, &pr, &strings(&["a b", "c"])).unwrap();
    labels::remove(&fake.client, &pr, &strings(&["a"])).unwrap();
    labels::list(&fake.client, &LabelSource::Repo(repo("o/r"))).unwrap();
    let calls = fake.calls();
    let link = "https://github.com/o/r/pull/1";
    assert_eq!(calls[0], ["pr", "edit", link, "--add-label", "a b,c"]);
    assert_eq!(calls[1], ["pr", "edit", link, "--remove-label", "a"]);
    assert_eq!(calls[2][..4], ["label", "list", "-R", "o/r"]);
}
