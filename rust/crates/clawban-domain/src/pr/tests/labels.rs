//! GitHubLabelTests, PRLabelTests and PRLabelEditorTests, but for what runs `gh`.

use std::collections::HashSet;
use std::path::PathBuf;

use super::demo::*;
use crate::agent_runtime::RuntimeKind;
use crate::board::Board;
use crate::board::workspace::{RexWorkspace, T3Workspace};
use crate::card::Card;
use crate::card::agent::{AgentStatus, CardAgent};
use crate::color::HexColor;
use crate::pr::labels::{self, Label, normalize};
use crate::pr::{PrState, PullRequestRef};
use crate::time::Timestamp;

fn strings(names: &[&str]) -> Vec<String> {
    names.iter().map(|n| (*n).to_owned()).collect()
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
    agent.runtime = Some(RuntimeKind::Rex);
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
    let no_agent = crate::pr::tests::demo::card(2);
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
fn applying_ignores_case() {
    let apply = |name, on, names: &[&str]| labels::with(&strings(names), name, on);
    assert_eq!(apply("Bug", false, &["bug", "x"]), ["x"]);
    assert_eq!(apply("y", true, &["x"]), ["x", "y"]);
    assert_eq!(apply("x", true, &["X"]), ["x"]);
}

#[test]
fn filter_missing_and_toggle() {
    let all = [
        ("ai-generated", ""),
        ("Bug", "Something isn't working"),
        ("enhancement", "New feature or request"),
    ]
    .map(|(name, description)| Label {
        name: name.to_owned(),
        color: None,
        description: description.to_owned(),
    });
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

#[test]
fn a_missing_label_is_named_with_its_repo() {
    let message = labels::missing_message(&strings(&["x"]), &url(1), &[]);
    assert!(message.starts_with("GitHub has no label \"x\" in demo/trailhead. Create it"));
    let message = labels::missing_message(&strings(&["x"]), &url(1), &strings(&["x"]));
    assert!(message.ends_with(" \"x\" comes from a card's own PR labels, not the board's."));
}
