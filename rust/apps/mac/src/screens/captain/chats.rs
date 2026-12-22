//! The conversations the app has open: one [`Chat`] for each thread, the thread that reads the one on show, and what the
//! user does in it.

use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use clawban_domain::agent_runtime::RuntimeKind;
use clawban_domain::ids::{BoardId, CanvasId, ThreadId};
use clawban_domain::pr::PrDetails;
use clawban_engine::command::{Digest, InboxCommand, InboxMark};
use clawban_engine::events::Change;
use clawban_engine::outbound::ThreadAct;
use clawban_engine::ports::ThisMac;
use clawban_integrations::rex::redact::Redactor;
use clawban_integrations::t3::db::queue::Push;
use clawban_integrations::t3::models::Provider;
use clawban_integrations::t3::skills::Skill;
use clawban_kit::chat::{ChatActions, ChatState, FormReply};
use clawban_kit::ui::{DryRunNotice, Toast, ToastTone};
use rune::{ClipboardContent, FileDialogOptions, Tx};

use super::chat::{Chat, Fate, Status, attachment};
use super::gate::{Outcome, message_notice};
use super::note::{Note, note};
use super::picker::ThreadPicker;
use super::pictures::{Picture, Pictures};
use super::recovery::{Problem, notice};
use super::source::{self, Follower, Key, Library, Read};
use super::starts::Starts;
use super::subject::{self, Subject, Who};
use super::{demo, links};
use crate::screens::bridge::requests::response;
use crate::screens::quick_task::files::{copied, pasted};
use crate::shell::state::AppState;

/// How many chats keep what was read of them, beside the one on show.
const KEPT: usize = 24;

/// The transcript's scroll viewport.
pub const TRANSCRIPT: &str = "transcript";
/// The message box's text field.
pub const FIELD: &str = "composer";

pub struct Chats {
    chats: HashMap<ThreadId, Chat>,
    /// The last one on show at the end.
    recent: Vec<ThreadId>,
    /// The one on show.
    pub shown: Option<Subject>,
    follower: Option<Follower>,
    library: Option<Arc<dyn Library>>,
    /// What is unfolded and what was copied, in any chat.
    pub state: ChatState,
    pub actions: Rc<ChatActions<AppState>>,
    pub pictures: Pictures,
    /// What a "/" offers, by where it was looked for.
    skills: Option<(SkillsOf, Rc<[Skill]>)>,
    /// The models T3 has, once they were read.
    providers: Option<Rc<[Provider]>>,
    pub starts: Starts,
    /// The list of threads to make the captain, while it is up.
    pub picker: Option<ThreadPicker>,
    /// How many times a transcript was given something new, for the tests of a quiet one.
    #[cfg(test)]
    pub heard: usize,
    /// How many rows of a transcript were built.
    #[cfg(test)]
    pub built: std::cell::Cell<usize>,
}

type SkillsOf = (RuntimeKind, Option<PathBuf>);

fn state_of(app: &mut AppState) -> &mut ChatState {
    &mut app.chats_mut().state
}

impl Default for Chats {
    fn default() -> Self {
        let actions = ChatActions::new(state_of, |app: &mut AppState, url, tx| {
            app.open_chat_link(url, tx);
        });
        Self {
            chats: HashMap::new(),
            recent: Vec::new(),
            shown: None,
            follower: None,
            library: None,
            state: ChatState::default(),
            actions: Rc::new(actions),
            pictures: Pictures::default(),
            skills: None,
            providers: None,
            starts: Starts::default(),
            picker: None,
            #[cfg(test)]
            heard: 0,
            #[cfg(test)]
            built: std::cell::Cell::default(),
        }
    }
}

impl Chats {
    pub fn get(&self, thread: &ThreadId) -> Option<&Chat> {
        self.chats.get(thread)
    }

    pub fn chat(&mut self, thread: &ThreadId) -> &mut Chat {
        self.chats.entry(thread.clone()).or_default()
    }

    /// Takes what is being written to `old` along to `new`, unless something is written there already.
    pub fn hand_over(&mut self, old: &ThreadId, new: &ThreadId) {
        let from = self.chat(old);
        from.notice = None;
        if !from.can_send() {
            return;
        }
        let (text, files) = (from.draft.markdown(), std::mem::take(&mut from.files));
        let attachments = std::mem::take(&mut from.attachments);
        from.draft.set("");
        let to = self.chat(new);
        if !to.can_send() {
            to.draft.set(&text);
            (to.files, to.attachments) = (files, attachments);
        }
    }

    pub fn hear_picture(&mut self, location: String, read: Result<Picture, String>) {
        self.pictures.hear(location, read);
    }

    pub fn providers(&self) -> &[Provider] {
        self.providers.as_deref().unwrap_or_default()
    }

    pub fn skills(&self) -> &[Skill] {
        self.skills.as_ref().map_or(&[], |(_, skills)| skills)
    }

    /// Lets go of the chats that weren't on show for the longest. One with something typed stays.
    fn trim(&mut self, thread: &ThreadId) {
        self.recent.retain(|id| id != thread);
        self.recent.push(thread.clone());
        while self.recent.len() > KEPT {
            let old = self.recent.remove(0);
            if self.chats.get(&old).is_some_and(|chat| !chat.can_send()) {
                self.chats.remove(&old);
            }
        }
    }
}

/// The boards' canvases and names, as a chat needs them.
fn surroundings(
    app: &mut AppState,
    board: BoardId,
) -> Option<(clawban_kit::markdown::LinkIndex, Vec<CanvasId>)> {
    let view = app.view()?;
    let pulls = super::pictures::pulls(&view, board, app.known_pulls());
    app.chats_mut().pictures.hear_pulls(pulls);
    let canvases = view.board(board)?.canvases.iter();
    let canvases = canvases.map(|canvas| canvas.id.clone()).collect();
    Some((links::index(&view, board), canvases))
}

impl AppState {
    /// What GitHub said about the pull requests of the board on show.
    pub fn known_pulls(&self) -> &[PrDetails] {
        self.agents().map_or(&[], |agents| &agents.pulls)
    }

    pub fn chats(&self) -> Option<&Chats> {
        self.screens.get()
    }

    pub fn chats_mut(&mut self) -> &mut Chats {
        if self.chats().is_none() {
            self.screens.insert(Chats::default());
        }
        self.screens.get_mut().expect("it was just put there")
    }

    /// A chat came on show: reads it from now on.
    pub fn open_chat_of(&mut self, subject: Subject, tx: &mut Tx) {
        let thread = subject.thread().clone();
        let board = subject.board;
        let around = surroundings(self, board);
        let chats = self.chats_mut();
        chats.trim(&thread);
        chats.shown = Some(subject.clone());
        let chat = chats.chat(&thread);
        chat.enter();
        if let Some((index, canvases)) = around {
            chat.relink(index, canvases);
        }
        self.find_skills(&subject, tx);
        self.find_models(&subject, tx);
        self.read_finish(&subject, tx);
        if self.place.is_demo() {
            if let Some(view) = self.view()
                && self.chats_mut().chat(&thread).wants_demo()
            {
                let read = demo::read(&view, &thread);
                self.hear_chat(&thread, read, tx);
            }
            return;
        }
        if let Some(handle) = self.handle.clone() {
            let pictures = &mut self.chats_mut().pictures;
            pictures.start(handle, super::source::home());
            pictures.look_again();
        }
        self.follow(subject.key, tx);
    }

    /// Reads a chat again that couldn't be read.
    pub fn retry_chat(&mut self, subject: &Subject, tx: &mut Tx) {
        self.chats_mut().chat(subject.thread()).status = Status::Loading;
        self.open_chat_of(subject.clone(), tx);
    }

    fn follow(&mut self, key: Key, tx: &mut Tx) {
        let Some(handle) = self.handle.clone() else {
            return;
        };
        if self.chats_mut().follower.is_none() {
            let library = self.library();
            match Follower::start(library, handle, Self::hear_chat) {
                Ok(follower) => self.chats_mut().follower = Some(follower),
                Err(why) => {
                    self.warn(format!("Can't start a thread: {why}"), tx);
                    return;
                }
            }
        }
        if let Some(follower) = &self.chats_mut().follower {
            follower.follow(key);
        }
    }

    /// What takes the user's keys out of a transcript.
    pub fn redactor(&self) -> Arc<Redactor> {
        let Some(engine) = self.engine() else {
            return Arc::default();
        };
        match engine.services() {
            Some(desk) => desk.tools.redactor.clone(),
            None => ThisMac::redactor_for(engine.ports().secrets.clone()),
        }
    }

    pub fn library(&mut self) -> Arc<dyn Library> {
        if let Some(library) = &self.chats_mut().library {
            return library.clone();
        }
        let library: Arc<dyn Library> =
            Arc::new(source::ThisMac::new(&self.place.root, self.redactor()));
        self.chats_mut().library = Some(library.clone());
        library
    }

    /// The chat went off show. Another may have come on before.
    pub fn close_chat_of(&mut self, thread: &ThreadId) {
        let chats = self.chats_mut();
        let is_shown = chats.shown.as_ref().is_some_and(|s| s.thread() == thread);
        if is_shown {
            chats.shown = None;
            if let Some(follower) = &chats.follower {
                follower.rest();
            }
        }
    }

    /// Something new was read of a chat.
    pub fn hear_chat(&mut self, thread: &ThreadId, read: Read, _: &mut Tx) {
        let chats = self.chats_mut();
        #[cfg(test)]
        {
            chats.heard += 1;
        }
        let shown = chats.shown.as_ref().filter(|s| s.thread() == thread);
        let who = shown.map_or("agent", |subject| subject.who.name());
        chats.chat(thread).heard(read, who);
    }

    /// The boards changed: names in the chat may lead elsewhere, and a finish may have come while the user looks at it.
    pub fn chats_changed(&mut self, _: &Change, tx: &mut Tx) {
        let Some(shown) = self.chats().and_then(|chats| chats.shown.clone()) else {
            return;
        };
        if let Some((index, canvases)) = surroundings(self, shown.board) {
            self.chats_mut()
                .chat(shown.thread())
                .relink(index, canvases);
        }
        self.read_finish(&shown, tx);
    }

    /// The agent finished, and the user is looking at its chat.
    fn read_finish(&mut self, subject: &Subject, tx: &mut Tx) {
        let Who::Agent(id) = subject.who else { return };
        let now = self.now();
        let is_unread = self.view().is_some_and(|view| {
            let agent = view.card(id).and_then(|card| card.agent.as_ref());
            agent.is_some_and(|agent| agent.has_unread_finish(now))
        });
        if is_unread {
            self.apply(clawban_engine::command::CardCommand::MarkFinishRead(id), tx);
        }
    }

    /// Reads which models a thread in T3 can use. They change when T3 is updated, so each chat that opens looks again.
    fn find_models(&mut self, subject: &Subject, tx: &mut Tx) {
        if subject.runtime != RuntimeKind::T3 {
            return;
        }
        if self.place.is_demo() || self.handle.is_none() {
            self.chats_mut().providers = Some(demo::providers().into());
            return;
        }
        let found = |app: &mut Self, providers: Vec<Provider>, _: &mut Tx| {
            app.chats_mut().providers = Some(providers.into());
        };
        self.in_background(super::source::providers, found, tx);
    }

    /// Looks for what a "/" offers where the chat's agent works.
    fn find_skills(&mut self, subject: &Subject, tx: &mut Tx) {
        let Some(view) = self.view() else { return };
        let Some(board) = view.board(subject.board) else {
            return;
        };
        let card = match subject.who {
            Who::Agent(id) => view.card(id),
            _ => None,
        };
        let place = (
            subject.runtime,
            subject::workspace(board, card, subject.runtime),
        );
        if self.place.is_demo() || self.handle.is_none() {
            let skills = demo::skills().into();
            self.chats_mut().skills = Some((place, skills));
            return;
        }
        let known = self.chats().and_then(|chats| chats.skills.as_ref());
        if known.is_some_and(|(of, _)| *of == place) {
            return;
        }
        let of = place.clone();
        let find = move || super::source::skills(of.0, of.1.as_deref());
        let found = move |app: &mut Self, skills: Vec<Skill>, _: &mut Tx| {
            app.chats_mut().skills = Some((place, skills.into()));
        };
        self.in_background(find, found, tx);
    }

    /// Sends what is typed in the chat of `subject`: after the turn that runs, or with `steer` into it.
    pub fn send_draft(&mut self, subject: &Subject, steer: bool, tx: &mut Tx) {
        let thread = subject.thread().clone();
        let seen = self.seen();
        let (Some(view), Some(gate)) = (self.view(), self.gate()) else {
            return;
        };
        let chat = self.chats_mut().chat(&thread);
        if !chat.can_send() {
            return;
        }
        let steer = steer && chat.facts.queue.active.is_some();
        let rides = note(&view, subject.board, &thread, seen);
        let (post, message) = chat.post();
        tx.scroll_to_bottom_instant(TRANSCRIPT);
        let to = subject.to.clone();
        let message = message + &rides.text;
        let subject = subject.clone();
        let send = move || {
            if !steer {
                return gate.send(&to, message);
            }
            let how = Push::Steer;
            gate.change(&thread, &ThreadAct::SendNow { message, how })
        };
        let sent = move |app: &mut Self, outcome, tx: &mut Tx| {
            app.sent(&subject, post, &outcome, &rides, tx);
        };
        self.in_background(send, sent, tx);
    }

    /// Stops the turn that runs. What is queued stays queued.
    pub fn stop_turn(&mut self, subject: &Subject, tx: &mut Tx) {
        let Some(gate) = self.gate() else { return };
        let (thread, on) = (subject.thread().clone(), subject.clone());
        let chat = self.chats_mut().chat(&thread);
        if std::mem::replace(&mut chat.is_stopping, true) {
            return;
        }
        let stop = move || gate.change(&thread, &ThreadAct::Stop);
        let stopped = move |app: &mut Self, outcome, tx: &mut Tx| {
            app.chats_mut().chat(on.thread()).is_stopping = false;
            let would = format!("Stop the {}'s turn", on.who.name());
            app.acted(&on, &outcome, would, "Couldn't stop the agent", tx);
        };
        self.in_background(stop, stopped, tx);
    }

    /// Sends a queued message now, or takes it back.
    pub fn act_on_queued(&mut self, subject: &Subject, act: ThreadAct, tx: &mut Tx) {
        let (run, would, failed) = match &act {
            ThreadAct::Push { run, how } => (
                run.clone(),
                "Send a queued message to the",
                match how {
                    Push::Steer => "Couldn't steer the message in",
                    Push::Interrupt => "Couldn't send the message now",
                },
            ),
            ThreadAct::CancelQueued(run) => (
                run.clone(),
                "Take back a message queued for the",
                "Couldn't remove the queued message",
            ),
            _ => return,
        };
        let Some(gate) = self.gate() else { return };
        let (thread, on) = (subject.thread().clone(), subject.clone());
        if !self.chats_mut().chat(&thread).pushing.insert(run.clone()) {
            return;
        }
        let would = format!("{would} {}", on.who.name());
        let push = move || gate.change(&thread, &act);
        let pushed = move |app: &mut Self, outcome, tx: &mut Tx| {
            app.chats_mut().chat(on.thread()).pushing.remove(&run);
            app.acted(&on, &outcome, would, failed, tx);
        };
        self.in_background(push, pushed, tx);
    }

    /// Tells how an act on a thread went, when that isn't seen in the chat by itself.
    pub fn acted(
        &mut self,
        on: &Subject,
        outcome: &Outcome,
        would: String,
        failed: &str,
        tx: &mut Tx,
    ) {
        match outcome {
            Outcome::Sent => {
                if let Some(follower) = &self.chats_mut().follower {
                    follower.look();
                }
            }
            Outcome::NotSent => self.show_toast(DryRunNotice::new(would).toast(), tx),
            Outcome::Failed(why) => self.chat_failed(on, &format!("{failed}: {why}"), tx),
        }
    }

    pub(super) fn sent(
        &mut self,
        on: &Subject,
        post: u64,
        outcome: &Outcome,
        rides: &Note,
        tx: &mut Tx,
    ) {
        let who = on.who.name();
        let chat = self.chats_mut().chat(on.thread());
        match outcome {
            Outcome::Sent => {
                chat.settle_post(post, Fate::Sent);
                if let Some(follower) = &self.chats_mut().follower {
                    follower.look();
                }
                let marks = [
                    (&rides.first_told, InboxMark::Digested(Digest::First)),
                    (&rides.spoke_about, InboxMark::UserSpoke),
                ];
                for (items, what) in marks {
                    if !items.is_empty() {
                        let mark = InboxCommand::Mark {
                            board: on.board,
                            items: items.clone(),
                            what,
                        };
                        self.apply(mark, tx);
                    }
                }
            }
            Outcome::NotSent => {
                let notice = message_notice(who);
                chat.settle_post(post, Fate::NotSent(notice));
            }
            Outcome::Failed(why) => {
                chat.take_back(post);
                self.chat_failed(on, why, tx);
            }
        }
    }

    /// A send, or reading the chat, went wrong. What the user can do about it stands over the message box; what just
    /// failed once is a toast.
    fn chat_failed(&mut self, on: &Subject, why: &str, tx: &mut Tx) {
        let can_start = self.view().is_some_and(|view| {
            let board = view.board(on.board);
            board.is_some_and(|board| board.t3.is_some() || board.rex.is_some())
        });
        let chat = self.chats_mut().chat(on.thread());
        let notice = notice(why, on.who.role(), chat.can_send(), can_start);
        if notice.problem == Problem::Other {
            let toast = Toast::new(ToastTone::Error, notice.title.clone())
                .detail(notice.detail.clone())
                .raw_detail(why)
                .dedup(format!("chat-error:{}", on.thread()));
            self.show_toast(toast, tx);
        } else {
            chat.notice = Some(notice);
        }
    }

    /// Answers the request a chat's agent waits for.
    pub fn answer_request(&mut self, on: &Subject, reply: &FormReply, tx: &mut Tx) {
        let gate = self.gate();
        let chat = self.chats_mut().chat(on.thread());
        let Some(request) = chat.facts.request.clone() else {
            return;
        };
        let (Some(gate), Some(answer)) = (gate, response(&request, reply.clone())) else {
            return;
        };
        let (thread, id, on) = (on.thread().clone(), request.id.clone(), on.clone());
        let send = move || gate.answer(&thread, &request, &answer);
        let sent = move |app: &mut Self, outcome: Outcome, tx: &mut Tx| {
            let chat = app.chats_mut().chat(on.thread());
            let is_same = chat.form.as_ref().is_some_and(|(of, _)| *of == id);
            // A failure stands in the form itself, with what was filled in.
            let said = match &outcome {
                Outcome::Failed(why) => Err(why.clone()),
                Outcome::Sent | Outcome::NotSent => Ok(()),
            };
            if let Some((_, form)) = chat.form.as_mut().filter(|_| is_same) {
                form.finish(said);
            }
            if outcome == Outcome::Sent {
                chat.request_answered(id);
            }
            if !matches!(outcome, Outcome::Failed(_)) {
                let would = format!("Answer the {}'s request", on.who.name());
                app.acted(&on, &outcome, would, "", tx);
            }
        };
        self.in_background(send, sent, tx);
    }

    /// Adds files to the message being written.
    pub fn attach_to_chat(&mut self, thread: &ThreadId, files: Vec<PathBuf>, tx: &mut Tx) {
        let folder = self.attachments_folder();
        let copy = move || {
            let copies = files.iter().map(|file| copied(file, &folder));
            copies.filter_map(Result::ok).collect()
        };
        self.attach(thread, copy, tx);
    }

    fn attach(
        &mut self,
        thread: &ThreadId,
        copy: impl FnOnce() -> Vec<PathBuf> + Send + 'static,
        tx: &mut Tx,
    ) {
        let thread = thread.clone();
        let add = move |app: &mut Self, files: Vec<PathBuf>, tx: &mut Tx| {
            let chat = app.chats_mut().chat(&thread);
            chat.attachments
                .extend(files.iter().map(|file| attachment(file)));
            chat.files.extend(files);
            tx.focus(FIELD, false);
        };
        self.in_background(copy, add, tx);
    }

    /// A paste into the message box; `true` when it held files or a picture rather than text.
    pub fn paste_files(
        &mut self,
        thread: &ThreadId,
        content: &ClipboardContent,
        tx: &mut Tx,
    ) -> bool {
        if !content.files().is_empty() {
            self.attach_to_chat(thread, content.files().to_vec(), tx);
            return true;
        }
        // A copied cell or web page brings a picture of itself along with its text.
        let image = content.image().filter(|_| content.text().is_empty());
        let Some(image) = image else {
            return false;
        };
        let (folder, png) = (self.attachments_folder(), image.png().to_vec());
        let save = move || pasted(&png, &folder).into_iter().collect();
        self.attach(thread, save, tx);
        true
    }

    pub fn pick_files(&mut self, thread: &ThreadId, tx: &mut Tx) {
        let thread = thread.clone();
        let options = FileDialogOptions {
            title: "Attach files".to_owned(),
            confirm_label: Some("Attach".to_owned()),
            ..FileDialogOptions::default()
        };
        tx.open_files(options, move |app: &mut Self, picked, tx| match picked {
            Ok(Some(files)) => app.attach_to_chat(&thread, files, tx),
            Ok(None) => {}
            Err(why) => app.warn(why.to_string(), tx),
        });
    }

    /// Takes a file back off the message. The copy goes too.
    pub fn remove_file(&mut self, thread: &ThreadId, at: usize, tx: &mut Tx) {
        let chat = self.chats_mut().chat(thread);
        if at < chat.files.len() {
            let file = chat.files.remove(at);
            chat.attachments.remove(at);
            // Each copy has a folder of its own.
            let gone = move || {
                let _ = std::fs::remove_file(&file);
                let _ = file.parent().map(std::fs::remove_dir);
            };
            self.in_background(gone, |_, (), _| {}, tx);
        }
    }
}
