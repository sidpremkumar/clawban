//! The chat beside a pull request: a thread of its own, or a buddy that follows the user from one to the next. Nothing
//! is sent to an agent until the user picks or writes something.

use std::collections::HashMap;
use std::rc::Rc;

use clawban_domain::agent_runtime::{ReadRequest, StartIn, StartRequest, Started, ThreadMessage};
use clawban_domain::board::review::ReviewBuddy;
use clawban_domain::board::workspace::ThreadModel;
use clawban_domain::card::agent::{AgentStatus, CardAgent};
use clawban_domain::coordinator::CoordinatorThread;
use clawban_domain::ids::{BuddyId, ThreadId};
use clawban_domain::pr::ids::PrId;
use clawban_domain::time::Timestamp;
use clawban_engine::command::ReviewEdit;
use clawban_engine::services::Desk;
use clawban_integrations::t3::models::{ThreadRole, configured};
use clawban_kit::chat::{ChatState, MessageText, Speaker};
use clawban_kit::composer::Draft;
use clawban_kit::markdown::LinkIndex;
use clawban_store::seed::Seed;
use rune::{TextEdit, Tx};

use super::rules;
use super::state::Shown;
use super::words;
use crate::screens::bridge::act::Sent;
use crate::shell::state::AppState;

/// The open chat is read again this often.
const EVERY: f64 = 5.0;
/// How many messages of a thread are shown.
const NEWEST: usize = 60;

/// The message box's text field.
pub const FIELD: &str = "composer";
/// "Or ask your own question…".
pub const QUESTION: &str = "review-question";

/// A message, ready to draw.
pub struct Said {
    pub message: ThreadMessage,
    pub text: Rc<MessageText>,
}

#[derive(Default)]
pub struct Conversation {
    /// `None` until it was read.
    pub said: Option<Vec<Said>>,
    pub error: Option<String>,
    pub draft: Draft,
    pub is_sending: bool,
    is_reading: bool,
}

#[derive(Default)]
pub struct ChatPane {
    talks: HashMap<ThreadId, Conversation>,
    pub question: TextEdit,
    pub is_starting: bool,
    pub start_error: Option<String>,
    /// Whether T3 Code is on this Mac, once it was looked for.
    pub has_t3: Option<bool>,
    /// What is unfolded and what was copied.
    pub kit: ChatState,
    next: f64,
}

impl ChatPane {
    pub fn talk(&self, thread: &ThreadId) -> Option<&Conversation> {
        self.talks.get(thread)
    }

    pub fn talk_mut(&mut self, thread: &ThreadId) -> &mut Conversation {
        self.talks.entry(thread.clone()).or_default()
    }
}

impl Conversation {
    pub fn hear(&mut self, said: Vec<ThreadMessage>) {
        let old = self.said.take().unwrap_or_default();
        let is_same = |(old, new): (&Said, &ThreadMessage)| old.message == *new;
        if old.len() == said.len() && old.iter().zip(&said).all(is_same) {
            self.said = Some(old);
            return;
        }
        let ready = said.into_iter().map(|message| {
            let speaker = if message.by_agent {
                Speaker::Agent
            } else {
                Speaker::User
            };
            let text = MessageText::new(speaker, &message.text, &LinkIndex::default());
            Said {
                message,
                text: Rc::new(text),
            }
        });
        self.said = Some(ready.collect());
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

/// The chat on show: the buddy's when one is picked, else the pull request's own.
pub fn thread<'a>(shown: &'a Shown, pr: Option<&PrId>) -> Option<&'a CoordinatorThread> {
    let buddy = rules::shown_buddy(&shown.config).map(|buddy| &buddy.thread);
    buddy.or_else(|| shown.config.threads.get(&pr?.to_string()))
}

fn new_buddy_id() -> Option<BuddyId> {
    Some(BuddyId::random_from(Seed::random().ok()?.bytes()))
}

fn agent_of(thread: &CoordinatorThread) -> CardAgent {
    CardAgent {
        runtime: Some(thread.effective_runtime()),
        rex: thread.rex.clone(),
        link: thread.link.clone(),
        ..CardAgent::new(
            thread.thread_id.clone(),
            AgentStatus::Unknown,
            thread.started_at,
        )
    }
}

fn started_thread(started: &Started, now: Timestamp) -> CoordinatorThread {
    CoordinatorThread {
        link: started.link.clone(),
        runtime: Some(started.runtime),
        rex: started.rex.clone(),
        ..CoordinatorThread::new(started.thread.clone(), now)
    }
}

impl AppState {
    /// What is typed in the chat on show.
    pub(super) fn review_draft(&mut self) -> &mut Draft {
        let thread = self.talking_to().and_then(|(_, _, thread)| thread);
        let id = thread.map_or_else(|| ThreadId::new(""), |thread| thread.thread_id);
        &mut self.chat_pane().talk_mut(&id).draft
    }

    fn chat_pane(&mut self) -> &mut ChatPane {
        &mut self.reviews_mut().chat
    }

    /// The board, the pull request on show, and the thread the chat has.
    fn talking_to(&self) -> Option<(Shown, Option<PrId>, Option<CoordinatorThread>)> {
        let shown = self.review_board()?;
        let pr = self.review_pull(&shown);
        let thread = thread(&shown, pr.as_ref()).cloned();
        Some((shown, pr, thread))
    }

    pub(super) fn look_for_t3(&mut self, tx: &mut Tx) {
        let Some(engine) = self.engine().cloned() else {
            return;
        };
        let look = move || engine.ports().lookups.t3_installed();
        let done = |app: &mut Self, is_there: bool, _: &mut Tx| {
            app.chat_pane().has_t3 = Some(is_there);
        };
        self.in_background(look, done, tx);
    }

    /// Reads what was said in the chat on show.
    pub(super) fn read_review_chat(&mut self, tx: &mut Tx) {
        let clock = tx.clock();
        self.chat_pane().next = clock + EVERY;
        let Some((shown, _, Some(thread))) = self.talking_to() else {
            return;
        };
        if shown.config.chat_hidden {
            return;
        }
        tx.wake_at(clock + EVERY);
        let id = thread.thread_id.clone();
        if self.place.is_demo() {
            let talk = self.chat_pane().talk_mut(&id);
            if talk.said.is_none() {
                talk.hear(super::demo::chat());
            }
            return;
        }
        let Some(engine) = self.engine().cloned() else {
            return;
        };
        let talk = self.chat_pane().talk_mut(&id);
        if talk.is_reading {
            return;
        }
        talk.is_reading = true;
        let read = move || {
            let runtime = engine.ports().runtimes.get(thread.effective_runtime());
            let newest = ReadRequest { limit: NEWEST };
            let read = runtime.and_then(|runtime| runtime.read(&agent_of(&thread), newest));
            read.map_err(|why| why.to_string())
        };
        let done = move |app: &mut Self, read: Result<Vec<ThreadMessage>, String>, _: &mut Tx| {
            let talk = app.chat_pane().talk_mut(&id);
            talk.is_reading = false;
            match read {
                Ok(said) => {
                    talk.hear(said);
                    talk.error = None;
                }
                Err(why) => talk.error = Some(why),
            }
        };
        self.in_background(read, done, tx);
    }

    pub(super) fn poll_review_chat(&mut self, clock: f64, tx: &mut Tx) -> bool {
        if self.chat_pane().next > clock {
            return false;
        }
        self.read_review_chat(tx);
        true
    }

    /// Puts `text` in the message box, with the chat on show. With no chat yet it goes into the question for a new one.
    pub(super) fn mention_in_review(&mut self, text: &str, tx: &mut Tx) {
        let Some((shown, _, thread)) = self.talking_to() else {
            return;
        };
        if shown.config.chat_hidden {
            self.edit_review(ReviewEdit::ChatHidden(false), tx);
        }
        if let Some(thread) = thread {
            self.chat_pane()
                .talk_mut(&thread.thread_id)
                .draft
                .insert(text);
            tx.focus_when_shown(FIELD, false);
        } else {
            let question = &mut self.chat_pane().question;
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

    /// With ⌘ held a press on something names it in the chat, and does nothing else.
    pub(super) fn is_mention(&mut self, text: impl FnOnce() -> String, tx: &mut Tx) -> bool {
        let is_held = tx.mods().cmd;
        if is_held {
            self.mention_in_review(&text(), tx);
        }
        is_held
    }

    pub(super) fn send_review_message(&mut self, tx: &mut Tx) {
        let Some((_, _, Some(thread))) = self.talking_to() else {
            return;
        };
        let talk = self.chat_pane().talk_mut(&thread.thread_id);
        let message = talk.draft.markdown();
        if message.trim().is_empty() || talk.is_sending {
            return;
        }
        let id = thread.thread_id.clone();
        let sent = move |app: &mut Self, tx: &mut Tx| {
            app.chat_pane().talk_mut(&id).draft.set("");
            app.read_review_chat(tx);
        };
        let would_have = "send your message to the review agent".to_owned();
        self.tell_coordinator(&thread, message, would_have, sent, tx);
    }

    /// The model the user chose for agents, for a thread on this board.
    fn review_model(&self, shown: &Shown) -> Option<ThreadModel> {
        let settings = self.settings();
        let view = self.view()?;
        let general = settings.t3.provider.clone().zip(settings.t3.model.clone());
        let general = general.map(|(provider, model)| ThreadModel { provider, model });
        configured(
            ThreadRole::Agent,
            view.board(shown.board)?.models.as_ref(),
            &settings.t3.models,
            general.as_ref(),
        )
        .cloned()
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
                model: self.review_model(shown),
                options: Vec::new(),
            },
            allow_slash_passthrough: false,
        })
    }

    /// Starts the pull request's own chat with a question.
    pub(super) fn start_review_chat(&mut self, question: &str, tx: &mut Tx) {
        let question = question.trim();
        let Some((shown, Some(pr), _)) = self.talking_to() else {
            return;
        };
        if question.is_empty() || self.chat_pane().is_starting {
            return;
        }
        let Some(pull) = self.pull(&pr) else { return };
        let Some(detail) = &pull.detail else { return };
        let title = words::thread_title(&detail.summary);
        let prompt = words::opening(detail, &pull.files, question);
        let Some(request) = self.thread_request(&shown, title, prompt) else {
            return;
        };
        let pane = self.chat_pane();
        pane.is_starting = true;
        pane.start_error = None;
        let would_have = format!("start a chat about {pr} in T3 Code");
        let start = move |desk: &Desk| desk.tools.out.start(&request);
        let done = move |app: &mut Self, sent: Sent<Started>, tx: &mut Tx| {
            let now = app.now();
            let pane = app.chat_pane();
            pane.is_starting = false;
            match sent {
                Sent::Done(started) => {
                    pane.question = TextEdit::default();
                    let thread = started_thread(&started, now);
                    app.edit_review(ReviewEdit::Thread(pr.to_string(), Some(thread)), tx);
                    app.read_review_chat(tx);
                }
                Sent::DryRun => {}
                Sent::Failed(why) => pane.start_error = Some(why),
            }
        };
        self.act_outside(would_have, start, done, tx);
    }

    /// Starts the buddy the sheet describes. It is told who it is, and reviews nothing.
    pub(super) fn start_buddy(&mut self, tx: &mut Tx) {
        let Some((shown, pr, _)) = self.talking_to() else {
            return;
        };
        let Some((emoji, name)) = self.new_buddy().and_then(NewBuddy::named) else {
            return;
        };
        if self.chat_pane().is_starting {
            return;
        }
        let repo = pr.map(|pr| pr.repo.to_string());
        let title = words::buddy_thread_title(&emoji, &name);
        let prompt = words::buddy_opening(&name, repo.as_deref());
        let Some(request) = self.thread_request(&shown, title, prompt) else {
            return;
        };
        self.chat_pane().is_starting = true;
        let would_have = format!("start the review buddy {name} in T3 Code");
        let start = move |desk: &Desk| desk.tools.out.start(&request);
        let done = move |app: &mut Self, sent: Sent<Started>, tx: &mut Tx| {
            let now = app.now();
            app.chat_pane().is_starting = false;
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
                    app.reviews_mut().sheet = None;
                    app.add_buddy(buddy, tx);
                }
                Sent::DryRun => {}
                Sent::Failed(why) => app.fail_new_buddy(why),
            }
        };
        self.act_outside(would_have, start, done, tx);
    }

    pub(super) fn add_buddy(&mut self, buddy: ReviewBuddy, tx: &mut Tx) {
        let id = buddy.id;
        self.edit_buddies(|all| all.push(buddy), tx);
        self.talk_to_buddy(Some(id), tx);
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
        self.read_review_chat(tx);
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
        let Some((_, Some(pr), _)) = self.talking_to() else {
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

    /// Opens the chat's thread in the app it runs in.
    pub(super) fn open_review_thread(&mut self, tx: &mut Tx) {
        let Some((_, _, Some(thread))) = self.talking_to() else {
            return;
        };
        let Some(engine) = self.engine().cloned() else {
            return;
        };
        let open = move || {
            let ports = engine.ports();
            crate::shell::open::coordinator(
                thread.effective_runtime(),
                thread.link.as_deref(),
                thread.rex.as_ref(),
                &ports.runtimes,
                ports.opener.as_ref(),
            )
        };
        let done = |app: &mut Self, problem: Option<String>, tx: &mut Tx| {
            if let Some(why) = problem {
                app.warn(why, tx);
            }
        };
        self.in_background(open, done, tx);
    }

    /// Follows a link in a message: `path:line` goes to that file here.
    pub(super) fn follow_review_link(&mut self, link: &str, tx: &mut Tx) {
        if let Some((path, line)) = words::citation(link)
            && self.show_file(&path, Some(line), tx)
        {
            return;
        }
        self.open_text_link(link, tx);
    }
}
