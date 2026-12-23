//! `PRReviewTests.swift`: what doesn't need a window.

use std::collections::BTreeMap;

use clawban_domain::board::Board;
use clawban_domain::board::review::{
    BoardReviewAction, ReviewBuddy, ReviewConfig, ReviewPr, ReviewPreset,
};
use clawban_domain::card::Card;
use clawban_domain::card::agent::{AgentStatus, CardAgent};
use clawban_domain::color::HexColor;
use clawban_domain::coordinator::CoordinatorThread;
use clawban_domain::ids::{BuddyId, ThreadId};
use clawban_domain::pr::ids::PrId;
use clawban_domain::pr::status::ShownState;
use clawban_domain::pr::{PrMergeable, PrReview, PrState, PullRequestRef};
use clawban_domain::time::{Span, Timestamp};
use clawban_engine::demo::NOW;
use clawban_integrations::github::review::{
    CheckOutcome, MergeState, PrDetail, PrSummary, ReviewState, Reviewer, ReviewerName,
};
use clawban_kit::theme::{Appearance, Theme, ThemeDefinition};
use clawban_kit::tokens::Tokens;
use clawban_store::settings::ReviewAction;

use super::super::demo::{self, Demo, person};
use super::super::github::Reads;
use super::super::parts::state_of;
use super::super::rules::{self, Cta, Verdicts, cta};
use super::super::{bar, words};
use crate::screens::prs::parts::label_color;
use crate::testing::Rig;

fn after(seconds: i64) -> Timestamp {
    NOW + Span::seconds(seconds)
}

fn detail() -> PrDetail {
    Demo.detail(&demo::id("trailhead", 37).unwrap()).unwrap()
}

fn id(name: &str) -> PrId {
    PrId::parse(name).unwrap()
}

fn pr(name: &str) -> PrSummary {
    PrSummary {
        id: id(name),
        author: None,
        updated_at: Some(after(100)),
        ..detail().summary
    }
}

fn pin(name: &str) -> ReviewPr {
    id(name).into()
}

fn numbers<'a>(prs: impl IntoIterator<Item = &'a PrSummary>) -> Vec<u64> {
    prs.into_iter().map(|pr| pr.id.number).collect()
}

fn round_trip(config: &ReviewConfig) -> ReviewConfig {
    serde_json::from_str(&serde_json::to_string(config).unwrap()).unwrap()
}

fn talk(id: &str) -> CoordinatorThread {
    CoordinatorThread::new(ThreadId::new(id), NOW)
}

fn buddy(name: &str, prs: &[&str]) -> ReviewBuddy {
    ReviewBuddy {
        id: BuddyId::random_from([7; 16]),
        name: name.to_owned(),
        emoji: "🦉".to_owned(),
        thread: talk("buddy"),
        prs: prs.iter().map(|&pr| pr.to_owned()).collect(),
        created_at: NOW,
        retired_at: None,
    }
}

/// A board of the demo's, to change.
fn board() -> Board {
    let rig = Rig::new();
    let view = rig.app().view().unwrap();
    view.board(rig.board("Chores")).unwrap().clone()
}

#[test]
fn a_board_without_a_review_reads_back() {
    let plain = Board {
        review: None,
        ..board()
    };
    let text = serde_json::to_string(&plain).unwrap();
    assert!(
        !text.contains("\"review\""),
        "older copies have no such key"
    );
    assert!(
        serde_json::from_str::<Board>(&text)
            .unwrap()
            .review
            .is_none()
    );

    let config = ReviewConfig {
        selected: Some(pin("a/b#1")),
        threads: [("a/b#1".to_owned(), talk("t1"))].into(),
        ..ReviewConfig::default()
    };
    let reviews = Board {
        review: Some(config.clone()),
        ..plain
    };
    let text = serde_json::to_string(&reviews).unwrap();
    let back: Board = serde_json::from_str(&text).unwrap();
    assert_eq!(back.review, Some(config));
}

#[test]
fn a_boards_cards_seed_the_queue() {
    let card = |numbers: &[u64], at: i64| {
        let mut card: Card = {
            let rig = Rig::new();
            let view = rig.app().view().unwrap();
            view.all_cards().iter().next().unwrap().clone()
        };
        let mut agent = CardAgent::new(ThreadId::new("x"), AgentStatus::Unknown, NOW);
        agent.pull_requests = numbers
            .iter()
            .map(|number| PullRequestRef {
                number: *number,
                url: format!("https://github.com/o/r/pull/{number}"),
                state: None,
                repository: None,
            })
            .collect();
        card.agent = Some(agent);
        card.updated_at = after(at);
        card
    };
    let cards = [card(&[1], 1), card(&[2, 1], 2)];
    let found = rules::of_cards(&cards);
    // The card that changed last first, each pull request once.
    assert_eq!(found, [pin("o/r#2"), pin("o/r#1")]);
}

#[test]
fn an_answer_points_at_lines() {
    let at = words::citation;
    assert_eq!(at("`src/a.swift:42`"), Some(("src/a.swift".to_owned(), 42)));
    assert_eq!(at("src/a.swift:42-50").unwrap().0, "src/a.swift");
    assert_eq!(at("http://x"), None);
    assert_eq!(at("note: later"), None);
}

#[test]
fn what_is_named_in_the_chat() {
    assert_eq!(words::of_lines("a.swift", 5, 5), "`a.swift:5`");
    assert_eq!(words::of_lines("a.swift", 9, 5), "`a.swift:5-9`");
    let comment = words::of_comment(Some("bo"), Some(("a.swift", Some(3))), "fix this");
    assert!(
        comment.contains("@bo's comment on `a.swift:3`"),
        "{comment}"
    );
}

#[test]
fn a_buddy_reads_back_with_what_it_was_told() {
    let owl = buddy("Reviewer", &["o/r#1", "o/r#2"]);
    let config = ReviewConfig {
        active_buddy: Some(owl.id),
        buddies: vec![owl],
        ..ReviewConfig::default()
    };
    let back = round_trip(&config);
    assert_eq!(back, config);
    assert_eq!(rules::shown_buddy(&back).unwrap().name, "Reviewer");
    assert!(rules::has_chat(&back, &id("o/r#1")));
    assert!(!rules::has_chat(&back, &id("o/r#3")));
}

#[test]
fn an_older_config_has_no_buddies() {
    let config: ReviewConfig = serde_json::from_str(r#"{"queries":[],"pinned":[]}"#).unwrap();
    assert!(config.buddies.is_empty());
    assert!(rules::shown_buddy(&config).is_none());
}

#[test]
fn a_buddy_is_told_its_name_and_reviews_nothing() {
    let said = words::buddy_opening("Owl", Some("o/r"));
    assert!(said.contains("\"Owl\""));
    assert!(said.contains("Don't start reviewing"));
}

#[test]
fn a_review_chat_is_told_how_to_ask_a_captain_or_a_mate() {
    let said = words::buddy_opening("Owl", None);
    for part in [
        "clawban_ask_board_mate",
        "[Captain: Name](clawban://board/<board id>/mate)",
        "[Mate: Title](clawban://mission/<mission id>)",
        "board=<board id>",
        "mission=<mission id>",
        "waits for the answer",
        "clawban_canvas_get",
    ] {
        assert!(said.contains(part), "{part}");
    }
}

#[test]
fn own_ones_stay_out_unless_pinned_or_asked_for() {
    let by = |name: &str, login: &str| PrSummary {
        author: Some(person(login)),
        ..pr(name)
    };
    let all = vec![by("o/r#1", "me"), by("o/r#2", "Other"), by("o/r#3", "ME")];
    let pinned = ReviewConfig {
        pinned: vec![pin("o/r#3")],
        ..ReviewConfig::default()
    };
    let kept = rules::without_own(all.clone(), "me", &pinned);
    assert_eq!(numbers(&kept), [2, 3]);
    let asked = ReviewConfig {
        shows_own: true,
        ..ReviewConfig::default()
    };
    assert_eq!(rules::without_own(all, "me", &asked).len(), 3);
}

#[test]
fn hidden_ones_leave_the_queue() {
    let all = [pr("o/r#1"), pr("o/s#2"), pr("o/s#3")];
    let config = ReviewConfig {
        hidden_repos: vec!["o/r".to_owned()],
        hidden: vec![pin("o/s#3")],
        ..ReviewConfig::default()
    };
    assert_eq!(numbers(rules::visible(&all, &config)), [2]);
}

#[test]
fn the_presets_searches() {
    let queries = |preset: ReviewPreset| preset.config().queries;
    assert_eq!(
        queries(ReviewPreset::NeedsReview),
        ["is:pr is:open review-requested:@me"]
    );
    assert_eq!(queries(ReviewPreset::Mine), ["is:pr is:open author:@me"]);
    let mine = ReviewPreset::Mine.config();
    assert_eq!(round_trip(&mine).preset, Some(ReviewPreset::Mine));
}

#[test]
fn it_has_a_chat_of_its_own_or_a_buddys() {
    let config = ReviewConfig {
        threads: [("o/r#1".to_owned(), talk("t"))].into(),
        buddies: vec![buddy("x", &["o/r#2"])],
        ..ReviewConfig::default()
    };
    let has = |name| rules::has_chat(&config, &id(name));
    assert_eq!(
        [has("o/r#1"), has("o/r#2"), has("o/r#3")],
        [true, true, false]
    );
}

#[test]
fn merged_and_closed_ones_never_show() {
    let with = |name, state| PrSummary { state, ..pr(name) };
    let all = vec![
        with("a/b#1", PrState::Open),
        with("a/b#2", PrState::Merged),
        with("a/b#3", PrState::Closed),
    ];
    assert_eq!(numbers(&rules::open_only(all)), [1]);
}

fn owned(names: &[&str]) -> Vec<String> {
    names.iter().map(|&name| name.to_owned()).collect()
}

#[test]
fn the_users_repos_come_first_then_a_to_z() {
    let config = ReviewConfig {
        repo_order: owned(&["z/last", "gone/repo", "m/mid"]),
        ..ReviewConfig::default()
    };
    let repos = owned(&["b/b", "m/mid", "a/a", "z/last"]);
    let ordered = rules::ordered_repos(&config, &repos);
    assert_eq!(ordered, ["z/last", "m/mid", "a/a", "b/b"]);
}

#[test]
fn a_dragged_repo_lands_above_the_target() {
    let order = owned(&["a", "b", "c", "d"]);
    assert_eq!(rules::moving("d", "b", &order), ["a", "d", "b", "c"]);
    assert_eq!(rules::moving("a", "d", &order), ["b", "c", "a", "d"]);
    assert_eq!(rules::moving("b", "zzz", &order), ["a", "c", "d", "b"]);
}

#[test]
fn what_changed_since_it_was_seen_is_flagged() {
    let changed = |name: &str, at| PrSummary {
        updated_at: Some(after(at)),
        ..pr(name)
    };
    let unread = ReviewConfig::default();
    assert!(!rules::is_updated(&unread, &pr("a/b#1")), "not read yet");
    let config = ReviewConfig {
        seen: Some(BTreeMap::from([("a/b#1".to_owned(), after(100))])),
        ..ReviewConfig::default()
    };
    assert!(!rules::is_updated(&config, &changed("a/b#1", 100)));
    assert!(rules::is_updated(&config, &changed("a/b#1", 200)));
    assert!(rules::is_updated(&config, &pr("a/b#2")), "never seen");
}

#[test]
fn a_retired_buddy_is_kept() {
    let mut config = ReviewConfig {
        buddies: vec![buddy("x", &[])],
        ..ReviewConfig::default()
    };
    assert_eq!(rules::live_buddies(&config).count(), 1);
    config.buddies[0].retired_at = Some(NOW);
    assert_eq!(rules::live_buddies(&config).count(), 0);
    assert_eq!(rules::retired_buddies(&config).count(), 1);
}

#[test]
fn folds_and_order_read_back() {
    let config = ReviewConfig {
        collapsed_repos: owned(&["a/b"]),
        repo_order: owned(&["c/d"]),
        seen: Some(BTreeMap::from([("a/b#1".to_owned(), after(5))])),
        ..ReviewConfig::default()
    };
    assert_eq!(round_trip(&config), config);
}

#[test]
fn the_shared_buttons_win_over_the_boards() {
    let config = ReviewConfig {
        actions: Some(vec![BoardReviewAction {
            id: "old".to_owned(),
            title: "Old".to_owned(),
            symbol: None,
            command: "x".to_owned(),
        }]),
        ..ReviewConfig::default()
    };
    let titles = |shared: Option<&Vec<ReviewAction>>| -> Vec<String> {
        let actions = rules::actions(shared, &config).into_iter();
        actions.map(|action| action.title).collect()
    };
    let new = vec![ReviewAction {
        id: "new".to_owned(),
        title: "New".to_owned(),
        symbol: None,
        command: "y".to_owned(),
    }];
    assert_eq!(titles(None), ["Old"]);
    assert_eq!(titles(Some(&new)), ["New"]);
    assert!(titles(Some(&vec![])).is_empty(), "saved without any");
}

#[test]
fn how_long_ago() {
    let ago = |seconds| rules::short_ago(NOW, after(seconds));
    assert_eq!(ago(300), "5m ago");
    assert_eq!(ago(7200), "2h ago");
    assert_eq!(ago(3 * 86_400), "3d ago");
    let compact = |seconds| rules::compact_ago(NOW, after(seconds));
    assert_eq!(compact(20), "now");
    assert_eq!(compact(300), "5m");
    assert_eq!(compact(7200), "2h");
    assert_eq!(compact(3 * 86_400), "3d");
    // After a week it is the day.
    assert!(!compact(8 * 86_400).ends_with('d'));
}

#[test]
fn one_button_leads() {
    let read = |state, review, merge_state, mergeable, outcome| {
        let mut detail = detail();
        detail.summary.state = state;
        detail.summary.review = review;
        detail.merge_state = merge_state;
        detail.mergeable = mergeable;
        detail.checks.truncate(1);
        detail.checks[0].outcome = outcome;
        detail
    };
    let (open, approved) = (PrState::Open, PrReview::Approved);
    let (clean, fits) = (MergeState::Clean, PrMergeable::Mergeable);
    let (passed, failed) = (CheckOutcome::Passed, CheckOutcome::Failed);
    let ready = read(open, approved, clean, fits, passed);
    let merged = read(PrState::Merged, approved, clean, fits, passed);
    assert_eq!(cta(&merged, false, 0), Cta::None);
    // An open form or a kept comment comes before merging.
    assert_eq!(cta(&ready, true, 0), Cta::SubmitReview);
    assert_eq!(cta(&ready, false, 2), Cta::SubmitReview);
    assert_eq!(cta(&ready, false, 0), Cta::Merge);
    for other in [
        read(open, approved, clean, fits, failed),
        read(open, approved, MergeState::Blocked, fits, passed),
        read(open, approved, clean, PrMergeable::Conflicting, passed),
        read(open, PrReview::ReviewRequired, clean, fits, passed),
    ] {
        assert_eq!(cta(&other, false, 0), Cta::Review);
    }
}

#[test]
fn reviewers_are_counted_and_states_are_named() {
    let said = |review| Reviewer {
        who: ReviewerName::Person(person("a")),
        review,
    };
    let all = [
        Some(ReviewState::Approved),
        Some(ReviewState::ChangesRequested),
        None,
        None,
        Some(ReviewState::Commented),
    ];
    let counts = Verdicts::of(&all.map(said));
    let expected = Verdicts {
        approved: 1,
        changes: 1,
        requested: 2,
        commented: 1,
    };
    assert_eq!(counts, expected);
    assert_eq!(counts.total(), 5);

    let shown = |state, is_draft| {
        state_of(&PrSummary {
            state,
            is_draft,
            ..pr("o/r#1")
        })
    };
    assert_eq!(shown(PrState::Open, false), ShownState::Open);
    assert_eq!(shown(PrState::Open, true), ShownState::Draft);
    assert_eq!(shown(PrState::Merged, false), ShownState::Merged);
    assert_eq!(shown(PrState::Closed, false), ShownState::Closed);
}

#[test]
fn a_labels_colour_can_be_read_on_every_theme() {
    let themes = ThemeDefinition::built_in().into_iter().flat_map(|theme| {
        [Appearance::Dark, Appearance::Light].map(|a| Theme::new(theme.palette(a), Tokens::MAC))
    });
    for theme in themes {
        for color in ["#5319e7", "#fbca04", "fbca04"] {
            let ink = label_color(&theme, HexColor::parse(color));
            let ratio = ink.contrast_ratio(theme.p.canvas);
            assert!(ratio >= 4.45, "{color}: {ratio}");
        }
    }
}

#[test]
fn the_bar_shows_as_many_own_buttons_as_fit() {
    // How many there are, and the bar's width.
    let shown = [(0, 1000.0), (4, 380.0), (4, 520.0), (2, 460.0), (4, 1000.0)]
        .map(|(count, width)| bar::inline(count, width).min(count));
    assert_eq!(shown, [0, 0, 1, 2, 3]);
}
