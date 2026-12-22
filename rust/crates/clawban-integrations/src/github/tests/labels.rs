//! GitHubLabelTests, PRLabelTests and PRLabelEditorTests.

use std::collections::HashSet;
use std::path::PathBuf;

use clawban_domain::board::workspace::{RexWorkspace, T3Workspace};
use clawban_domain::card::agent::{AgentStatus, CardAgent};
use clawban_domain::color::HexColor;
use clawban_domain::pr::labels::normalize;

use super::*;
use crate::github::GhError;
use crate::github::labels::{self, Label, LabelError, LabelLists, LabelSource};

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
fn filter_missing_and_toggle() {
    let all = list(&Fake::says(LABELS)).unwrap();
    let found = |query| {
        let found = labels::search(&all, query);
        found.iter().map(|l| l.name.as_str()).collect::<Vec<_>>()
    };
    assert_eq!(found("BUG"), ["Bug"]);
    assert_eq!(found("feature"), ["enhancement"], "in its description");
    assert_eq!(found(" ").len(), 3);

    let picked = strings(&["bug", "security-audit", "AI-generated"]);
    assert_eq!(labels::unknown(&picked, &all), ["security-audit"]);

    let toggled = |name, picked: &[&str]| labels::toggled(&strings(picked), name);
    assert_eq!(toggled("Bug", &["ai-generated"]), ["ai-generated", "Bug"]);
    assert_eq!(toggled("Bug", &["bug", "ai-generated"]), ["ai-generated"]);
    assert_eq!(toggled("help wanted", &[]), ["help wanted"]);
}

fn t3(id: &str, root: &str) -> T3Workspace {
    let json = serde_json::json!({
        "projectID": id, "projectTitle": id.to_uppercase(), "workspaceRoot": root,
    });
    serde_json::from_value(json).unwrap()
}

fn on_project(n: u8, created: i64, id: &str, root: &str) -> Card {
    let mut card = card_at(n, created);
    card.t3 = Some(t3(id, root));
    card
}

fn with_agent(mut card: Card, prs: Vec<PullRequestRef>, started: i64) -> Card {
    let started = Timestamp::from_unix(started);
    let mut agent = CardAgent::new("t", AgentStatus::Running, started);
    agent.pull_requests = prs;
    card.agent = Some(agent);
    card
}

fn folders(cards: &[Card], last: Option<&str>) -> Vec<PathBuf> {
    let repos = labels::card_repos(cards, last);
    repos.into_iter().map(|repo| repo.folder).collect()
}

#[test]
fn card_repos_are_one_per_folder_most_recent_first() {
    let cards = [
        on_project(1, 100, "app", "/r/app"),
        // The agent's start counts over the card's.
        with_agent(on_project(2, 50, "api", "/r/api/"), Vec::new(), 300),
        card_at(3, 999),
        on_project(4, 200, "app2", "/r/app"),
    ];
    let repos = labels::card_repos(&cards, None);
    let found: Vec<_> = repos
        .iter()
        .map(|r| (r.folder.to_str().unwrap(), r.title.as_str()))
        .collect();
    assert_eq!(
        found,
        [("/r/api", "API"), ("/r/app", "APP2")],
        "the most recent card's project names the folder"
    );
    assert_eq!(labels::card_repos(&[card(1)], Some("app")), []);
}

#[test]
fn a_rex_card_uses_its_rex_repo() {
    let mut card = on_project(1, 1, "app", "/r/app");
    let json = serde_json::json!({"repoPath": "/r/rex", "repoTitle": "Rex"});
    let rex: RexWorkspace = serde_json::from_value(json).unwrap();
    card.rex = Some(rex);
    let mut agent = CardAgent::new("t", AgentStatus::Running, Timestamp::from_unix(0));
    agent.runtime = Some(clawban_domain::agent_runtime::RuntimeKind::Rex);
    card.agent = Some(agent);
    assert_eq!(folders(&[card], None), [PathBuf::from("/r/rex")]);
}

#[test]
fn card_repos_put_the_boards_last_task_project_first() {
    let cards = [
        on_project(1, 100, "app", "/r/app"),
        on_project(2, 300, "api", "/r/api"),
    ];
    let (app, api) = (PathBuf::from("/r/app"), PathBuf::from("/r/api"));
    assert_eq!(folders(&cards, Some("app")), [app.clone(), api.clone()]);
    assert_eq!(folders(&cards, Some("gone")), [api, app], "no card uses it");
}

#[test]
fn other_repos_and_text_color() {
    let api = [PathBuf::from("/r/api")];
    let used = ["/r/app", "/r/app/", "/r/api", "/r/api"];
    assert_eq!(labels::other_folders(Some("/r/app"), used), api);
    assert_eq!(labels::other_folders(None, ["/r/api"]), api);
    let takes_dark = |hex| labels::takes_dark_text(HexColor::parse(hex).unwrap());
    assert!(takes_dark("a2eeef") && takes_dark("#ffffff"));
    assert!(!takes_dark("d73a4a") && !takes_dark("000000"));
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
fn parse_trims_dedupes_and_drops_empty() {
    let read = |text: &str| normalize([text]);
    assert_eq!(
        read(" security-audit, ai-generated ,,  , Security-Audit,ai-generated "),
        ["security-audit", "ai-generated"]
    );
    assert_eq!(read(""), [""; 0]);
    assert_eq!(read(" , ,"), [""; 0]);
    assert_eq!(read("help wanted"), ["help wanted"]);
    assert_eq!(normalize(["a, b", "c", " a "]), ["a", "b", "c"]);
}

#[test]
fn labels_section_shows_when_agents_can_open_prs() {
    let own_project = on_project(2, 0, "p", "/r/p");
    let shows = |has_workspace, names: &[&str], cards: &[Card]| {
        labels::shows_settings(has_workspace, &strings(names), cards)
    };
    assert!(shows(true, &[], &[]));
    assert!(!shows(false, &[], &[]));
    assert!(!shows(false, &[], &[card(1)]));
    assert!(shows(false, &[], &[card(1), own_project]));
    assert!(shows(false, &[], &[with_agent(card(1), Vec::new(), 0)]));
    assert!(shows(false, &["ai-generated"], &[]), "to change them");
}

fn labelled_board(names: &[&str]) -> Board {
    let mut board = board();
    board.pr_labels = strings(names);
    board
}

#[test]
fn only_new_open_unlabelled_prs_when_the_board_has_labels() {
    let prs = vec![
        pr(1, PrState::Open),
        pr(2, PrState::Merged),
        pr(3, PrState::Closed),
        pr(4, PrState::Open),
        pr(5, PrState::Open),
    ];
    let mut card = with_agent(card(1), prs, 0);
    card.labelled_prs = vec![url(4)];
    let picked = |board: &Board, among: Option<&HashSet<String>>| {
        let prs = labels::prs_to_label(&card, board, among, |_| None);
        prs.iter().map(|pr| pr.number).collect::<Vec<_>>()
    };
    let board = labelled_board(&["ai-generated"]);
    // 2 and 3 aren't open, 4 was labelled already, 5 isn't new.
    let new = HashSet::from([1, 2, 3, 4].map(url));
    assert_eq!(picked(&board, Some(&new)), [1]);
    assert_eq!(picked(&board, None), [1, 5]);
    assert_eq!(picked(&labelled_board(&[]), Some(&new)), [0; 0]);
    let no_agent = super::card(2);
    assert!(labels::prs_to_label(&no_agent, &board, None, |_| None).is_empty());
}

#[test]
fn github_state_wins_and_drafts_count() {
    let prs = vec![pr(1, PrState::Open), pr(2, PrState::Open), pr(3, None)];
    let card = with_agent(card(1), prs, 0);
    let known = |asked: &str| {
        let (mut merged, mut draft) = (details(1), details(2));
        merged.state = PrState::Merged;
        draft.is_draft = true;
        [merged, draft].into_iter().find(|d| d.url == asked)
    };
    let picked = labels::prs_to_label(&card, &labelled_board(&["x"]), None, known);
    let picked: Vec<_> = picked.iter().map(|pr| pr.number).collect();
    assert_eq!(picked, [2], "1 is merged, and nobody knows about 3");
}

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

    let message = labels::missing_message(&strings(&["x"]), &url(1), &[]);
    assert!(message.starts_with("GitHub has no label \"x\" in demo/trailhead. Create it"));
    let message = labels::missing_message(&strings(&["x"]), &url(1), &strings(&["x"]));
    assert!(message.ends_with(" \"x\" comes from a card's own PR labels, not the board's."));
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
fn applying_ignores_case() {
    let apply = |name, on, names: &[&str]| labels::with(&strings(names), name, on);
    assert_eq!(apply("Bug", false, &["bug", "x"]), ["x"]);
    assert_eq!(apply("y", true, &["x"]), ["x", "y"]);
    assert_eq!(apply("x", true, &["X"]), ["x"]);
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
