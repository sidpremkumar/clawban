use std::sync::Arc;

use clawban_domain::ids::CardId;
use clawban_domain::pr::list::{PrFilter, PrItem};
use clawban_domain::pr::status::ShownState;
use clawban_domain::pr::{PrChecks, PrDetails, PrMergeable, PrReview, PrState, PullRequestRef};
use clawban_domain::time::{Clock, Span, Timestamp};
use clawban_engine::command::{CardCommand, CardField};
use clawban_engine::outbound::Act;
use clawban_engine::ports::Openable;
use clawban_integrations::github::Client;
use clawban_integrations::process::{FakeRunner, Invocation, Output, ProcessError, Tool};
use clawban_kit::theme::Theme;
use clawban_kit::ui::DryRunNotice;
use clawban_store::settings::PrTarget;
use rune::Key;

use super::fixtures::demo;
use super::github::{Ask, FromGitHub, Pulls, Reading, Trouble};
use super::menu::{Pick, entries};
use super::review::{help, label, reviewable};
use super::rows::row_key;
use super::scenes::Fixed;
use super::state::{LIST, STEP};
use super::{clock, hover, review};
use crate::screens::bridge::outside;
use crate::screens::bridge::tests::{NONE, focus, has, settle, tab_reaches_everything, type_text};
use crate::screens::card::hands::live_rig;
use crate::shell::command::{Command, PrSite, ZoomStep};
use crate::shell::route::Route;
use crate::testing::Rig;

fn url(number: u64) -> String {
    format!("https://github.com/demo/trailhead/pull/{number}")
}

fn item(number: u64, state: Option<PrState>, details: Option<PrDetails>) -> PrItem {
    PrItem {
        card: CardId::from_bytes([0; 16]),
        pr: PullRequestRef {
            number,
            url: url(number),
            state,
            repository: None,
        },
        details,
    }
}

const OPEN: Option<PrState> = Some(PrState::Open);

fn details(number: u64) -> PrDetails {
    PrDetails {
        review: PrReview::ReviewRequired,
        checks: PrChecks::Passing,
        ..PrDetails::open(number, url(number), format!("PR {number}"))
    }
}

fn numbers(items: &[PrItem]) -> Vec<u64> {
    items.iter().map(|item| item.pr.number).collect()
}

fn open_with(source: impl Pulls + 'static) -> Rig {
    let mut rig = Rig::new();
    rig.update(|app, _| app.prs_mut().source = Some(Arc::new(source)));
    rig.run(Command::PullRequests);
    settle(&mut rig);
    rig
}

fn open() -> Rig {
    open_in(Rig::new())
}

fn open_in(mut rig: Rig) -> Rig {
    rig.run(Command::PullRequests);
    settle(&mut rig);
    rig
}

fn opened(rig: &Rig) -> Vec<String> {
    let opened = rig.fakes().opener.opened().into_iter();
    let urls = opened.filter_map(|what| match what {
        Openable::Url(url) => Some(url),
        _ => None,
    });
    urls.collect()
}

// `PRReviewButtonTests.swift`

#[test]
fn only_open_and_draft_prs_are_reviewable() {
    let draft = PrDetails {
        is_draft: true,
        ..details(5)
    };
    let items = [
        item(1, OPEN, None),
        item(2, Some(PrState::Merged), None),
        item(3, Some(PrState::Closed), None),
        item(4, None, None),
        item(5, OPEN, Some(draft)),
    ];
    assert_eq!(numbers(&reviewable(&items)), [1, 5]);
}

#[test]
fn github_state_wins_over_the_runtimes() {
    let merged = PrDetails {
        state: PrState::Merged,
        ..details(1)
    };
    let items = [item(1, OPEN, Some(merged)), item(2, None, Some(details(2)))];
    assert_eq!(numbers(&reviewable(&items)), [2]);
}

#[test]
fn the_most_urgent_comes_first() {
    let draft = PrDetails {
        is_draft: true,
        ..details(1)
    };
    let approved = PrDetails {
        review: PrReview::Approved,
        ..details(2)
    };
    let failing = PrDetails {
        checks: PrChecks::Failing,
        ..details(3)
    };
    let items = [
        item(1, OPEN, Some(draft)),
        item(2, OPEN, Some(approved)),
        item(3, OPEN, Some(failing)),
        item(4, OPEN, Some(details(4))),
    ];
    assert_eq!(numbers(&reviewable(&items)), [3, 4, 2, 1]);
}

#[test]
fn without_prs_there_is_nothing_to_review() {
    assert!(reviewable(&[]).is_empty());
    assert!(reviewable(&[item(1, Some(PrState::Merged), None)]).is_empty());
}

#[test]
fn the_review_buttons_label_and_help() {
    assert_eq!(label(1), "Review");
    assert_eq!(label(3), "Review 3");
    let help_for = |number, target| help(&[item(number, OPEN, None)], target);
    assert_eq!(
        help_for(12, PrTarget::Browser),
        "Review PR #12 in the browser"
    );
    assert_eq!(help_for(12, PrTarget::LinearApp), "Review PR #12 in Linear");
    assert_eq!(
        help_for(12345, PrTarget::DonzoCode),
        "Review PR #12345 in Donzo Code"
    );
    let two = [item(1, OPEN, None), item(2, OPEN, None)];
    assert_eq!(
        help(&two, PrTarget::Browser),
        "Choose which of 2 open PRs to review"
    );
}

// `PRHoverCardTests.swift`

fn facts(d: &PrDetails, state: ShownState) -> Vec<String> {
    let facts = hover::facts(&Theme::default(), d, state);
    facts.into_iter().map(|fact| fact.text).collect()
}

fn approved() -> PrDetails {
    PrDetails {
        review: PrReview::Approved,
        additions: Some(12),
        deletions: Some(3),
        ..details(1)
    }
}

#[test]
fn an_open_pr_shows_checks_and_review() {
    assert_eq!(
        facts(&approved(), ShownState::Open),
        ["Open", "Checks passing", "Approved"]
    );
}

#[test]
fn a_merged_pr_drops_checks_and_review() {
    assert_eq!(facts(&approved(), ShownState::Merged), ["Merged"]);
}

#[test]
fn conflicts_and_auto_merge_show() {
    let d = PrDetails {
        checks: PrChecks::Pending,
        review: PrReview::None,
        mergeable: PrMergeable::Conflicting,
        auto_merge: true,
        ..approved()
    };
    assert_eq!(
        facts(&d, ShownState::Open),
        ["Open", "Checks running", "Conflicts", "Auto-merge"]
    );
}

#[test]
fn the_footer_shows_the_size_of_the_change() {
    let now: Timestamp = "2026-03-01T12:00:00Z".parse().unwrap();
    let mut d = approved();
    assert_eq!(
        hover::footer(&d, ShownState::Open, now).as_deref(),
        Some("+12 −3")
    );
    d.merged_at = Some(now - Span::hours(3));
    assert_eq!(
        hover::footer(&d, ShownState::Merged, now).as_deref(),
        Some("+12 −3 · merged 3h ago")
    );
}

// Reading through `gh`

const OPEN_PRS: &str = r#"{"data":{"rateLimit":{"remaining":4000,"resetAt":"2026-03-01T13:00:00Z"},
"repository":{"pullRequests":{"pageInfo":{"hasNextPage":false,"endCursor":null},"nodes":[
{"number":7,"url":"https://github.com/demo/trailhead/pull/7","title":"Seven","state":"OPEN",
"reviewDecision":"APPROVED","labels":{"nodes":[{"name":"bug","color":"d73a4a"}]},"commits":{"nodes":[{"commit":{"statusCheckRollup":{"state":"SUCCESS"}}}]}}]}}}}"#;
const LINKED: &str = r#"{"data":{"r0":{"p0":{"number":3,"url":"https://github.com/demo/trailhead/pull/3",
"title":"Three","state":"MERGED"}}}}"#;

type Said = Result<Output, ProcessError>;

/// A Mac whose folders are clones of `demo/trailhead`, and whose `gh` answers this.
fn github(gh: impl Fn(&str) -> Said + Send + Sync + 'static) -> (FromGitHub, Arc<FakeRunner>) {
    let answer = move |call: &Invocation| match call.tool {
        Tool::Git => Ok(Output::ok("git@github.com:demo/trailhead.git\n")),
        _ => gh(&call.args_text().join(" ")),
    };
    let runner = Arc::new(FakeRunner::new(answer));
    let clock: Arc<dyn Clock> = Rig::new().fakes().clock.clone();
    let source = FromGitHub {
        client: Arc::new(Client::new(runner.clone(), clock)),
        runner: runner.clone(),
    };
    (source, runner)
}

fn ask() -> Ask {
    Ask {
        folders: vec!["/a/trailhead".to_owned(), "/b/trailhead".to_owned()],
        linked: vec![url(7), url(3)],
    }
}

#[test]
fn each_repo_is_read_once_and_then_the_cards_own() {
    let (source, runner) = github(|said| {
        Ok(Output::ok(if said.contains("pullRequest(number:3)") {
            LINKED
        } else {
            OPEN_PRS
        }))
    });
    let read = source.read(&ask());
    assert_eq!(read.trouble, None);
    let [repo] = &read.repos[..] else {
        panic!("two folders are one repo: {read:?}");
    };
    assert_eq!(repo.repo.to_string(), "demo/trailhead");
    let seven = &repo.pulls[0];
    assert_eq!(
        (seven.number, seven.checks, seven.review),
        (7, PrChecks::Passing, PrReview::Approved)
    );
    assert_eq!(seven.labels[0].name, "bug");
    let linked: Vec<_> = read.linked.iter().map(|pr| pr.number).collect();
    assert_eq!(linked, [3], "7 is among the open ones");
    let calls = runner.calls();
    let gh: Vec<_> = calls.iter().filter(|call| call.tool == Tool::Gh).collect();
    assert_eq!(gh.len(), 2, "labels come with the rest");
    for call in gh {
        let said = call.args_text().join(" ");
        assert!(said.starts_with("api graphql") && !said.contains("mutation"));
    }
}

fn trouble(said: impl Fn() -> Said + Send + Sync + 'static) -> (Option<Trouble>, usize) {
    let (source, runner) = github(move |_| said());
    let trouble = source.read(&ask()).trouble;
    let calls = runner.calls();
    (trouble, calls.iter().filter(|c| c.tool == Tool::Gh).count())
}

#[test]
fn each_way_github_fails_has_its_own_name_and_ends_the_reading() {
    let missing = || Err(ProcessError::NotInstalled(Tool::Gh));
    assert_eq!(trouble(missing), (Some(Trouble::NoGh), 1));
    let signed_out = || Ok(Output::failed(4, "To get started, run: gh auth login"));
    assert_eq!(trouble(signed_out), (Some(Trouble::SignedOut), 1));
    let offline = || {
        Ok(Output::failed(
            1,
            "error connecting to api.github.com\ncheck your internet connection",
        ))
    };
    assert_eq!(trouble(offline), (Some(Trouble::Offline), 1));
    let limited = || Ok(Output::failed(1, "API rate limit exceeded"));
    let (why, calls) = trouble(limited);
    assert!(matches!(why, Some(Trouble::RateLimited { .. })), "{why:?}");
    assert_eq!(calls, 1);
    // A repo that can't be seen says nothing of the others.
    let gone = || Ok(Output::failed(1, "HTTP 404: Not Found"));
    let (why, calls) = trouble(gone);
    assert!(matches!(why, Some(Trouble::Other(_))), "{why:?}");
    assert_eq!(calls, 2);
}

#[test]
fn what_couldnt_be_read_again_is_kept() {
    let failed = Reading {
        trouble: Some(Trouble::Offline),
        ..Reading::default()
    };
    let kept = failed.clone().over(Some(demo()));
    assert_eq!((kept.repos, kept.linked), (demo().repos, demo().linked));
    assert_eq!(kept.trouble, Some(Trouble::Offline));
    let new = Reading::default().over(Some(demo()));
    assert_eq!(new, Reading::default(), "what is gone from GitHub goes");
}

#[test]
fn a_time_is_written_as_a_clock_has_it() {
    let at: Timestamp = "2026-03-01T00:05:00Z".parse().unwrap();
    assert_eq!(clock(at, Span::seconds(0)), "12:05 AM");
    assert_eq!(clock(at, Span::hours(-8)), "4:05 PM");
    assert_eq!(clock(at, Span::hours(12)), "12:05 PM");
}

// The screen

#[test]
fn a_press_and_return_open_one_by_the_settings() {
    let mut rig = open();
    assert_eq!(focus(&rig), LIST);
    rig.key(Key::Down, NONE);
    rig.key(Key::Enter, NONE);
    let second = rig.app().listed_urls()[1].clone();
    // The app on every link's other end is there, so a pull request goes to Linear.
    assert_eq!(opened(&rig).len(), 1);
    let number = second.rsplit('/').next().unwrap().to_owned();
    assert!(opened(&rig)[0].contains(&number), "{:?}", opened(&rig));
    rig.click(&row_key(&url(43)));
    assert!(opened(&rig)[1].contains("43"));
    assert_eq!(rig.app().prs().unwrap().at, 7);
}

#[test]
fn the_tabs_and_the_search_narrow_it() {
    let mut rig = open();
    let shown = |rig: &Rig| rig.app().listed_urls();
    assert_eq!(shown(&rig).len(), 8);
    rig.click("prs-tab-Merged");
    assert_eq!(shown(&rig), [41, 32, 27, 25].map(url));
    rig.click("prs-tab-All");
    rig.click(super::state::FIELD);
    type_text(&mut rig, "search #3");
    settle(&mut rig);
    assert_eq!(shown(&rig), [36, 34, 32].map(url));
    type_text(&mut rig, "zzz");
    settle(&mut rig);
    assert!(has(&rig, "No matching pull requests"));
    rig.click("prs-clear");
    assert_eq!(shown(&rig).len(), 12);
    assert_eq!(rig.app().prs().unwrap().filter, PrFilter::All);
}

#[test]
fn review_offers_a_choice_and_opens_all() {
    let mut rig = open();
    rig.click(review::BUTTON);
    settle(&mut rig);
    assert!(has(&rig, "Review which PR?"));
    type_text(&mut rig, "trip");
    settle(&mut rig);
    rig.click("prs-open-all");
    let opened = opened(&rig);
    assert_eq!(opened.len(), 2);
    assert!(opened[0].contains("37") && opened[1].contains("38"));
    settle(&mut rig);
    assert!(!has(&rig, "Review which PR?"));

    rig.click(review::BUTTON);
    settle(&mut rig);
    rig.key(Key::Escape, NONE);
    settle(&mut rig);
    assert!(!rig.app().prs().unwrap().picking);
    assert_eq!(focus(&rig), review::BUTTON);
}

#[test]
fn a_card_shows_while_the_pointer_rests_on_a_row() {
    let mut rig = open();
    let (x, y) = rig.rt.find(&row_key(&url(37))).unwrap();
    rig.rt.pointer_move(x, y);
    rig.frames();
    assert!(!has(&rig, "Changes requested"), "not at once");
    settle(&mut rig);
    assert!(has(&rig, "Changes requested"));
    assert!(has(&rig, "clawban/undo-delete"));
    rig.rt.pointer_move(700.0, 10.0);
    settle(&mut rig);
    settle(&mut rig);
    assert!(!has(&rig, "Changes requested"));
}

#[test]
fn a_rows_card_opens_on_its_board() {
    let mut rig = open();
    let view = rig.app().view().unwrap();
    let board = rig.board("Trailhead");
    let mut cards = view.cards_on(board);
    let card = cards.find(|card| card.title.starts_with("Export")).unwrap();
    rig.click(&format!("pr-card-{}", url(42)));
    assert_eq!(rig.app().main_route(), Some(Route::Board));
    assert_eq!(rig.app().card, Some(card.id));
}

#[test]
fn a_right_click_offers_what_swifts_menu_does() {
    let titles = |url: &str| -> Vec<String> {
        let entries = entries(12, url).into_iter();
        entries.map(|(title, _)| title).collect()
    };
    assert_eq!(
        titles(&url(12)),
        [
            "Open",
            "Open on GitHub",
            "Open in Linear",
            "Copy Link",
            "Copy #12"
        ]
    );
    assert!(!titles("https://example.com/12").contains(&"Open in Linear".to_owned()));
    let mut rig = open();
    rig.update(|app, tx| app.take_pull_pick(&Pick::On(PrSite::GitHub), 42, &url(42), tx));
    assert_eq!(opened(&rig), [url(42)]);
}

#[test]
fn hundreds_are_shown_a_few_at_a_time() {
    let mut reading = demo();
    let first = reading.repos[0].pulls[1].clone();
    reading.repos[0].pulls = (100..400)
        .map(|number| PrDetails {
            number,
            url: url(number),
            ..first.clone()
        })
        .collect();
    let mut rig = open_with(Fixed(reading));
    let rows = |rig: &Rig| {
        let elements = rig.rt.elements();
        elements.iter().filter(|e| e.role == "option").count()
    };
    assert_eq!(rows(&rig), STEP);
    rig.update(|_, tx| tx.scroll_into_view_in(LIST, "prs-more"));
    settle(&mut rig);
    rig.click("prs-more");
    assert_eq!(rows(&rig), 2 * STEP);
}

/// What is drawn of the list, top to bottom: what a screen reader says of each row and of the card in it.
fn drawn(rig: &Rig) -> Vec<String> {
    let elements = rig.rt.elements();
    let of = elements.iter().filter(|e| {
        let key = e.key.as_deref().unwrap_or_default();
        e.role == "option" || key.starts_with("pr-card-")
    });
    of.filter_map(|e| e.label.clone()).collect()
}

#[test]
fn the_rows_are_these_in_this_order() {
    let mut rig = open();
    rig.click("prs-tab-All");
    settle(&mut rig);
    assert_eq!(
        drawn(&rig),
        [
            "Pull request #36, Save a search and run it again, Open, Checks failing",
            "Show the card Trail search with filters and saved queries",
            "Pull request #42, Add an Export button to the trail page, Open, Checks pending",
            "Show the card Export button on the trail page",
            "Pull request #31, Draw the elevation chart on the trail page, Open, Checks passing",
            "Show the card Trail page with an elevation chart",
            "Pull request #37, Undo deleting a trip, Open, Checks passing",
            "Show the card Ask before deleting a trip",
            "Pull request #38, Ask before deleting a trip, Open, Checks passing",
            "Show the card Ask before deleting a trip",
            "Pull request #35, Filter trails by length and grade, Open, Checks passing",
            "Show the card Trail search with filters and saved queries",
            "Pull request #34, Index trail names for search, Open, Checks pending",
            "Show the card Trail search with filters and saved queries",
            "Pull request #43, Update the map tiles library, Draft, Checks pending",
            "Pull request #41, Write a trail as GPX, Merged",
            "Show the card GPX writer for a trail",
            "Pull request #32, Search trails by name, Merged",
            "Show the card Trail search with filters and saved queries",
            "Pull request #27, Stop the map tiles flickering on zoom, Merged",
            "Show the card Fix map tiles flickering on zoom",
            "Pull request #25, Sign in with an email link, Merged",
            "Show the card Sign in with email links",
        ]
    );
}

/// What was made again while `act` ran and in the redraws after it: all pull requests, the listing and the picks, and how
/// many rows.
fn redone(rig: &mut Rig, act: impl FnOnce(&mut Rig)) -> ([u64; 3], usize) {
    let so_far = |rig: &Rig| {
        let lists = &rig.app().prs().unwrap().lists;
        (lists.counts(), lists.built.get())
    };
    let (lists, built) = so_far(rig);
    act(rig);
    for _ in 0..10 {
        rig.rt.invalidate();
        rig.rt.frame(1.0 / 60.0);
    }
    let now = so_far(rig);
    let made = std::array::from_fn(|at| now.0[at] - lists[at]);
    (made, now.1 - built)
}

#[test]
fn a_redraw_lists_nothing_again() {
    let mut rig = open();
    let lists = &rig.app().prs().unwrap().lists;
    assert!(
        lists.counts()[1] > 0 && lists.built.get() >= 8,
        "it is drawn from them"
    );
    assert_eq!(redone(&mut rig, |_| {}), ([0; 3], 0), "drawn again");
    let down = |rig: &mut Rig| rig.key(Key::Down, NONE);
    assert_eq!(
        redone(&mut rig, down),
        ([0; 3], 2),
        "the row left and the next"
    );
    let same = |rig: &mut Rig| rig.click("prs-refresh");
    assert_eq!(redone(&mut rig, same), ([0; 3], 0), "GitHub says the same");

    // One change, and all it changes is made once.
    let merged = |rig: &mut Rig| rig.click("prs-tab-Merged");
    assert_eq!(redone(&mut rig, merged), ([0, 1, 0], 4), "a filter");
    rig.click("prs-tab-Open");
    let pick = |rig: &mut Rig| rig.click(review::BUTTON);
    assert_eq!(redone(&mut rig, pick), ([0, 0, 1], 8), "the picker opens");
    let typed = |rig: &mut Rig| type_text(rig, "trip");
    assert_eq!(redone(&mut rig, typed), ([0, 0, 1], 2), "a search in it");
    rig.key(Key::Escape, NONE);
    rig.click(super::state::FIELD);
    let typed = |rig: &mut Rig| type_text(rig, "trip");
    assert_eq!(redone(&mut rig, typed), ([0, 1, 0], 2), "a search");
}

#[test]
fn a_row_shows_what_changed_behind_it() {
    let mut rig = open();
    let view = rig.app().view().unwrap();
    let cards = view.cards_on(rig.board("Trailhead"));
    let mut cards = cards.filter(|card| card.title.starts_with("Export"));
    let id = cards.next().unwrap().id;
    let rename = |rig: &mut Rig| {
        let title = CardField::Title("Zeppelin".to_owned());
        rig.update(|app, tx| {
            app.apply(CardCommand::Edit(id, vec![title]), tx).unwrap();
        });
    };
    let (lists, _) = redone(&mut rig, rename);
    assert_eq!(lists, [1, 1, 0], "the cards");
    assert!(drawn(&rig).contains(&"Show the card Zeppelin".to_owned()));

    let relabel = |rig: &mut Rig| {
        rig.update(|app, _| {
            for details in app.prs_mut().details_mut(&url(42)) {
                "Export to GPX".clone_into(&mut details.title);
            }
        });
    };
    let (lists, _) = redone(&mut rig, relabel);
    assert_eq!(lists, [1, 1, 0], "what is known of one");
    assert!(drawn(&rig).iter().any(|row| row.contains("Export to GPX")));

    let zoom = |rig: &mut Rig| rig.run(Command::Zoom(ZoomStep::Bigger));
    assert_eq!(redone(&mut rig, zoom), ([0, 0, 0], 8), "how rows are drawn");
}

/// Counts how often it is asked, and is out of requests from then on.
struct Counted(std::sync::atomic::AtomicUsize);

impl Pulls for Counted {
    fn paused(&self) -> Option<Trouble> {
        let was_asked = self.0.load(std::sync::atomic::Ordering::SeqCst) > 0;
        was_asked.then_some(Trouble::Offline)
    }

    fn read(&self, _: &Ask) -> Reading {
        self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Reading {
            trouble: Some(Trouble::Offline),
            ..demo()
        }
    }
}

#[test]
fn a_pause_holds_reading_back_until_the_user_asks() {
    let source = Arc::new(Counted(0.into()));
    let mut rig = Rig::new();
    let given = source.clone();
    rig.update(|app, _| app.prs_mut().source = Some(given));
    let asked = || source.0.load(std::sync::atomic::Ordering::SeqCst);
    rig.run(Command::PullRequests);
    assert_eq!(asked(), 1);
    rig.run(Command::ToggleBridge);
    rig.run(Command::PullRequests);
    settle(&mut rig);
    assert_eq!(asked(), 1);
    assert!(has(&rig, "GitHub can't be reached."));
    rig.click("prs-retry");
    assert_eq!(asked(), 2);
}

#[test]
fn all_of_it_is_reached_and_named() {
    let mut rig = open();
    let reached = tab_reaches_everything(&mut rig);
    for key in [LIST, review::BUTTON, "prs-refresh"] {
        assert!(reached.iter().any(|k| k == key), "{key}: {reached:?}");
    }
    assert!(has(
        &rig,
        "Pull request #36, Save a search and run it again, Open, Checks failing"
    ));
}

/// The entries of the Labels submenu: the words, whether it has a check, and whether it can be picked.
fn labels_of(rig: &Rig, url: &str) -> Vec<(String, bool, bool)> {
    let menu = rig.app().labels_menu(url).unwrap();
    let entries = menu.entries().iter().filter_map(|entry| match entry {
        rune::PopupEntry::Item(item) => Some((
            item.title().to_owned(),
            item.is_checked(),
            item.is_enabled(),
        )),
        _ => None,
    });
    entries.collect()
}

#[test]
fn the_menu_has_the_repos_labels_with_a_check_on_its_own() {
    let mut rig = open();
    assert_eq!(
        labels_of(&rig, &url(42)),
        [("Loading labels…".to_owned(), false, false)]
    );
    rig.update(|app, tx| app.point_at_pull(&url(42), true, tx));
    let labels = labels_of(&rig, &url(42));
    assert!(labels.len() > 1, "{labels:?}");
    assert!(labels.iter().all(|(_, _, can)| *can));
    for (name, is_on, _) in &labels {
        assert_eq!(*is_on, name == "enhancement", "{name}");
    }
    assert!(rig.app().labels_menu("https://example.com/12").is_none());
}

/// A label that isn't on #42.
fn other_label(rig: &Rig) -> String {
    let labels = labels_of(rig, &url(42)).into_iter();
    labels
        .filter(|(_, is_on, _)| !is_on)
        .map(|(name, ..)| name)
        .next()
        .unwrap()
}

#[test]
fn picking_a_label_is_a_dry_run_without_leave() {
    let mut rig = open_in(outside::rig());
    rig.update(|app, tx| app.point_at_pull(&url(42), true, tx));
    let name = other_label(&rig);
    let before = labels_of(&rig, &url(42));
    rig.update(|app, tx| app.toggle_pull_label(&url(42), &name, tx));
    assert!(has(&rig, DryRunNotice::TITLE));
    let wanted = Act::AddLabels {
        pull: url(42),
        labels: vec![name],
    };
    let held = outside::withheld(&rig).into_iter();
    let held: Vec<Act> = held
        .filter(|act| matches!(act, Act::AddLabels { .. }))
        .collect();
    assert_eq!(held, [wanted]);
    assert_eq!(labels_of(&rig, &url(42)), before, "nothing changed");
}

#[test]
fn with_leave_a_label_goes_on_and_off_once_each() {
    let (rig, written) = live_rig();
    let mut rig = open_in(rig);
    rig.update(|app, tx| app.point_at_pull(&url(42), true, tx));
    let name = other_label(&rig);
    let is_on = |rig: &Rig| {
        labels_of(rig, &url(42))
            .iter()
            .any(|(n, on, _)| *n == name && *on)
    };
    for adds in [true, false] {
        rig.update(|app, tx| app.toggle_pull_label(&url(42), &name, tx));
        settle(&mut rig);
        assert_eq!(is_on(&rig), adds);
        let sent = std::mem::take(&mut *written.labels.lock().unwrap());
        assert_eq!(sent, [(url(42), adds, vec![name.clone()])]);
    }
    assert!(!has(&rig, DryRunNotice::TITLE));
}
