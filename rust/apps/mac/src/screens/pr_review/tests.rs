//! The workspace in the whole app, on the demo's pull requests.

mod chat;
mod drafts;
mod hidden;
mod rules;

use std::sync::{Arc, Mutex};

use clawban_domain::board::review::ReviewPr;
use clawban_domain::pr::action::{Context, expand};
use clawban_domain::pr::ids::PrId;
use clawban_engine::command::{BoardCommand, ReviewEdit, SettingsCommand};
use clawban_engine::outbound::{Act, Answer, GitHubAct};
use clawban_engine::ports::Openable;
use clawban_integrations::github::review::{DraftComment, MergeMethod, Side, Verdict, WorkflowRun};
use clawban_kit::ui::DryRunNotice;
use clawban_store::settings::{LinearTarget, ReviewAction};
use rune::{Key, Mods, TextEdit, Tx};

use self::chat::link_project;
use super::act::{ActError, Asked, Hands, OwnButton};
use super::demo::{self, Demo};
use super::queue::{LIST, SEARCH, row_key};
use super::scenes::{self, Bent};
use super::state::{Note, Pull, Shown, Tab};
use super::{bar, detail, diff, files, sheets, threads};
use crate::screens::bridge::outside;
use crate::screens::bridge::tests::{
    CMD, NONE, command_click, focus, has, settle, tab_reaches_everything, type_text,
};
use crate::screens::card::hands::live_rig;
use crate::screens::settings::reviews::SHELL_WARNING;
use crate::shell::route::Route;
use crate::shell::state::AppState;
use crate::testing::Rig;

const SHIFT: Mods = Mods {
    shift: true,
    ..NONE
};
const STORE: &str = "Sources/Trips/TripStore.swift";

fn pr(number: u64) -> PrId {
    demo::id("trailhead", number).unwrap()
}

fn scene_on(mut rig: Rig, name: &str) -> Rig {
    let scene = scenes::ALL.iter().find(|(each, _)| *each == name);
    let scene = scene.unwrap().1;
    rig.update(|app, _| scene(app));
    settle(&mut rig);
    rig
}

fn scene(name: &str) -> Rig {
    scene_on(Rig::new(), name)
}

fn open() -> Rig {
    scene("pr_review/open")
}

fn shown(rig: &Rig) -> Shown {
    rig.app().review_board().unwrap()
}

fn on_show(rig: &Rig) -> PrId {
    rig.app().pull_on_show().unwrap()
}

fn pull(rig: &Rig) -> &Pull {
    rig.app().pull(&on_show(rig)).unwrap()
}

/// Notes what it is told to do, and answers with what it was given.
struct Noted {
    acts: Mutex<Vec<GitHubAct>>,
    answer: Mutex<Result<Answer<String>, ActError>>,
}

impl Hands for Noted {
    fn act(&self, act: &GitHubAct) -> Result<Answer<String>, ActError> {
        self.acts.lock().unwrap().push(act.clone());
        self.answer.lock().unwrap().clone()
    }
}

impl Noted {
    fn in_rig(rig: &mut Rig, answer: Result<Answer<String>, ActError>) -> Arc<Self> {
        let hands = Arc::new(Self {
            acts: Mutex::default(),
            answer: Mutex::new(answer),
        });
        let own = hands.clone();
        rig.update(|app, _| app.reviews_mut().hands = Some(own));
        hands
    }

    fn acts(&self) -> Vec<GitHubAct> {
        self.acts.lock().unwrap().clone()
    }
}

fn done() -> Result<Answer<String>, ActError> {
    Ok(Answer::Done(String::new()))
}

// What is on show

#[test]
fn it_lays_out_with_its_queue_and_the_first_one() {
    let mut rig = open();
    assert_eq!(rig.app().main_route(), Some(Route::PrReview));
    assert_eq!(on_show(&rig), pr(37));
    let root = rig.rt.elements();
    let root = root.iter().find(|e| e.key.as_deref() == Some(super::ROOT));
    let [_, _, width, height] = root.unwrap().rect;
    assert!(width > 0.0 && height > 0.0);
    assert!(rig.rt.find("review-bar").is_some());
    assert!(has(&rig, "Undo deleting a trip"));
    rig.click("review-strip");
    assert!(has(&rig, "Build and test"));
}

/// The board menu's switch between the pull requests and the cards.
#[test]
fn a_review_board_can_show_its_cards_instead() {
    let mut rig = open();
    for (shows_kanban, route) in [(true, Route::Board), (false, Route::PrReview)] {
        rig.update(|app, tx| app.edit_review(ReviewEdit::ShowsKanban(shows_kanban), tx));
        assert_eq!(rig.app().main_route(), Some(route));
        assert!(rig.app().review_board().is_some(), "still a review board");
    }
}

/// The switch over the queue leads to the cards, and the one on the board leads back.
#[test]
fn the_switch_goes_to_the_cards_and_back() {
    let mut rig = open();
    let press = |rig: &mut Rig, name: &str| {
        let segment = rig.rt.find_by_role("radio", name).unwrap();
        rig.rt.click(&segment.path);
        settle(rig);
    };
    press(&mut rig, "Cards");
    assert_eq!(rig.app().main_route(), Some(Route::Board));
    assert_eq!(focus(&rig), "board");
    press(&mut rig, "Review");
    assert_eq!(rig.app().main_route(), Some(Route::PrReview));
    assert_eq!(focus(&rig), LIST);
    assert_eq!(on_show(&rig), pr(37));
}

#[test]
fn each_state_says_what_is_wrong() {
    for (name, words) in [
        ("none", "No pull requests to review"),
        ("offline", "Couldn't read your pull requests"),
        ("pull-failed", "Couldn't read the pull request"),
        ("files-failed", "Couldn't read the files"),
        ("too-large", "more lines"),
        ("action-failed", "Check out exited with status 1"),
    ] {
        let rig = scene(&format!("pr_review/{name}"));
        assert!(has(&rig, words), "{name}");
    }
}

#[test]
fn trying_again_reads_what_failed() {
    for (name, button, words) in [
        ("offline", "review-queue-retry", "Undo deleting a trip"),
        ("pull-failed", "review-retry", "Deleting a trip can't be"),
        ("files-failed", "review-files-retry", "TripStore.swift"),
    ] {
        let mut rig = scene(&format!("pr_review/{name}"));
        rig.update(|app, _| app.reviews_mut().source = Some(Arc::new(Demo)));
        rig.click(button);
        settle(&mut rig);
        assert!(rig.rt.find(button).is_none(), "{name}");
        assert!(has(&rig, words), "{name}");
    }
}

#[test]
fn a_long_diff_shows_more_when_asked() {
    let mut rig = scene("pr_review/too-large");
    let path = "Data/grades.csv";
    let more = format!("diff-more-{path}");
    let before = pull(&rig).limit(path);
    rig.update(|_, tx| tx.scroll_into_view(more.clone()));
    settle(&mut rig);
    rig.click(&more);
    assert!(pull(&rig).limit(path) > before);
}

#[test]
fn what_was_read_stays_when_the_next_read_fails() {
    let mut rig = open();
    rig.update(|app, tx| {
        app.reviews_mut().source = Some(Arc::new(Bent::NoPull));
        let pr = app.pull_on_show().unwrap();
        app.read_pull(&pr, tx);
    });
    assert!(pull(&rig).detail.is_some());
    assert!(has(&rig, "Undo deleting a trip"));
}

// The queue

#[test]
fn the_arrows_go_through_the_queue_and_mark_it_seen() {
    let mut rig = open();
    assert_eq!(focus(&rig), LIST);
    let first = on_show(&rig);
    rig.key(Key::Down, NONE);
    let second = on_show(&rig);
    assert_ne!(first, second);
    let seen = shown(&rig).config.seen.unwrap();
    assert!(seen.contains_key(&second.to_string()));
    rig.key(Key::End, NONE);
    let last = on_show(&rig);
    rig.key(Key::Down, NONE);
    assert_eq!(on_show(&rig), last, "it stops at the end");
    rig.key(Key::Home, NONE);
    assert_eq!(on_show(&rig), first);
    rig.key(Key::Enter, NONE);
    assert_eq!(focus(&rig), detail::TABS);
}

/// The diff keeps room to be read when the chat takes the room beside it.
#[test]
fn the_files_go_above_a_diff_without_room_beside_it() {
    let rect = |rig: &Rig, key: &str| {
        let elements = rig.rt.elements();
        let found = elements.iter().find(|e| e.key.as_deref() == Some(key));
        found.unwrap().rect
    };
    let wide = scene("pr_review/files");
    assert!(rect(&wide, files::DIFFS)[0] > rect(&wide, files::TREE)[0]);
    let narrow = scene("pr_review/files-and-chat");
    let (tree, diffs) = (rect(&narrow, files::TREE), rect(&narrow, files::DIFFS));
    assert_eq!(diffs[0], tree[0]);
    assert!(diffs[1] >= tree[1] + tree[3], "{tree:?} {diffs:?}");
    assert!(diffs[2] >= 320.0, "{diffs:?}");
}

/// The demo has no review board, and `--scene pr_review` is to show one.
#[test]
fn the_plain_scene_shows_a_review_board() {
    let mut rig = Rig::new();
    let boards = |rig: &Rig| rig.app().view().unwrap().boards().len();
    let before = boards(&rig);
    rig.update(|app, _| app.show_route(Route::PrReview));
    settle(&mut rig);
    assert_eq!(rig.app().main_route(), Some(Route::PrReview));
    assert_eq!(on_show(&rig), pr(37));
    rig.update(|app, _| app.show_route(Route::PrReview));
    assert_eq!(boards(&rig), before + 1, "one is enough");
}

/// Return goes to the tab on show, and doesn't press it or the other one.
#[test]
fn return_keeps_the_tab_on_show() {
    let mut rig = scene("pr_review/files");
    rig.key(Key::Enter, NONE);
    settle(&mut rig);
    assert_eq!(focus(&rig), detail::TABS);
    assert_eq!(pull(&rig).tab, Tab::Files);
}

/// The keyboard is in the Bridge's queue, wherever it was before.
#[test]
fn the_bridge_takes_the_keyboard_from_a_field() {
    let mut rig = open();
    rig.click(bar::OPEN_FORM);
    settle(&mut rig);
    assert_eq!(focus(&rig), bar::SUMMARY);
    rig.run(crate::shell::command::Command::ToggleBridge);
    settle(&mut rig);
    let picked = focus(&rig);
    assert!(picked.starts_with("bridge-"), "{picked}");
}

#[test]
fn the_search_narrows_the_queue() {
    let mut rig = open();
    rig.click(SEARCH);
    type_text(&mut rig, "map tiles");
    settle(&mut rig);
    assert!(rig.rt.find(&row_key(&pr(43))).is_some());
    assert!(rig.rt.find(&row_key(&pr(37))).is_none());
}

#[test]
fn hiding_one_takes_it_out_and_adding_it_brings_it_back() {
    let mut rig = open();
    let gone = pr(36);
    rig.update(|app, tx| app.hide_pull(&gone, tx));
    settle(&mut rig);
    assert!(rig.rt.find(&row_key(&gone)).is_none());
    rig.click("review-add");
    settle(&mut rig);
    assert_eq!(focus(&rig), sheets::LINK);
    type_text(&mut rig, "demo/trailhead#36");
    rig.key(Key::Enter, NONE);
    settle(&mut rig);
    assert!(rig.app().reviews().unwrap().sheet.is_none());
    assert_eq!(on_show(&rig), gone);
    let config = shown(&rig).config;
    assert!(config.hidden.is_empty());
    assert_eq!(config.pinned, [ReviewPr::from(gone.clone())]);
    assert!(rig.rt.find(&row_key(&gone)).is_some());
}

#[test]
fn a_repo_is_put_first_and_hidden() {
    let mut rig = open();
    let docs = "demo/trailhead-docs";
    rig.update(|app, tx| app.move_repo(docs, "top", tx));
    let order = |rig: &Rig| {
        let shown = shown(rig);
        let queue = rig.app().review_queue(&shown);
        let groups = super::rules::groups(&queue, &shown.config, "");
        let repos = groups.into_iter().map(|group| group.repo);
        repos.collect::<Vec<_>>()
    };
    assert_eq!(order(&rig)[0], docs);
    rig.update(|app, tx| app.move_repo(docs, "hide", tx));
    assert_eq!(order(&rig), ["demo/trailhead"]);
}

/// ⌘ held names a thing in the chat, and does nothing else.
#[test]
fn a_command_press_names_it_in_the_chat() {
    let mut rig = open();
    let before = on_show(&rig);
    let other = pr(38);
    command_click(&mut rig, &row_key(&other));
    assert_eq!(on_show(&rig), before);
    let asked = &rig.app().reviews().unwrap().chat.question.text;
    assert!(asked.contains(&other.url()), "{asked}");
}

// Files and comments

fn on_files() -> Rig {
    let mut rig = scene("pr_review/files");
    rig.update(|app, tx| {
        app.show_file(STORE, None, tx);
        tx.focus(diff::rows_key(STORE), false);
    });
    settle(&mut rig);
    rig
}

#[test]
fn lines_are_picked_and_commented_with_the_keyboard() {
    let mut rig = on_files();
    rig.key(Key::Down, NONE);
    rig.key(Key::Down, NONE);
    rig.key(Key::Down, SHIFT);
    rig.key(Key::Enter, NONE);
    settle(&mut rig);
    assert_eq!(focus(&rig), threads::LINE_FIELD);
    type_text(&mut rig, "Why?");
    let (lines, _) = pull(&rig).writing.as_ref().unwrap();
    let lines = lines.clone();
    assert!(lines.first() < lines.last(), "{lines:?}");
    // Past "Cancel".
    rig.key(Key::Tab, NONE);
    rig.key(Key::Tab, NONE);
    assert_eq!(focus(&rig), "review-line-keep");
    rig.key(Key::Enter, NONE);
    let kept = &pull(&rig).drafts;
    assert_eq!(kept.len(), 1);
    assert_eq!(
        (kept[0].path.as_str(), kept[0].body.as_str()),
        (STORE, "Why?")
    );
    assert_eq!(kept[0].start_line, Some(lines.first()));
    assert!(pull(&rig).writing.is_none());
    assert!(has(&rig, "Pending — sent with your review"));
    assert!(has(&rig, "Submit Review (1)"));
}

#[test]
fn the_arrow_keys_share_the_diff() {
    let mut rig = on_files();
    let rows = Arc::clone(&pull(&rig).diffs[STORE]);
    let holders = Arc::strong_count(&rows);
    for key in [Key::Down, Key::Down, Key::Up, Key::End, Key::Home] {
        let before = pull(&rig).cursor.as_ref().map(|cursor| cursor.at);
        rig.key(key, NONE);
        let after = pull(&rig).cursor.as_ref().map(|cursor| cursor.at);
        assert_ne!(before, after);
        assert!(Arc::ptr_eq(&rows, &pull(&rig).diffs[STORE]));
        assert_eq!(Arc::strong_count(&rows), holders);
    }
}

#[test]
fn a_file_is_marked_viewed_from_the_tree() {
    let mut rig = on_files();
    rig.update(|_, tx| tx.focus(files::TREE, false));
    rig.frames();
    rig.key(Key::Text(" ".into()), NONE);
    let pr = on_show(&rig);
    assert!(rig.app().viewed_files(&pr).contains(STORE));
    assert!(!pull(&rig).open.contains(STORE), "it folds");
    rig.key(Key::Text(" ".into()), NONE);
    assert!(rig.app().viewed_files(&pr).is_empty());
}

#[test]
fn a_place_in_an_answer_leads_to_its_line() {
    let mut rig = open();
    let link = format!("{STORE}:12");
    rig.update(|app, tx| app.follow_review_link(&link, tx));
    settle(&mut rig);
    let pull = pull(&rig);
    assert_eq!(pull.tab, Tab::Files);
    assert_eq!(pull.cursor.as_ref().unwrap().path, STORE);
}

#[test]
fn a_ticket_in_a_description_opens_where_the_user_has_them_open() {
    let mut rig = open();
    rig.update(|app, tx| {
        let mut links = app.settings().links.clone();
        links.linear = Some(LinearTarget::LinearApp);
        app.apply(SettingsCommand::Links(Box::new(links)), tx)
            .unwrap();
        app.follow_review_link("https://linear.app/acme/issue/TRL-7/a-title", tx);
    });
    let to = "linear://linear.app/acme/issue/TRL-7/a-title".to_owned();
    assert_eq!(rig.fakes().opener.opened(), [Openable::Url(to)]);
}

#[test]
fn another_pull_request_opens_at_its_top() {
    let mut rig = open();
    let top = |rig: &Rig| rig.rt.find("review-threads").unwrap().1;
    let first = top(&rig);
    rig.update(|_, tx| tx.scroll_to_instant("review-conversation", 0.0, 60.0));
    settle(&mut rig);
    assert!(top(&rig) < first, "it scrolled");
    let other = pr(36);
    rig.update(|app, tx| app.show_pull(&other, tx));
    settle(&mut rig);
    assert_eq!(on_show(&rig), other);
    assert!((top(&rig) - first).abs() < 0.5, "{} not {first}", top(&rig));
}

// What leaves Clawban

/// Everything that would change something on GitHub, or run a command.
fn everything(app: &mut AppState, tx: &mut Tx) -> Vec<&'static str> {
    let on = app.pull_on_show().unwrap();
    let mut notices = Vec::new();
    let mut hear = |app: &mut AppState, what: &'static str| {
        assert!(!app.pull_mut(&on).is_busy, "{what}");
        notices.push(what);
    };
    let pull = app.pull_mut(&on);
    pull.comment = TextEdit::new("Nice");
    pull.form.summary = TextEdit::new("Good");
    pull.form.verdict = Verdict::Approve;
    app.post_comment(&on, tx);
    hear(app, "comment");
    app.submit_review(&on, tx);
    hear(app, "review");
    app.ask_for_review(&on, "grace", tx);
    hear(app, "reviewer");
    app.run_review_action(&on, &checkout("gh pr checkout {url}"), tx);
    hear(app, "action");
    notices
}

fn checkout(command: &str) -> ReviewAction {
    ReviewAction {
        id: "checkout".to_owned(),
        title: "Check out".to_owned(),
        symbol: None,
        command: command.to_owned(),
    }
}

#[test]
fn without_live_nothing_is_posted_and_nothing_runs() {
    let mut rig = open();
    rig.update(|app, tx| assert_eq!(everything(app, tx).len(), 4));
    assert!(has(&rig, DryRunNotice::TITLE));
    let pull = pull(&rig);
    assert!(pull.note.is_none() && pull.outcomes.is_empty() && pull.running.is_empty());
    // What was typed isn't lost.
    assert_eq!(pull.comment.text, "Nice");
    assert_eq!(pull.form.summary.text, "Good");
}

/// By hand: open the form, pick Approve, ⌘⏎.
#[test]
fn approving_shows_the_dry_run_notice() {
    let mut rig = open();
    rig.click(bar::OPEN_FORM);
    settle(&mut rig);
    assert_eq!(focus(&rig), bar::SUMMARY);
    rig.update(|app, _| app.pull_mut(&pr(37)).form.verdict = Verdict::Approve);
    rig.click(bar::SUMMARY);
    type_text(&mut rig, "Good to go");
    rig.key(Key::Enter, CMD);
    assert!(has(&rig, DryRunNotice::TITLE));
    assert!(has(&rig, "approve demo/trailhead#37"));
    assert_eq!(pull(&rig).form.summary.text, "Good to go");
}

/// All three choices are inside the pull request's pane, beside the chat too.
#[test]
fn the_choices_of_a_review_fit_a_narrow_pane() {
    let mut rig = scene("pr_review/form");
    let elements = rig.rt.elements();
    let pane = elements
        .iter()
        .find(|e| e.key.as_deref() == Some("review-pull-demo/trailhead#37"));
    let pane = pane.unwrap().rect;
    let last = rig.rt.find_by_role("radio", "Changes").unwrap();
    assert!(last.rect[0] + last.rect[2] <= pane[0] + pane[2]);
    rig.rt.click(&last.path);
    settle(&mut rig);
    assert_eq!(pull(&rig).form.verdict, Verdict::RequestChanges);
}

#[test]
fn a_button_of_the_users_shows_the_dry_run_notice() {
    let mut rig = scene("pr_review/actions");
    rig.click("review-actions-more");
    rig.rt.resolve_popup(Some("announce")).unwrap();
    rig.frames();
    assert!(has(&rig, DryRunNotice::TITLE));
    assert!(has(&rig, "run “Announce” for demo/trailhead#37"));
}

#[test]
fn merging_takes_two_presses() {
    let mut rig = open();
    rig.update(|app, tx| app.show_pull(&pr(38), tx));
    settle(&mut rig);
    let hands = Noted::in_rig(&mut rig, Ok(Answer::DryRun));
    rig.click("review-merge");
    assert!(hands.acts().is_empty());
    assert!(has(&rig, "Confirm: squash"));
    rig.click("review-merge");
    assert!(matches!(
        hands.acts().as_slice(),
        [GitHubAct::Merge {
            as_admin: false,
            ..
        }]
    ));
    assert!(has(&rig, DryRunNotice::TITLE));
}

/// One of each, and the user's own button behind it.
fn every_act() -> Vec<GitHubAct> {
    let comment = DraftComment {
        path: "src/map.rs".to_owned(),
        line: 12,
        start_line: None,
        side: Side::Right,
        body: "why?".to_owned(),
    };
    let (pr, thread) = (pr(37), "PRRT_1".to_owned());
    let (sha, logins) = ("abc".to_owned(), vec!["grace".to_owned()]);
    let context = Context {
        pr: pr.clone(),
        head: "undo".to_owned(),
        base: "main".to_owned(),
        title: "Undo".to_owned(),
    };
    vec![
        GitHubAct::Comment {
            pr: pr.clone(),
            body: "Nice".to_owned(),
        },
        GitHubAct::LineComment {
            pr: pr.clone(),
            head_sha: sha.clone(),
            comment: comment.clone(),
        },
        GitHubAct::SubmitReview {
            pr: pr.clone(),
            head_sha: sha,
            verdict: Verdict::Approve,
            summary: "Good".to_owned(),
            comments: vec![comment],
        },
        GitHubAct::Reply {
            pr: pr.clone(),
            thread: thread.clone(),
            body: "Yes".to_owned(),
        },
        GitHubAct::SetResolved {
            pr: pr.clone(),
            thread,
            resolved: true,
        },
        GitHubAct::RequestReviewers {
            pr: pr.clone(),
            logins: logins.clone(),
        },
        GitHubAct::RemoveReviewers {
            pr: pr.clone(),
            logins,
        },
        GitHubAct::RerunFailed(WorkflowRun {
            repo: pr.repo.clone(),
            id: 7,
        }),
        GitHubAct::Merge {
            pr: pr.clone(),
            method: MergeMethod::Squash,
            as_admin: false,
        },
        GitHubAct::RunAction {
            pr,
            command: expand("say {title}", &context),
        },
    ]
}

fn asked(act: GitHubAct) -> Asked {
    if !matches!(act, GitHubAct::RunAction { .. }) {
        return act.into();
    }
    let button = OwnButton {
        id: "say".to_owned(),
        title: "Say".to_owned(),
    };
    Asked::of_button(button, act)
}

/// With leave, each reaches the outside once, as it was asked for, and what follows runs.
#[test]
fn every_act_is_sent_once_with_leave() {
    let (rig, written) = live_rig();
    let mut rig = scene_on(rig, "pr_review/open");
    for act in every_act() {
        let pr = pr(37);
        rig.update(|app, tx| {
            let after = move |app: &mut AppState, _: &mut Tx| {
                app.reviews_mut().search = TextEdit::new("done");
            };
            app.act_on_pull(&pr, asked(act.clone()), after, tx);
        });
        settle(&mut rig);
        assert_eq!(rig.app().reviews().unwrap().search.text, "done", "{act}");
        rig.update(|app, _| app.reviews_mut().search = TextEdit::default());
        assert_eq!(
            std::mem::take(&mut *written.on_github.lock().unwrap()),
            [act]
        );
    }
    assert!(!has(&rig, DryRunNotice::TITLE));
}

/// With the services up, each act is written down by the engine's gate as what was asked for, and held back.
#[test]
fn every_act_goes_through_the_gate() {
    let mut rig = scene_on(outside::rig(), "pr_review/open");
    for act in every_act() {
        let nothing = |_: &mut AppState, _: &mut Tx| panic!("nothing was done");
        rig.update(|app, tx| app.act_on_pull(&pr(37), asked(act), nothing, tx));
        assert!(has(&rig, DryRunNotice::TITLE));
    }
    let held: Vec<String> = outside::withheld(&rig)
        .into_iter()
        .filter_map(|act| match act {
            Act::ChangeGitHub(act) => Some(act.to_string()),
            _ => None,
        })
        .collect();
    assert_eq!(
        held,
        [
            "comment on demo/trailhead#37: Nice",
            "comment on demo/trailhead#37 at src/map.rs:12: why?",
            "approve demo/trailhead#37 with 1 line comments: Good",
            "reply to PRRT_1 on demo/trailhead#37: Yes",
            "resolve PRRT_1 on demo/trailhead#37",
            "ask grace to review demo/trailhead#37",
            "stop asking grace to review demo/trailhead#37",
            "rerun the failed jobs of run 7 in demo/trailhead",
            "merge demo/trailhead#37: Squash and merge",
            "run for demo/trailhead#37: say \"${CLAWBAN_PR_TITLE}\"",
        ]
    );
}

/// A live app whose services aren't there says so and does nothing.
#[test]
fn without_the_services_nothing_is_sent() {
    let mut rig = open();
    let closed = Err(ActError::Closed);
    let hands = Noted::in_rig(&mut rig, closed);
    rig.update(|app, tx| {
        everything(app, tx);
    });
    assert_eq!(hands.acts().len(), 4);
    let pull = pull(&rig);
    let why = ActError::Closed.to_string();
    assert_eq!(pull.note, Some(Note::error(why.clone())));
    assert_eq!(pull.outcomes[0].output, why);
    assert_eq!(pull.comment.text, "Nice");
}

#[test]
fn a_failed_review_keeps_the_comments_and_a_sent_one_clears_them() {
    let mut rig = scene("pr_review/line-comment");
    let refused = Err(ActError::Refused("denied".to_owned()));
    let hands = Noted::in_rig(&mut rig, refused);
    let submit = |app: &mut AppState, tx: &mut Tx| {
        let pr = app.pull_on_show().unwrap();
        app.submit_review(&pr, tx);
    };
    rig.update(submit);
    assert_eq!(pull(&rig).drafts.len(), 1);
    assert_eq!(pull(&rig).note, Some(Note::error("denied")));

    *hands.answer.lock().unwrap() = done();
    rig.update(submit);
    assert!(pull(&rig).drafts.is_empty());
    assert_eq!(pull(&rig).note, Some(Note::ok("Review posted.")));
    let acts = hands.acts();
    let GitHubAct::SubmitReview {
        comments, head_sha, ..
    } = &acts[1]
    else {
        panic!("{acts:?}");
    };
    assert_eq!(comments.len(), 1, "one review with its comments");
    assert_eq!(head_sha, &pull(&rig).detail.as_ref().unwrap().head_sha);
}

#[test]
fn how_a_command_ended_is_shown() {
    let mut rig = open();
    let exited = ActError::Ended {
        why: "exited with status 2".to_owned(),
        output: "boom".to_owned(),
    };
    let hands = Noted::in_rig(&mut rig, Err(exited));
    let run = |app: &mut AppState, tx: &mut Tx| {
        let pr = app.pull_on_show().unwrap();
        app.run_review_action(&pr, &checkout("x"), tx);
    };
    rig.update(run);
    assert!(has(&rig, "Check out exited with status 2"));
    assert!(has(&rig, "boom"));
    *hands.answer.lock().unwrap() = done();
    rig.update(run);
    settle(&mut rig);
    assert!(has(&rig, "Check out: done"));
    assert_eq!(pull(&rig).outcomes.len(), 1, "the last run counts");
    rig.click("outcome-checkout-close");
    assert!(pull(&rig).outcomes.is_empty());
}

/// Whatever a title says, it reaches a command as a variable, and the command's text only names that variable.
#[test]
fn a_command_gets_the_pull_requests_values_as_variables() {
    const TITLE: &str = "It's \"done\" {url} $(touch /tmp/x) `id`; $PR_URL";
    let mut rig = open();
    let hands = Noted::in_rig(&mut rig, done());
    rig.update(|app, tx| {
        let pr = app.pull_on_show().unwrap();
        let detail = app.pull_mut(&pr).detail.as_mut().unwrap();
        detail.summary.title = TITLE.to_owned();
        detail.head = "feat/$(id)".to_owned();
        app.run_review_action(&pr, &checkout("say {title}; git switch {head}"), tx);
    });
    let acts = hands.acts();
    let GitHubAct::RunAction { command, .. } = &acts[0] else {
        panic!("{acts:?}");
    };
    assert_eq!(
        command.text(),
        "say \"${CLAWBAN_PR_TITLE}\"; git switch \"${CLAWBAN_HEAD_BRANCH}\""
    );
    let value = |name| {
        let mut variables = command.variables().iter();
        variables
            .find(|(each, _)| *each == name)
            .map(|(_, v)| v.as_str())
    };
    assert_eq!(value("CLAWBAN_PR_TITLE"), Some(TITLE));
    assert_eq!(value("CLAWBAN_HEAD_BRANCH"), Some("feat/$(id)"));
}

/// Nothing here goes around the engine's gate, and what a button shows of its command is only shown.
#[test]
fn this_screen_sends_and_runs_nothing_itself() {
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/screens/pr_review");
    let mut read = 0;
    for file in std::fs::read_dir(folder).unwrap() {
        let path = file.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if path.is_dir() || name == "tests.rs" {
            continue;
        }
        read += 1;
        let text = std::fs::read_to_string(&path).unwrap();
        for around in [
            "action::run",
            "review::submit",
            "review::comment",
            "review::line_comment",
            "review::request_reviewers",
            "review::merge",
            "rerun_failed",
            "set_resolved",
            "ProcessRunner",
            "SystemRunner",
        ] {
            assert!(!text.contains(around), "{name} uses {around}");
        }
        let previews = text.matches("preview(").count() - text.matches("_preview(").count();
        assert_eq!(previews, text.matches(".help(preview(").count(), "{name}");
    }
    assert!(read > 15);
}

#[test]
fn command_return_sends_the_review_from_its_choices_too() {
    let mut rig = open();
    rig.click("review-form-open");
    rig.frames();
    rig.key(Key::Tab, NONE);
    rig.key(Key::Right, NONE);
    assert_eq!(pull(&rig).form.verdict, Verdict::Approve);
    assert_ne!(focus(&rig), bar::SUMMARY);
    rig.key(Key::Enter, CMD);
    assert!(has(&rig, DryRunNotice::TITLE));
}

#[test]
fn command_return_sends_each_comment_from_its_buttons_too() {
    let mut rig = on_files();
    rig.key(Key::Down, NONE);
    rig.key(Key::Down, NONE);
    rig.key(Key::Enter, NONE);
    settle(&mut rig);
    assert_eq!(focus(&rig), threads::LINE_FIELD);
    type_text(&mut rig, "Why?");
    sent_from(&mut rig, "review-line-keep");
    assert!(pull(&rig).drafts.is_empty(), "it isn't kept for later");

    let mut rig = open();
    rig.update(|app, _| {
        let on = app.pull_on_show().unwrap();
        app.pull_mut(&on).comment = TextEdit::new("Nice");
    });
    sent_from(&mut rig, "review-comment-post");

    let mut rig = on_files();
    rig.update(|app, _| {
        let on = app.pull_on_show().unwrap();
        let pull = app.pull_mut(&on);
        let thread = pull.detail.as_ref().unwrap().threads[0].id.clone();
        pull.reply = Some((thread, TextEdit::new("Yes")));
    });
    settle(&mut rig);
    sent_from(&mut rig, "review-reply-cancel");
    assert!(pull(&rig).reply.is_some(), "it isn't cancelled");
}

/// With the keyboard on this button ⌘Return sends, once.
fn sent_from(rig: &mut Rig, button: &'static str) {
    assert!(!has(rig, DryRunNotice::TITLE), "{button}");
    rig.update(|_, tx| tx.focus(button, true));
    assert_eq!(focus(rig), button);
    rig.key(Key::Enter, CMD);
    assert!(has(rig, DryRunNotice::TITLE), "{button}");
    assert_eq!(rig.app().toasts.ids().len(), 1, "{button}");
}

/// Not a picture: its emoji are drawn by the Mac's own font.
#[test]
fn a_buddy_is_named_and_started_as_a_dry_run() {
    let mut rig = open();
    link_project(&mut rig);
    rig.update(|app, tx| app.open_review_sheet(sheets::Sheet::buddy(), tx));
    settle(&mut rig);
    assert_eq!(focus(&rig), sheets::NAME);
    assert!(rig.app().new_buddy().unwrap().named().is_none());
    tab_reaches_everything(&mut rig);
    rig.click(sheets::NAME);
    type_text(&mut rig, "Owl");
    rig.click("review-buddy-start");
    assert!(has(&rig, DryRunNotice::TITLE));
    assert!(shown(&rig).config.buddies.is_empty());
}

// The settings

#[test]
fn a_command_that_feeds_a_second_shell_is_pointed_out() {
    let mut rig = scene("pr_review/settings");
    assert!(!has(&rig, SHELL_WARNING));
    rig.update(|app, _| {
        app.board_form().actions[0].command = TextEdit::new("sh -c 'echo {title}'");
    });
    settle(&mut rig);
    assert!(has(&rig, SHELL_WARNING));
}

#[test]
fn a_bot_added_by_hand_can_be_taken_out() {
    let mut rig = Rig::new();
    let mut review = rig.app().settings().review.clone();
    review.bots.push("house-bot".to_owned());
    rig.update(|app, tx| {
        app.apply(SettingsCommand::Review(Box::new(review)), tx);
    });
    let mut rig = scene_on(rig, "pr_review/settings");
    rig.click("review-bot-house-bot");
    settle(&mut rig);
    let bots = &rig.app().settings().review.bots;
    assert!(!bots.iter().any(|bot| bot == "house-bot"));
    assert!(rig.rt.find("review-bot-house-bot").is_none());
}

#[test]
fn the_settings_save_the_searches_and_the_buttons() {
    let mut rig = scene("pr_review/settings");
    rig.update(|app, _| {
        let form = app.board_form();
        form.searches = TextEdit::new("is:pr is:open label:maps\n\n  is:pr is:open author:@me ");
        form.actions.truncate(1);
        form.actions[0].title = TextEdit::new(" Say yes ");
    });
    rig.click("review-settings-save");
    settle(&mut rig);
    let config = shown(&rig).config;
    assert_eq!(
        config.queries,
        ["is:pr is:open label:maps", "is:pr is:open author:@me"]
    );
    let actions = rig.app().settings().review.actions.clone().unwrap();
    assert_eq!(actions.len(), 1);
    assert_eq!(actions[0].title, "Say yes");
}

#[test]
fn a_board_stops_being_for_reviews_after_a_second_question() {
    let mut rig = scene("pr_review/settings");
    rig.click("review-stop");
    settle(&mut rig);
    assert!(rig.app().review_board().is_some());
    rig.click("review-stop-yes");
    settle(&mut rig);
    assert!(rig.app().review_board().is_none());
    assert_eq!(rig.app().main_route(), Some(Route::Board));
}

#[test]
fn escape_closes_a_sheet() {
    for name in ["add", "settings"] {
        let mut rig = scene(&format!("pr_review/{name}"));
        rig.key(Key::Escape, NONE);
        settle(&mut rig);
        assert!(rig.app().reviews().unwrap().sheet.is_none(), "{name}");
    }
}

/// Each control has a name for VoiceOver and is reached with Tab, in every state.
#[test]
fn tab_reaches_every_control() {
    for (name, _) in scenes::ALL {
        let mut rig = scene(name);
        let visited = tab_reaches_everything(&mut rig);
        assert!(!visited.is_empty(), "{name}");
    }
}

#[test]
fn someone_is_asked_for_a_review_by_keyboard() {
    let mut rig = open();
    let hands = Noted::in_rig(&mut rig, done());
    rig.click("review-strip");
    settle(&mut rig);
    rig.click(super::reviewers::ASK);
    settle(&mut rig);
    type_text(&mut rig, "@grace");
    rig.key(Key::Enter, NONE);
    let logins = vec!["grace".to_owned()];
    let pr = on_show(&rig);
    assert_eq!(hands.acts(), [GitHubAct::RequestReviewers { pr, logins }]);
    settle(&mut rig);
    assert!(has(&rig, "Review requested from grace."));
}
