//! The workspace's states, for `--scene` and goldens.

use std::collections::HashSet;
use std::sync::Arc;

use clawban_domain::board::review::ReviewPreset;
use clawban_domain::coordinator::CoordinatorThread;
use clawban_domain::ids::ThreadId;
use clawban_domain::pr::ids::{PrId, RepoId};
use clawban_engine::command::{BoardCommand, ReviewEdit, SettingsCommand};
use clawban_integrations::github::GhError;
use clawban_integrations::github::diff::Side;
use clawban_integrations::github::pr::Listed;
use clawban_integrations::github::review::linear::LinearReview;
use clawban_integrations::github::review::queue::Queue;
use clawban_integrations::github::review::{ChangedFile, FileStatus, Person, PrDetail, Verdict};
use clawban_store::settings::{ReviewAction, ReviewSettings};
use rune::TextEdit;

use super::demo::{self, Demo};
use super::github::Reads;
use super::sheets::Sheet;
use super::state::{Cursor, Lines, Note, Outcome, Pull, Tab};
use crate::screens::Scene;
use crate::shell::route::Route;
use crate::shell::state::AppState;

pub const ALL: &[Scene] = &[
    ("pr_review/open", open),
    ("pr_review/checks", checks),
    ("pr_review/files", files),
    ("pr_review/files-and-chat", files_and_chat),
    ("pr_review/line-comment", line_comment),
    ("pr_review/form", form),
    ("pr_review/actions", actions),
    ("pr_review/chat", chat),
    ("pr_review/merge", merge),
    ("pr_review/add", add),
    ("pr_review/settings", settings),
    ("pr_review/reading", reading),
    ("pr_review/none", none),
    ("pr_review/offline", offline),
    ("pr_review/pull-failed", pull_failed),
    ("pr_review/files-failed", files_failed),
    ("pr_review/too-large", too_large),
    ("pr_review/action-failed", action_failed),
];

/// Answers as the demo does, but for what is changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bent {
    NoQueue,
    EmptyQueue,
    NoPull,
    NoFiles,
    HugeFile,
}

impl Reads for Bent {
    fn queue(&self, searches: &[String], pinned: &[PrId]) -> Result<Queue, GhError> {
        let mut queue = Demo.queue(searches, pinned)?;
        match self {
            Self::NoQueue => return Err(GhError::TimedOut),
            Self::EmptyQueue => queue.prs.clear(),
            _ => {}
        }
        Ok(queue)
    }

    fn detail(&self, pr: &PrId) -> Result<PrDetail, GhError> {
        if *self == Self::NoPull {
            return Err(GhError::NotFound);
        }
        Demo.detail(pr)
    }

    fn files(&self, pr: &PrId) -> Result<Listed<ChangedFile>, GhError> {
        match self {
            Self::NoFiles => Err(GhError::TimedOut),
            Self::HugeFile => Ok(Listed {
                items: vec![huge()],
                is_cut: true,
            }),
            _ => Demo.files(pr),
        }
    }

    fn people(&self, repo: &RepoId) -> Result<Vec<Person>, GhError> {
        Demo.people(repo)
    }

    fn linear_pull(&self, link: &LinearReview) -> Result<PrId, GhError> {
        Demo.linear_pull(link)
    }
}

/// Longer than what is drawn at once.
fn huge() -> ChangedFile {
    let mut patch = "@@ -0,0 +1,620 @@".to_owned();
    for row in 1..=620 {
        patch.push_str(&format!("\n+row {row}"));
    }
    ChangedFile {
        path: "Data/grades.csv".to_owned(),
        previous_path: None,
        status: FileStatus::Added,
        additions: 620,
        deletions: 0,
        patch: Some(patch),
    }
}

/// A review board on show. `then` runs once its pull request was read.
pub fn show(app: &mut AppState, then: Option<fn(&mut AppState)>) {
    if let Some(engine) = app.engine() {
        let _ = engine.apply(BoardCommand::AddReviewBoard(ReviewPreset::NeedsReview));
    }
    app.show_route(Route::PrReview);
    app.reviews_mut().scene = then;
}

/// Changes what the board remembers.
pub fn edit(app: &AppState, edit: ReviewEdit) {
    if let Some((shown, engine)) = app.review_board().zip(app.engine()) {
        let _ = engine.apply(BoardCommand::EditReview(shown.board, Box::new(edit)));
    }
}

/// Changes the pull request on show.
fn with(app: &mut AppState, change: impl FnOnce(&mut Pull)) {
    if let Some(pr) = app.pull_on_show() {
        change(app.pull_mut(&pr));
    }
}

fn open(app: &mut AppState) {
    show(app, None);
}

fn checks(app: &mut AppState) {
    show(app, Some(|app| with(app, |pull| pull.strip_is_open = true)));
}

/// Too little room for the files beside a diff.
fn files_and_chat(app: &mut AppState) {
    show(app, Some(|app| with(app, |pull| pull.tab = Tab::Files)));
}

fn files(app: &mut AppState) {
    files_and_chat(app);
    edit(app, ReviewEdit::ChatHidden(true));
}

const STORE: &str = "Sources/Trips/TripStore.swift";

fn line_comment(app: &mut AppState) {
    let write = |app: &mut AppState| {
        with(app, |pull| {
            pull.tab = Tab::Files;
            pull.open = HashSet::from([STORE.to_owned()]);
            pull.file = Some(STORE.to_owned());
            let lines = |from, to| Lines {
                path: STORE.to_owned(),
                side: Side::Right,
                from,
                to,
            };
            let kept = lines(9, 9).comment("Say what happens on quit.");
            pull.drafts.push(kept);
            pull.cursor = Some(Cursor {
                path: STORE.to_owned(),
                from: 7,
                at: 8,
            });
            let typed = TextEdit::new("Could this be a constant?");
            pull.writing = Some((lines(11, 12), typed));
        });
    };
    show(app, Some(write));
    edit(app, ReviewEdit::ChatHidden(true));
}

fn form(app: &mut AppState) {
    let write = |app: &mut AppState| {
        with(app, |pull| {
            pull.form.is_open = true;
            pull.form.verdict = Verdict::Approve;
            pull.form.summary = TextEdit::new("Good to go once the quit case has a test.");
        });
    };
    show(app, Some(write));
}

fn action(id: &str, title: &str, symbol: &str, command: &str) -> ReviewAction {
    ReviewAction {
        id: id.to_owned(),
        title: title.to_owned(),
        symbol: Some(symbol.to_owned()),
        command: command.to_owned(),
    }
}

/// Four buttons of the user's own.
pub fn own_actions(app: &AppState) {
    let approve = "gh pr review {number} --repo {repo} --approve";
    let actions = vec![
        action("approve", "Approve", "checkmark.circle", approve),
        action(
            "checkout",
            "Check out",
            "arrow.triangle.branch",
            "gh pr checkout {url}",
        ),
        action("preview", "Preview", "eye", "open {url}/preview"),
        action("announce", "Announce", "bell", "say {title}"),
    ];
    let review = ReviewSettings {
        actions: Some(actions),
        ..app.settings().review.clone()
    };
    if let Some(engine) = app.engine() {
        let _ = engine.apply(SettingsCommand::Review(Box::new(review)));
    }
}

fn actions(app: &mut AppState) {
    let run = |app: &mut AppState| {
        with(app, |pull| {
            pull.running.insert("preview".to_owned());
            pull.outcomes.push(Outcome {
                id: "approve".to_owned(),
                note: Note::ok("Approve: done"),
                output: String::new(),
            });
        });
    };
    show(app, Some(run));
    own_actions(app);
}

fn action_failed(app: &mut AppState) {
    let fail = |app: &mut AppState| {
        with(app, |pull| {
            pull.outcomes.push(Outcome {
                id: "checkout".to_owned(),
                note: Note::error("Check out exited with status 1"),
                output: "error: Your local changes would be overwritten.\nAborting".to_owned(),
            });
            pull.note = Some(Note::error("GitHub refused the review."));
        });
    };
    show(app, Some(fail));
    own_actions(app);
}

/// The chat about the pull request on show.
fn chat(app: &mut AppState) {
    show(app, None);
    if let Some(pr) = demo::id("trailhead", 37) {
        let talk = CoordinatorThread::new(ThreadId::new("demo-review"), app.now());
        edit(app, ReviewEdit::Thread(pr.to_string(), Some(talk)));
    }
}

/// An approved one, whose merge button waits for the second press.
fn merge(app: &mut AppState) {
    let arm = |app: &mut AppState| with(app, |pull| pull.armed_until = Some(f64::MAX));
    show(app, Some(arm));
    if let Some(pr) = demo::id("trailhead", 38) {
        edit(app, ReviewEdit::Selected(Some(pr.into())));
    }
}

fn add(app: &mut AppState) {
    show(app, None);
    app.adding().link = TextEdit::new("trailhead 37");
}

fn settings(app: &mut AppState) {
    show(app, None);
    own_actions(app);
    if let Some(form) = app.review_form() {
        app.set_review_sheet(Sheet::Settings(form));
    }
}

/// The answer never comes.
fn reading(app: &mut AppState) {
    show(app, None);
    if let Some(shown) = app.review_board() {
        let queues = &mut app.reviews_mut().queues;
        queues.entry(shown.board).or_default().is_reading = true;
    }
}

fn from(app: &mut AppState, source: Bent) {
    app.reviews_mut().source = Some(Arc::new(source));
}

fn none(app: &mut AppState) {
    show(app, None);
    from(app, Bent::EmptyQueue);
}

fn offline(app: &mut AppState) {
    show(app, None);
    from(app, Bent::NoQueue);
}

fn pull_failed(app: &mut AppState) {
    show(app, None);
    from(app, Bent::NoPull);
}

fn files_failed(app: &mut AppState) {
    files(app);
    from(app, Bent::NoFiles);
}

fn too_large(app: &mut AppState) {
    files(app);
    from(app, Bent::HugeFile);
}
