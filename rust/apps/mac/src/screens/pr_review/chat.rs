//! The chat beside a pull request: a thread of its own, or a buddy that follows the user from one to the next. Nothing
//! is sent to an agent until the user picks or writes something. What is said in it is the captain's screen's to show.

use std::collections::HashMap;

use clawban_domain::agent_runtime::{StartIn, StartRequest, Started};
use clawban_domain::board::link::DeepLink;
use clawban_domain::board::review::ReviewBuddy;
use clawban_domain::coordinator::CoordinatorThread;
use clawban_domain::ids::{BoardId, BuddyId};
use clawban_domain::pr::ids::PrId;
use clawban_domain::search::mentions;
use clawban_domain::time::Timestamp;
use clawban_engine::command::{BoardCommand, ReviewEdit};
use clawban_engine::crew::chosen_model;
use clawban_engine::outbound::Answer;
use clawban_engine::services::Desk;
use clawban_integrations::t3::models::ThreadRole;
use clawban_kit::chat::ChatState;
use clawban_store::seed::Seed;
use rune::{TextEdit, Tx};

use super::rules;
use super::state::Shown;
use super::words;
use crate::screens::bridge::act::Sent;
use crate::screens::captain::starts::Opening;
use crate::screens::captain::subject::{Subject, Who};
use crate::shell::drafts::is_typed;
use crate::shell::route::Route;
use crate::shell::sending::Sending;
use crate::shell::state::AppState;

/// "Or ask your own question…".
pub const QUESTION: &str = "review-question";

/// The question a pull request's chat would start with on one board, and why that failed the last time.
#[derive(Default)]
pub struct Asking {
    pub question: TextEdit,
    pub error: Option<String>,
}

#[derive(Default)]
pub struct ChatPane {
    asking: HashMap<(BoardId, PrId), Asking>,
    /// Whether T3 Code is on this Mac, once it was looked for.
    pub has_t3: Option<bool>,
    /// What is unfolded and what was copied in the comments.
    pub kit: ChatState,
}

impl ChatPane {
    pub fn asking(&self, board: BoardId, pr: &PrId) -> Option<&Asking> {
        self.asking.get(&(board, pr.clone()))
    }

    pub fn asking_mut(&mut self, board: BoardId, pr: &PrId) -> &mut Asking {
        self.asking.entry((board, pr.clone())).or_default()
    }

    /// Forgets the questions of the boards that aren't there.
    pub fn keep(&mut self, is_there: impl Fn(BoardId) -> bool) {
        self.asking.retain(|(board, _), _| is_there(*board));
    }

    /// Whether a question is written that wasn't asked, on a board that `is_there`.
    pub fn has_draft(&self, is_there: impl Fn(BoardId) -> bool) -> bool {
        let mut asking = self.asking.iter();
        asking.any(|((board, _), asking)| is_there(*board) && is_typed(&asking.question))
    }
}

/// A buddy to be.
#[derive(Debug)]
pub struct NewBuddy {
    pub emoji: TextEdit,
    pub name: TextEdit,
    pub error: Option<String>,
}

impl Default for NewBuddy {
    fn default() -> Self {
        Self {
            emoji: TextEdit::new("🧐"),
            name: TextEdit::default(),
            error: None,
        }
    }
}

impl NewBuddy {
    /// What it is called and drawn with, once both are there.
    pub fn named(&self) -> Option<(String, String)> {
        let (emoji, name) = (self.emoji.text.trim(), self.name.text.trim());
        let is_there = !emoji.is_empty() && !name.is_empty();
        // An emoji can be several characters.
        let emoji = emoji.chars().take(4).collect();
        is_there.then(|| (emoji, name.to_owned()))
    }
}

/// Whose chat is on show: the buddy's when one is picked, else the pull request's own if it has one.
pub fn who(shown: &Shown, pr: Option<&PrId>) -> Option<Who> {
    if let Some(buddy) = rules::shown_buddy(&shown.config) {
        return Some(Who::ReviewBuddy(buddy.id));
    }
    let name = pr?.to_string();
    let has_chat = shown.config.threads.contains_key(&name);
    has_chat.then_some(Who::PrChat(name))
}

fn new_buddy_id() -> Option<BuddyId> {
    Some(BuddyId::random_from(Seed::random().ok()?.bytes()))
}

fn started_thread(started: &Started, now: Timestamp) -> CoordinatorThread {
    CoordinatorThread {
        link: started.link.clone(),
        runtime: Some(started.runtime),
        rex: started.rex.clone(),
        ..CoordinatorThread::new(started.thread.clone(), now)
    }
}

/// How a chat whose thread is lost starts again. A pull request's hears about it once more, with the message that couldn't
/// be sent; a buddy hears who it is.
pub fn reopen(app: &AppState, lost: &Subject, message: String) -> Result<Opening, String> {
    let shown = app.review_board().filter(|shown| shown.board == lost.board);
    let shown = shown.ok_or("Open its board first.")?;
    let on_show = app.review_pull(&shown);
    let (title, prompt) = match &lost.who {
        Who::PrChat(name) => {
            let pr = on_show.filter(|pr| pr.to_string() == *name);
            let pull = pr.as_ref().and_then(|pr| app.pull(pr));
            let detail = pull.and_then(|pull| Some((pull, pull.detail.as_ref()?)));
            let (pull, detail) = detail.ok_or("The pull request is still being read.")?;
            let question = if message.trim().is_empty() {
                "Let's continue reviewing this PR."
            } else {
                &message
            };
            (
                words::thread_title(&detail.summary),
                words::opening(detail, &pull.files, question),
            )
        }
        Who::ReviewBuddy(id) => {
            let buddy = shown.config.buddies.iter().find(|buddy| buddy.id == *id);
            let buddy = buddy.ok_or("This buddy isn't on the board any more.")?;
            let repo = on_show.map(|pr| pr.repo.to_string());
            (
                words::buddy_thread_title(&buddy.emoji, &buddy.name),
                words::buddy_opening(&buddy.name, repo.as_deref()),
            )
        }
        _ => return Err("This isn't a review chat.".to_owned()),
    };
    let request = app.thread_request(&shown, title, prompt);
    let request = request.ok_or("Link a T3 Code project in Board Settings first.")?;
    let (board, who) = (lost.board, lost.who.clone());
    Ok(Box::new(move |desk| {
        let started = match desk.tools.out.start(&request) {
            Ok(Answer::Done(started)) => started,
            Ok(Answer::DryRun) => return Ok(Answer::DryRun),
            Err(why) => return Err(why.to_string()),
        };
        let engine = &desk.tools.engine;
        let thread = started_thread(&started, engine.now());
        let edit = match who {
            Who::ReviewBuddy(id) => {
                // The buddies as they are now: starting took a while.
                let view = engine.view();
                let review = view.board(board).and_then(|board| board.review.as_ref());
                let mut buddies = review
                    .map(|review| review.buddies.clone())
                    .unwrap_or_default();
                for buddy in buddies.iter_mut().filter(|buddy| buddy.id == id) {
                    buddy.thread = thread.clone();
                }
                ReviewEdit::Buddies(buddies)
            }
            Who::PrChat(name) => ReviewEdit::Thread(name, Some(thread)),
            _ => return Ok(Answer::Done(())),
        };
        let edit = BoardCommand::EditReview(board, Box::new(edit));
        engine.apply(edit).map_err(|why| why.to_string())?;
        Ok(Answer::Done(()))
    }))
}

impl AppState {
    fn chat_pane(&mut self) -> &mut ChatPane {
        &mut self.reviews_mut().chat
    }

    /// The board, and the pull request on show.
    fn reviewing(&self) -> Option<(Shown, Option<PrId>)> {
        let shown = self.review_board()?;
        let pr = self.review_pull(&shown);
        Some((shown, pr))
    }

    /// The chat on show.
    pub(super) fn review_subject(&self) -> Option<Subject> {
        let (shown, pr) = self.reviewing()?;
        let view = self.view()?;
        Subject::of(&view, view.board(shown.board)?, who(&shown, pr.as_ref())?)
    }

    pub(super) fn look_for_t3(&mut self, tx: &mut Tx) {
        let Some(engine) = self.engine().cloned() else {
            return;
        };
        let look = move || Some(engine.ports().lookups.t3_installed());
        let done = |app: &mut Self, is_there: Option<bool>, _: &mut Tx| {
            // When nobody could look, a start says what is wrong.
            app.chat_pane().has_t3 = Some(is_there.unwrap_or(true));
        };
        self.in_background(look, done, tx);
    }

    /// Puts `text` in the message box, with the chat on show. With no chat yet it goes into the question for a new one.
    pub(super) fn mention_in_review(&mut self, text: &str, tx: &mut Tx) {
        let Some((shown, pr)) = self.reviewing() else {
            return;
        };
        if shown.config.chat_hidden {
            self.edit_review(ReviewEdit::ChatHidden(false), tx);
        }
        if let Some(on) = self.review_subject() {
            self.write_in_chat(on.thread(), text, tx);
        } else if let Some(pr) = pr {
            let question = &mut self.chat_pane().asking_mut(shown.board, &pr).question;
            let before = question.text.trim_end();
            let all = if before.is_empty() {
                format!("{text} ")
            } else {
                format!("{before} {text} ")
            };
            *question = TextEdit::new(all);
            tx.focus_when_shown(QUESTION, false);
        }
    }

    /// With ⌘ held, a press on another board in the sidebar names its captain in the review's chat, to be asked, while
    /// that chat is on show. Whether it did.
    pub fn is_board_mention(&mut self, board: BoardId, tx: &mut Tx) -> bool {
        let is_shown = self.main_route() == Some(Route::PrReview)
            && self
                .review_board()
                .is_some_and(|shown| !shown.config.chat_hidden);
        if !tx.mods().cmd || !is_shown {
            return false;
        }
        let Some(reference) = self.coordinator_to_ask(DeepLink::Board(board)) else {
            return false;
        };
        self.mention_in_review(&reference, tx);
        true
    }

    /// How a review's chat names whoever answers for `link`: another board's captain, or its mission's mate. A board
    /// without a captain is named itself.
    fn coordinator_to_ask(&self, link: DeepLink) -> Option<String> {
        let (shown, _) = self.reviewing()?;
        let view = self.view()?;
        match link {
            DeepLink::Board(id) | DeepLink::Captain(id) if id != shown.board => {
                let board = view.board(id)?;
                Some(match board.captain {
                    Some(_) => mentions::captain_reference(board),
                    None => mentions::board_reference(board),
                })
            }
            DeepLink::Mission(id) => {
                let (board, _) = view.mission(id)?;
                let facts = view.facts(board, self.seen());
                let mission = facts.iter().find(|mission| mission.id == id)?;
                (board.id != shown.board).then(|| mentions::mission_mate_reference(mission))
            }
            _ => None,
        }
    }

    /// With ⌘ held a press on something names it in the chat, and does nothing else.
    pub(super) fn is_mention(&mut self, text: impl FnOnce() -> String, tx: &mut Tx) -> bool {
        let is_held = tx.mods().cmd;
        if is_held {
            self.mention_in_review(&text(), tx);
        }
        is_held
    }

    fn thread_request(&self, shown: &Shown, title: String, prompt: String) -> Option<StartRequest> {
        let view = self.view()?;
        let board = view.board(shown.board)?;
        Some(StartRequest {
            card: None,
            board: board.id,
            board_name: board.name.clone(),
            title: Some(title),
            prompt,
            base_branch: None,
            branch: None,
            use_worktree: false,
            start_in: StartIn::T3 {
                project: board.t3.as_ref()?.project_id.clone(),
                model: chosen_model(Some(board), &self.settings(), ThreadRole::Agent),
                options: Vec::new(),
            },
            allow_slash_passthrough: false,
        })
    }

    /// Starts the pull request's own chat with a question.
    pub(super) fn start_review_chat(&mut self, question: &str, tx: &mut Tx) {
        let question = question.trim();
        let Some((shown, Some(pr))) = self.reviewing() else {
            return;
        };
        let board = shown.board;
        let what = Sending::ReviewChat(board, pr.clone());
        if question.is_empty() || self.is_sending(&what) {
            return;
        }
        let Some(pull) = self.pull(&pr) else { return };
        let Some(detail) = &pull.detail else { return };
        let title = words::thread_title(&detail.summary);
        let prompt = words::opening(detail, &pull.files, question);
        let Some(request) = self.thread_request(&shown, title, prompt) else {
            return;
        };
        self.chat_pane().asking_mut(board, &pr).error = None;
        let asked = question.to_owned();
        let would_have = format!("start a chat about {pr} in T3 Code");
        let start = move |desk: &Desk| desk.tools.out.start(&request);
        let done = move |app: &mut Self, sent: Sent<Started>, tx: &mut Tx| {
            let now = app.now();
            match sent {
                Sent::Done(started) => {
                    let thread = started_thread(&started, now);
                    let asking = app.chat_pane().asking.remove(&(board, pr.clone()));
                    let written = asking.map(|asking| asking.question.text.clone());
                    // The chat takes the question's place, so what else was written there goes in its message box.
                    let other = written.filter(|text| !["", &asked].contains(&text.trim()));
                    if let Some(other) = other.filter(|_| app.review_config(board).is_some()) {
                        let chat = app.chats_mut().chat(&thread.thread_id);
                        chat.of = Some((board, Who::PrChat(pr.to_string())));
                        chat.draft.set(&other);
                    }
                    let edit = ReviewEdit::Thread(pr.to_string(), Some(thread));
                    app.edit_review_on(board, edit, tx);
                }
                Sent::DryRun => {}
                Sent::Failed(why) => {
                    if app.review_config(board).is_some() {
                        app.chat_pane().asking_mut(board, &pr).error = Some(why);
                    }
                }
            }
        };
        self.act_once(what, would_have, start, done, tx);
    }

    /// Starts the buddy the sheet describes. It is told who it is, and reviews nothing.
    pub(super) fn start_buddy(&mut self, tx: &mut Tx) {
        let Some((shown, pr)) = self.reviewing() else {
            return;
        };
        let Some((emoji, name)) = self.new_buddy().and_then(NewBuddy::named) else {
            return;
        };
        let repo = pr.map(|pr| pr.repo.to_string());
        let title = words::buddy_thread_title(&emoji, &name);
        let prompt = words::buddy_opening(&name, repo.as_deref());
        let Some(request) = self.thread_request(&shown, title, prompt) else {
            return;
        };
        let board = shown.board;
        let would_have = format!("start the review buddy {name} in T3 Code");
        let start = move |desk: &Desk| desk.tools.out.start(&request);
        let done = move |app: &mut Self, sent: Sent<Started>, tx: &mut Tx| {
            let now = app.now();
            match sent {
                Sent::Done(started) => {
                    let Some(id) = new_buddy_id() else { return };
                    let buddy = ReviewBuddy {
                        id,
                        name,
                        emoji,
                        thread: started_thread(&started, now),
                        prs: Vec::new(),
                        created_at: now,
                        retired_at: None,
                    };
                    if app.new_buddy_on(board).is_some() {
                        app.reviews_mut().sheets.remove(&Some(board));
                    }
                    app.add_buddy(board, buddy, tx);
                }
                Sent::DryRun => {}
                Sent::Failed(why) => {
                    if let Some(new) = app.new_buddy_on(board) {
                        new.error = Some(why);
                    }
                }
            }
        };
        self.act_once(Sending::ReviewBuddy(board), would_have, start, done, tx);
    }

    /// Gives a board a buddy and shows its chat there, whichever board is on show.
    pub(super) fn add_buddy(&mut self, board: BoardId, buddy: ReviewBuddy, tx: &mut Tx) {
        let Some(config) = self.review_config(board) else {
            return;
        };
        let id = buddy.id;
        let mut buddies = config.buddies;
        buddies.push(buddy);
        for edit in [
            ReviewEdit::Buddies(buddies),
            ReviewEdit::ActiveBuddy(Some(id)),
            ReviewEdit::ChatHidden(false),
        ] {
            self.edit_review_on(board, edit, tx);
        }
    }

    pub(super) fn edit_buddies(&mut self, change: impl FnOnce(&mut Vec<ReviewBuddy>), tx: &mut Tx) {
        if let Some(shown) = self.review_board() {
            let mut buddies = shown.config.buddies;
            change(&mut buddies);
            self.edit_review(ReviewEdit::Buddies(buddies), tx);
        }
    }

    /// Shows a buddy's chat, or with `None` the pull request's own.
    pub(super) fn talk_to_buddy(&mut self, buddy: Option<BuddyId>, tx: &mut Tx) {
        self.edit_review(ReviewEdit::ActiveBuddy(buddy), tx);
        self.edit_review(ReviewEdit::ChatHidden(false), tx);
    }

    /// Takes a buddy out of the lists, or brings it back. Its thread stays.
    pub(super) fn retire_buddy(&mut self, id: BuddyId, is_retired: bool, tx: &mut Tx) {
        let now = self.now();
        let change = |all: &mut Vec<ReviewBuddy>| {
            for buddy in all.iter_mut().filter(|buddy| buddy.id == id) {
                buddy.retired_at = is_retired.then_some(now);
            }
        };
        self.edit_buddies(change, tx);
        self.leave_buddy(id, is_retired, tx);
    }

    /// Forgets a buddy here. Its thread is left alone.
    pub(super) fn remove_buddy(&mut self, id: BuddyId, tx: &mut Tx) {
        self.edit_buddies(|all| all.retain(|buddy| buddy.id != id), tx);
        self.leave_buddy(id, true, tx);
    }

    fn leave_buddy(&mut self, id: BuddyId, leaves: bool, tx: &mut Tx) {
        let active = self
            .review_board()
            .and_then(|shown| shown.config.active_buddy);
        if leaves && active == Some(id) {
            self.edit_review(ReviewEdit::ActiveBuddy(None), tx);
        }
    }

    /// Puts the pull request on show in the buddy's message box. The user sends it.
    pub(super) fn bring_in(&mut self, id: BuddyId, tx: &mut Tx) {
        let Some((_, Some(pr))) = self.reviewing() else {
            return;
        };
        let detail = self.pull(&pr).and_then(|pull| pull.detail.as_ref());
        let Some(text) = detail.map(|detail| words::of_pull(&detail.summary)) else {
            return;
        };
        self.mention_in_review(&text, tx);
        let name = pr.to_string();
        let change = |all: &mut Vec<ReviewBuddy>| {
            let buddy = all.iter_mut().find(|buddy| buddy.id == id);
            if let Some(buddy) = buddy.filter(|buddy| !buddy.prs.contains(&name)) {
                buddy.prs.push(name);
            }
        };
        self.edit_buddies(change, tx);
    }

    /// Follows a link in a comment: `path:line` goes to that file here.
    pub(super) fn follow_review_link(&mut self, link: &str, tx: &mut Tx) {
        if !self.show_cited(link, tx) {
            self.open_named_link(link, tx);
        }
    }

    fn show_cited(&mut self, link: &str, tx: &mut Tx) -> bool {
        words::citation(link).is_some_and(|(path, line)| self.show_file(&path, Some(line), tx))
    }

    /// Follows a link in the chat: `path:line` goes to that file here, the rest where the other chats' links go. With ⌘
    /// held, what it is about is named in this chat's message, not in the captain's.
    pub fn open_review_link(&mut self, link: &str, tx: &mut Tx) {
        if tx.mods().cmd {
            let cited = words::citation(link).map(|_| words::of_file(link));
            let asked = || DeepLink::parse(link).and_then(|link| self.coordinator_to_ask(link));
            if let Some(words) = cited.or_else(asked).or_else(|| self.reference_to(link)) {
                self.mention_in_review(&words, tx);
                return;
            }
        }
        if !self.show_cited(link, tx) {
            self.open_chat_link(link, tx);
        }
    }

    /// Escape in the message box: the keyboard goes back to the list. A captain's panel beside it stays.
    pub fn leave_review_chat(&self, tx: &mut Tx) {
        tx.focus(super::queue::LIST, false);
    }
}
