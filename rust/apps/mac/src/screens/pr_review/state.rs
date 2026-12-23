//! What the screen keeps: each review board's queue, and the pull requests that were opened.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;

use clawban_domain::board::Board;
use clawban_domain::board::review::{ReviewConfig, ReviewPr};
use clawban_domain::ids::BoardId;
use clawban_domain::pr::PrState;
use clawban_domain::pr::ids::{PrId, RepoId};
use clawban_domain::time::{Span, Timestamp};
use clawban_engine::command::{BoardCommand, ReviewEdit};
use clawban_engine::query::View;
use clawban_integrations::github::GhError;
use clawban_integrations::github::diff::{Row, parse};
use clawban_integrations::github::pr::Listed;
use clawban_integrations::github::review::queue::Queue;
use clawban_integrations::github::review::{
    ChangedFile, DraftComment, Person, PrDetail, PrSummary, Side, Verdict,
};
use clawban_kit::chat::{MessageText, Speaker};
use clawban_kit::markdown::LinkIndex;
use rune::{TextEdit, Tx};

use super::act::Hands;
use super::chat::{self, ChatPane};
use super::demo::Demo;
use super::github::{FromGitHub, Reads};
use super::listing::{Lists, Trees};
use super::rules;
use super::sheets::Sheet;
use crate::screens::prs::github::Trouble;
use crate::shell::drafts::is_typed;
use crate::shell::kept::Same;
use crate::shell::route::Route;
use crate::shell::state::AppState;

/// The queue is read again this often, and the open pull request.
const QUEUE_EVERY: f64 = 45.0;
const PULL_EVERY: f64 = 20.0;
/// Files are trusted for this long.
const FILES_FRESH: Span = Span::minutes(2);
/// A press on "Merge" waits this long for the second one.
pub const ARMED_FOR: f64 = 4.0;

/// How many comments are kept ready to draw.
const TEXTS: usize = 400;

/// A line of text about what was done.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Note {
    pub text: String,
    pub is_error: bool,
}

impl Note {
    pub fn ok(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            is_error: false,
        }
    }

    pub fn error(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            is_error: true,
        }
    }
}

/// How one of the user's own commands went.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome {
    /// The button's.
    pub id: String,
    pub note: Note,
    pub output: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Conversation,
    Files,
}

/// The lines a comment is for, both ends of them in the same file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lines {
    pub path: String,
    pub side: Side,
    pub from: u32,
    pub to: u32,
}

impl Lines {
    pub fn first(&self) -> u32 {
        self.from.min(self.to)
    }

    pub fn last(&self) -> u32 {
        self.from.max(self.to)
    }

    /// "Comment on line 12", "Comment on lines 12–14".
    pub fn title(&self) -> String {
        if self.from == self.to {
            format!("Comment on line {}", self.to)
        } else {
            format!("Comment on lines {}–{}", self.first(), self.last())
        }
    }

    pub fn comment(&self, body: &str) -> DraftComment {
        DraftComment {
            path: self.path.clone(),
            line: self.last(),
            start_line: (self.from != self.to).then(|| self.first()),
            side: self.side,
            body: body.trim().to_owned(),
        }
    }
}

/// Where the arrow keys are in a file's diff. Shift moves `at` away from `from`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cursor {
    pub path: String,
    pub from: usize,
    pub at: usize,
}

/// The form that ends a review.
#[derive(Debug)]
pub struct Form {
    pub is_open: bool,
    pub verdict: Verdict,
    pub summary: TextEdit,
}

impl Default for Form {
    fn default() -> Self {
        Self {
            is_open: false,
            verdict: Verdict::Comment,
            summary: TextEdit::default(),
        }
    }
}

/// A pull request that was opened.
#[derive(Default)]
pub struct Pull {
    /// The review boards it was on show on. What is written about it can be sent while one of them is there.
    boards: HashSet<BoardId>,
    pub detail: Option<PrDetail>,
    pub error: Option<Trouble>,
    pub is_reading: bool,
    pub files: Arc<Vec<ChangedFile>>,
    /// GitHub lists no more than that.
    pub is_cut: bool,
    pub files_error: Option<Trouble>,
    pub is_reading_files: bool,
    pub files_at: Option<Timestamp>,

    pub tab: Tab,
    pub strip_is_open: bool,
    pub comment: TextEdit,
    pub form: Form,
    /// Comments kept for the next review.
    pub drafts: Vec<DraftComment>,
    pub is_busy: bool,
    pub note: Option<Note>,
    /// The user's own commands that run now, and how the last ones went.
    pub running: HashSet<String>,
    pub outcomes: Vec<Outcome>,
    /// Until when the merge button takes the second press, on the window's clock.
    pub armed_until: Option<f64>,

    /// The file the tree is on.
    pub file: Option<String>,
    /// Where the arrow keys are in the tree, once they left the file on show.
    pub tree_at: Option<String>,
    pub filter: TextEdit,
    pub folded_folders: HashSet<String>,
    pub(super) tree: Trees,
    /// The files whose diff is unfolded.
    pub open: HashSet<String>,
    /// Each file's diff, by its path.
    pub diffs: HashMap<String, Arc<[Row]>>,
    /// How many rows of a long diff are drawn.
    pub limits: HashMap<String, usize>,
    /// The row the arrow keys are on.
    pub cursor: Option<Cursor>,
    /// The comment being written on a line.
    pub writing: Option<(Lines, TextEdit)>,
    /// Resolved threads that are unfolded.
    pub open_threads: HashSet<String>,
    /// The reply being written, and to which thread.
    pub reply: Option<(String, TextEdit)>,
    /// "Ask for a review": what is typed to find someone.
    pub asking: Option<TextEdit>,
}

/// A board's queue as it was last read.
#[derive(Default)]
pub struct BoardQueue {
    pub prs: Rc<Vec<PrSummary>>,
    pub error: Option<Trouble>,
    pub is_reading: bool,
    pub is_read: bool,
    read_with: Option<(Vec<String>, Vec<ReviewPr>, bool)>,
}

#[derive(Default)]
pub struct Reviews {
    pub source: Option<Arc<dyn Reads>>,
    /// A test's own.
    pub hands: Option<Arc<dyn Hands>>,
    pub queues: HashMap<BoardId, BoardQueue>,
    pulls: HashMap<PrId, Pull>,
    /// Who can review in a repo, once it was asked.
    pub people: HashMap<RepoId, Option<Vec<Person>>>,
    pub search: TextEdit,
    pub(super) lists: Lists,
    pub shows_retired: bool,
    /// The repo a dragged one would land above.
    pub drop_on: Option<String>,
    /// The sheet that is open on each board. A link can put another board on show while one is open, and its draft stays
    /// with the board it is for.
    pub sheets: HashMap<Option<BoardId>, Sheet>,
    pub chat: ChatPane,
    texts: RefCell<HashMap<String, Rc<MessageText>>>,
    /// The link was just copied: until when it says so.
    pub copied_until: Option<f64>,
    /// The chat's width while its edge is dragged.
    pub dragging: Option<f32>,
    next_queue: f64,
    next_pull: f64,
    /// Files were to be read while the window couldn't be seen.
    files_are_due: bool,
    /// A scene's own: made once the pull request on show was read.
    pub scene: Option<fn(&mut AppState)>,
}

impl Pull {
    /// Whether a comment, a reply or a review is written that wasn't sent.
    fn has_draft(&self) -> bool {
        let line = self.writing.iter().map(|(_, edit)| edit);
        let reply = self.reply.iter().map(|(_, edit)| edit);
        let mut texts = [&self.comment, &self.form.summary]
            .into_iter()
            .chain(line)
            .chain(reply);
        !self.drafts.is_empty() || texts.any(is_typed)
    }

    /// Something of the user's that isn't on GitHub, or something under way.
    fn is_needed(&self) -> bool {
        let is_at_work = self.is_reading || self.is_reading_files || self.is_busy;
        is_at_work || !self.running.is_empty() || (self.has_draft() && !self.boards.is_empty())
    }
}

/// Whether a board is there and still for reviews.
fn is_reviewing(view: &View, board: BoardId) -> bool {
    view.board(board).is_some_and(|b| b.review.is_some())
}

impl Reviews {
    /// What is on another board counts too, while that one is there to go back to.
    pub fn has_draft(&self, view: &View) -> bool {
        let is_there = |board| is_reviewing(view, board);
        let is_open = |pull: &Pull| pull.boards.iter().any(|board| is_there(*board));
        let mut pulls = self.pulls.iter().filter(|(_, pull)| pull.has_draft());
        let mut sheets = self.sheets.iter();
        sheets.any(|(board, sheet)| board.is_some_and(is_there) && sheet.has_draft())
            || self.chat.has_draft(is_there)
            || pulls.any(|(id, pull)| is_open(pull) || self.listed(view).contains(id))
    }

    /// The pull requests that the review boards show or have in their queues.
    fn listed(&self, view: &View) -> HashSet<PrId> {
        let configs = view.boards().into_iter().filter_map(|b| b.review.as_ref());
        let picked = configs.filter_map(|config| config.selected.as_ref());
        let queues = self.queues.iter();
        let queues = queues.filter(|(board, _)| is_reviewing(view, **board));
        let queued = queues.flat_map(|(_, queue)| queue.prs.iter().map(|pr| pr.id.clone()));
        picked.filter_map(rules::id_of).chain(queued).collect()
    }
}

/// The files of a pull request that are marked viewed on a board.
fn viewed_in(config: &ReviewConfig, pr: &PrId) -> HashSet<String> {
    let viewed = config.viewed.get(&pr.to_string());
    viewed.into_iter().flatten().cloned().collect()
}

/// The files, and the rows of each one's diff.
type Changes = (Listed<ChangedFile>, HashMap<String, Arc<[Row]>>);

/// The board on show, when it is one for reviews.
pub struct Shown {
    pub board: BoardId,
    pub config: ReviewConfig,
    /// The boards that is from.
    pub view: Same<View>,
}

impl Reviews {
    /// `markdown` ready to draw. It is read once.
    pub fn text(&self, markdown: &str) -> Rc<MessageText> {
        let mut texts = self.texts.borrow_mut();
        if let Some(text) = texts.get(markdown) {
            return text.clone();
        }
        if texts.len() >= TEXTS {
            texts.clear();
        }
        let text = MessageText::new(Speaker::Agent, markdown, &LinkIndex::default());
        let text = Rc::new(text);
        texts.insert(markdown.to_owned(), text.clone());
        text
    }
}

impl AppState {
    pub(super) fn reviews(&self) -> Option<&Reviews> {
        self.screens.get::<Reviews>()
    }

    pub(super) fn reviews_mut(&mut self) -> &mut Reviews {
        let Some(reviews) = self.screens.get_mut() else {
            unreachable!("the screen's `init` put it there");
        };
        reviews
    }

    pub(super) fn review_board(&self) -> Option<Shown> {
        let view = self.view()?;
        let board: &Board = self.board(&view)?;
        Some(Shown {
            board: board.id,
            config: board.review.clone()?,
            view: Same::of(&view),
        })
    }

    /// The files of a pull request that are marked viewed on this board.
    pub(super) fn viewed_files(&self, pr: &PrId) -> HashSet<String> {
        let shown = self.review_board();
        shown.map_or_else(HashSet::new, |shown| viewed_in(&shown.config, pr))
    }

    pub(super) fn pull(&self, pr: &PrId) -> Option<&Pull> {
        self.reviews()?.pulls.get(pr)
    }

    pub(super) fn pull_mut(&mut self, pr: &PrId) -> &mut Pull {
        self.reviews_mut().pulls.entry(pr.clone()).or_default()
    }

    /// The queue without what the user hid.
    pub(super) fn review_queue(&self, shown: &Shown) -> Vec<&PrSummary> {
        let Some(reviews) = self.reviews() else {
            return Vec::new();
        };
        #[cfg(test)]
        reviews.lists.filtered.set(reviews.lists.filtered.get() + 1);
        let queue = reviews.queues.get(&shown.board);
        queue.map_or_else(Vec::new, |queue| rules::visible(&queue.prs, &shown.config))
    }

    /// The pull request on show: the one picked, else the first of the queue.
    pub(super) fn review_pull(&self, shown: &Shown) -> Option<PrId> {
        let picked = shown.config.selected.as_ref().and_then(rules::id_of);
        picked.or_else(|| self.listed_queue(self.reviews()?, shown).first.clone())
    }

    /// The board on show. What was asked for on it and is answered later goes with [`Self::edit_review_on`].
    pub(super) fn edit_review(&mut self, edit: ReviewEdit, tx: &mut Tx) {
        if let Some(shown) = self.review_board() {
            self.edit_review_on(shown.board, edit, tx);
        }
    }

    pub(super) fn edit_review_on(&mut self, board: BoardId, edit: ReviewEdit, tx: &mut Tx) {
        self.apply(BoardCommand::EditReview(board, Box::new(edit)), tx);
    }

    /// How a board reviews, whichever is on show; `None` when it doesn't any more.
    pub(super) fn review_config(&self, board: BoardId) -> Option<ReviewConfig> {
        self.view()?.board(board)?.review.clone()
    }

    fn review_source(&mut self) -> Arc<dyn Reads> {
        if let Some(source) = &self.reviews_mut().source {
            return source.clone();
        }
        let source: Arc<dyn Reads> = if self.place.is_demo() {
            Arc::new(Demo)
        } else {
            Arc::new(FromGitHub(self.github_client()))
        };
        self.reviews_mut().source = Some(source.clone());
        source
    }

    /// The screen came up, or shows another board.
    pub(super) fn open_reviews(&mut self, tx: &mut Tx) {
        self.chats_mut().reopen = Some(chat::reopen);
        self.look_for_t3(tx);
        self.read_queue(false, tx);
        if let Some(pr) = self.review_board().and_then(|s| self.review_pull(&s)) {
            self.open_pull(&pr, tx);
        }
        self.play_scene();
    }

    /// Makes a scene's own change, once the pull request on show was read.
    fn play_scene(&mut self) {
        let on_show = self.pull_on_show().and_then(|pr| self.pull(&pr));
        let is_read = on_show.is_some_and(|pull| {
            let has_answer = pull.detail.is_some() || pull.error.is_some();
            has_answer && (pull.files_at.is_some() || pull.files_error.is_some())
        });
        if is_read && let Some(change) = self.reviews_mut().scene.take() {
            change(self);
        }
    }

    /// Reads the queue. Unless the user asked, not while there is no use. This and the other reads wait until the window
    /// can be seen.
    pub(super) fn read_queue(&mut self, is_asked: bool, tx: &mut Tx) {
        let Some(shown) = self.review_board() else {
            return;
        };
        if !self.is_visible {
            self.reviews_mut().next_queue = 0.0;
            return;
        }
        let clock = tx.clock();
        self.reviews_mut().next_queue = clock + QUEUE_EVERY;
        tx.wake_at(clock + QUEUE_EVERY);
        let source = self.review_source();
        let queue = self.reviews_mut().queues.entry(shown.board).or_default();
        if queue.is_reading {
            return;
        }
        if let Some(why) = source.paused().filter(|_| !is_asked) {
            queue.error = Some(why.into());
            queue.is_read = true;
            return;
        }
        let config = shown.config;
        let with = (
            config.queries.clone(),
            config.pinned.clone(),
            config.shows_own,
        );
        queue.is_reading = true;
        queue.read_with = Some(with);
        let pinned: Vec<PrId> = config.pinned.iter().filter_map(rules::id_of).collect();
        let board = shown.board;
        let searches = config.queries.clone();
        let read = move || source.queue(&searches, &pinned);
        let done = move |app: &mut Self, read: Result<Queue, GhError>, tx: &mut Tx| {
            app.hear_queue(board, read, tx);
        };
        self.in_background(read, done, tx);
    }

    pub(super) fn hear_queue(&mut self, board: BoardId, read: Result<Queue, GhError>, tx: &mut Tx) {
        let view = self.view();
        let config = view.as_ref().and_then(|v| v.board(board)?.review.clone());
        // Its board is gone.
        let Some(config) = config else { return };
        let queue = self.reviews_mut().queues.entry(board).or_default();
        queue.is_reading = false;
        queue.is_read = true;
        match read {
            Ok(read) => {
                let prs = rules::without_own(read.prs, &read.viewer, &config);
                queue.prs = Rc::new(rules::open_only(prs));
                queue.error = read.error.map(Trouble::from);
                // With an error some may be missing that are still there.
                if queue.error.is_none() {
                    self.forget_pulls();
                }
            }
            Err(why) => queue.error = Some(why.into()),
        }
        if self.review_board().is_none_or(|shown| shown.board != board) {
            return;
        }
        self.keep_seen(tx);
        // The one on show stays when the queue changes order, so the first is picked once.
        if config.selected.is_none()
            && let Some(pr) = self.review_board().and_then(|s| self.review_pull(&s))
        {
            self.edit_review(ReviewEdit::Selected(Some(pr.clone().into())), tx);
            self.open_pull(&pr, tx);
        }
    }

    /// Lets go of what was read and written for boards that are gone, or are no longer for reviews.
    pub fn forget_review_boards(&mut self) {
        let Some(view) = self.view() else { return };
        let is_gone = |id: &BoardId| !is_reviewing(&view, *id);
        let is_any_gone = |reviews: &Reviews| {
            let opened_on = reviews.pulls.values().flat_map(|pull| &pull.boards);
            reviews.queues.keys().chain(opened_on).any(is_gone)
        };
        if let Some(reviews) = self.screens.get_mut::<Reviews>() {
            let sheets = &mut reviews.sheets;
            sheets.retain(|board, _| board.as_ref().is_none_or(|board| !is_gone(board)));
            reviews.chat.keep(|board| !is_gone(&board));
        }
        if self.reviews().is_some_and(is_any_gone) {
            self.forget_pulls();
        }
    }

    /// Lets go of the pull requests that left the queues, unless one is on show or needed.
    fn forget_pulls(&mut self) {
        let Some(view) = self.view() else { return };
        let reviews = self.reviews_mut();
        reviews
            .queues
            .retain(|board, _| is_reviewing(&view, *board));
        let kept = reviews.listed(&view);
        reviews.pulls.retain(|id, pull| {
            pull.boards.retain(|board| is_reviewing(&view, *board));
            kept.contains(id) || pull.is_needed()
        });
    }

    /// The first read counts everything as seen, so nothing starts out flagged. After that the one on show stays seen.
    fn keep_seen(&mut self, tx: &mut Tx) {
        let Some(shown) = self.review_board() else {
            return;
        };
        let now = self.now();
        let queue = self.review_queue(&shown);
        if queue.is_empty() {
            return;
        }
        let at = |pr: &PrSummary| (pr.id.to_string(), pr.updated_at.unwrap_or(now));
        let seen = match shown.config.seen.clone() {
            None => queue.into_iter().map(at).collect(),
            Some(mut seen) => {
                let picked = shown.config.selected.as_ref().map(ReviewPr::name);
                let on_show = queue
                    .into_iter()
                    .map(at)
                    .find(|(name, _)| Some(name) == picked.as_ref());
                seen.extend(on_show);
                seen
            }
        };
        if shown.config.seen.as_ref() != Some(&seen) {
            self.edit_review(ReviewEdit::Seen(seen), tx);
        }
    }

    /// Shows a pull request, and counts it as seen.
    pub(super) fn show_pull(&mut self, pr: &PrId, tx: &mut Tx) {
        self.edit_review(ReviewEdit::Selected(Some(pr.clone().into())), tx);
        self.keep_seen(tx);
        self.open_pull(pr, tx);
    }

    fn open_pull(&mut self, pr: &PrId, tx: &mut Tx) {
        self.read_pull(pr, tx);
        self.read_files(pr, false, tx);
    }

    /// Reads what GitHub says about a pull request now.
    pub(super) fn read_pull(&mut self, pr: &PrId, tx: &mut Tx) {
        // An answer can ask for this once another board is on show.
        if let Some(shown) = self.review_board()
            && self.review_pull(&shown).as_ref() == Some(pr)
        {
            self.pull_mut(pr).boards.insert(shown.board);
        }
        if !self.is_visible {
            self.reviews_mut().next_pull = 0.0;
            return;
        }
        let clock = tx.clock();
        self.reviews_mut().next_pull = clock + PULL_EVERY;
        tx.wake_at(clock + PULL_EVERY);
        let source = self.review_source();
        let state = self.pull_mut(pr);
        if state.is_reading {
            return;
        }
        state.is_reading = true;
        let (asked, pr) = (pr.clone(), pr.clone());
        let read = move || source.detail(&asked);
        let done = move |app: &mut Self, read: Result<PrDetail, GhError>, _: &mut Tx| {
            let state = app.pull_mut(&pr);
            state.is_reading = false;
            match read {
                Ok(detail) => {
                    let summary = detail.summary.clone();
                    state.detail = Some(detail);
                    state.error = None;
                    // Its row follows it.
                    let queues = app.reviews_mut().queues.values_mut();
                    for row in queues.flat_map(|queue| Rc::make_mut(&mut queue.prs)) {
                        if row.id == summary.id {
                            *row = summary.clone();
                        }
                    }
                }
                Err(why) => state.error = Some(why.into()),
            }
            app.play_scene();
        };
        self.in_background(read, done, tx);
    }

    /// Reads the files it changes, unless they were read a moment ago.
    pub(super) fn read_files(&mut self, pr: &PrId, is_asked: bool, tx: &mut Tx) {
        if !self.is_visible {
            self.reviews_mut().files_are_due = true;
            return;
        }
        let now = self.now();
        let board = self.review_board().map(|shown| shown.board);
        let source = self.review_source();
        let state = self.pull_mut(pr);
        let is_fresh = state.files_at.is_some_and(|at| now.since(at) < FILES_FRESH);
        if state.is_reading_files || (is_fresh && !is_asked) {
            return;
        }
        state.is_reading_files = true;
        let (asked, pr) = (pr.clone(), pr.clone());
        // A big patch takes a while to read, so that is done here too.
        let read = move || {
            let listed = source.files(&asked)?;
            let rows = |file: &ChangedFile| Arc::from(parse(file.patch.as_deref().unwrap_or("")));
            let diffs = listed
                .items
                .iter()
                .map(|f| (f.path.clone(), rows(f)))
                .collect();
            Ok((listed, diffs))
        };
        let done = move |app: &mut Self, read: Result<Changes, GhError>, _: &mut Tx| {
            let now = app.now();
            // The user may be on another board by now, with other files viewed.
            let config = board.and_then(|board| app.review_config(board));
            let viewed = config.map_or_else(HashSet::new, |config| viewed_in(&config, &pr));
            let state = app.pull_mut(&pr);
            state.is_reading_files = false;
            match read {
                Ok((listed, diffs)) => {
                    state.files = Arc::new(listed.items);
                    state.diffs = diffs;
                    if state.files_at.is_none() {
                        state.open = rules::open_at_first(&state.files, &viewed);
                    }
                    state.is_cut = listed.is_cut;
                    state.files_at = Some(now);
                    state.files_error = None;
                    let is_there = |path: &String| state.files.iter().any(|f| f.path == *path);
                    if !state.file.as_ref().is_some_and(is_there) {
                        state.file = state.files.first().map(|file| file.path.clone());
                    }
                    state.cursor = None;
                }
                Err(why) => state.files_error = Some(why.into()),
            }
            app.play_scene();
        };
        self.in_background(read, done, tx);
    }

    /// Who can review in a repo. Asked once, and again only after it failed.
    pub(super) fn read_people(&mut self, repo: &RepoId, tx: &mut Tx) {
        if self.reviews_mut().people.contains_key(repo) {
            return;
        }
        let source = self.review_source();
        self.reviews_mut().people.insert(repo.clone(), None);
        let (asked, repo) = (repo.clone(), repo.clone());
        let read = move || source.people(&asked);
        let done = move |app: &mut Self, read: Result<Vec<Person>, GhError>, _: &mut Tx| {
            let people = &mut app.reviews_mut().people;
            match read {
                Ok(found) => people.insert(repo, Some(found)),
                Err(_) => people.remove(&repo),
            };
        };
        self.in_background(read, done, tx);
    }

    /// The pull request a Linear review link stands for.
    pub(super) fn find_linear_pull(
        &mut self,
        link: clawban_integrations::github::review::linear::LinearReview,
        done: impl FnOnce(&mut Self, Result<PrId, GhError>, &mut Tx) + Send + 'static,
        tx: &mut Tx,
    ) {
        let source = self.review_source();
        self.in_background(move || source.linear_pull(&link), done, tx);
    }

    /// The board changed: other searches need another read, and another board has its own queue.
    pub(super) fn reviews_changed(&mut self, tx: &mut Tx) {
        if self.main_route() != Some(Route::PrReview) {
            return;
        }
        let Some(shown) = self.review_board() else {
            return;
        };
        let config = &shown.config;
        let now = (
            config.queries.clone(),
            config.pinned.clone(),
            config.shows_own,
        );
        let queue = self.reviews_mut().queues.get(&shown.board);
        let is_stale = queue
            .and_then(|q| q.read_with.as_ref())
            .is_some_and(|with| *with != now);
        if is_stale {
            self.read_queue(true, tx);
        }
    }

    /// The window can be seen again: reads what was due meanwhile, once.
    pub fn reviews_shown(&mut self, tx: &mut Tx) {
        if self.main_route() != Some(Route::PrReview) {
            return;
        }
        let clock = tx.clock();
        self.reviews_changed(tx);
        self.poll_reviews(clock, tx);
        if std::mem::take(&mut self.reviews_mut().files_are_due)
            && let Some(pr) = self.pull_on_show()
        {
            self.read_files(&pr, true, tx);
        }
        // The wakes of those that weren't due went by unused.
        let reviews = self.reviews_mut();
        for next in [reviews.next_queue, reviews.next_pull] {
            if next > clock {
                tx.wake_at(next);
            }
        }
    }

    /// What moves on by itself while the screen is up.
    pub(super) fn poll_reviews(&mut self, clock: f64, tx: &mut Tx) -> bool {
        let reviews = self.reviews_mut();
        let mut has_changed = false;
        if reviews.copied_until.is_some_and(|until| until <= clock) {
            reviews.copied_until = None;
            has_changed = true;
        }
        for pull in reviews.pulls.values_mut() {
            if pull.armed_until.is_some_and(|until| until <= clock) {
                pull.armed_until = None;
                has_changed = true;
            }
        }
        if !self.is_visible || self.main_route() != Some(Route::PrReview) {
            return has_changed;
        }
        let (queue_at, pull_at) = {
            let reviews = self.reviews_mut();
            (reviews.next_queue, reviews.next_pull)
        };
        if queue_at <= clock {
            self.read_queue(false, tx);
            has_changed = true;
        }
        if pull_at <= clock
            && let Some(pr) = self.review_board().and_then(|s| self.review_pull(&s))
        {
            let detail = self.pull(&pr).and_then(|pull| pull.detail.as_ref());
            // A merged one doesn't move any more.
            if detail.is_none_or(|detail| detail.summary.state == PrState::Open) {
                self.read_pull(&pr, tx);
                has_changed = true;
            }
        }
        has_changed
    }
}
