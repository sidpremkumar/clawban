//! The conversations the app has open: one [`Chat`] for each thread, the thread that reads the one on show, and what the
//! user does in it.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use clawban_domain::agent_runtime::RuntimeKind;
use clawban_domain::ids::{BoardId, CanvasId, ThreadId};
use clawban_domain::pr::PrDetails;
use clawban_engine::command::{Digest, InboxCommand, InboxMark};
use clawban_engine::engine::Engine;
use clawban_engine::events::Change;
use clawban_engine::outbound::{Asker, ThreadAct};
use clawban_engine::ports::Lookups;
use clawban_engine::query::View;
use clawban_engine::services::Desk;
use clawban_integrations::t3::db::queue::Push;
use clawban_integrations::t3::models::Provider;
use clawban_integrations::t3::skills::Skill;
use clawban_kit::chat::{ChatActions, ChatState, FormReply};
use clawban_kit::markdown::Media;
use clawban_kit::ui::{DryRunNotice, Toast, ToastTone};
use rune::{ClipboardContent, FileDialogOptions, Tx};

use super::chat::{Chat, Fate, Status, attachment};
use super::note::{Note, note};
use super::picker::ThreadPicker;
use super::pictures::{Looked, Pictures};
use super::pressure::Pressure;
use super::pull_card::PullCard;
use super::recovery::{Problem, notice};
use super::source::{Follower, Key, Read};
use super::starts::{Reopen, Starts};
use super::subject::{self, Subject, Who};
use super::{conversation, demo, links, mentions};
use crate::screens::bridge::act::Sent;
use crate::screens::bridge::requests::response;
use crate::screens::quick_task::files::{copied, pasted};
use crate::shell::state::AppState;

/// How many chats keep what was read of them, beside the one on show.
const KEPT: usize = 24;

/// The transcript's scroll viewport.
pub const TRANSCRIPT: &str = "transcript";
/// The message box's text field.
pub const FIELD: &str = "composer";

/// What one chat is drawn in: two on show each have a [`FIELD`].
pub fn region(thread: &ThreadId) -> String {
    format!("chat-{thread}")
}

/// Its own [`TRANSCRIPT`], in the same way. Two chats may have an item of the same name too: see [`row`].
pub fn viewport(thread: &ThreadId) -> String {
    format!("transcript-{thread}/{TRANSCRIPT}")
}

/// The key of one item of its transcript. The item's own name doesn't do: a kept row is found by its key alone.
pub fn item_key(thread: &ThreadId, item: &str) -> String {
    format!("chat-{thread}-{item}")
}

/// One item of its transcript.
pub fn row(thread: &ThreadId, item: &str) -> String {
    format!("{}/{}", viewport(thread), item_key(thread, item))
}

pub struct Chats {
    chats: HashMap<ThreadId, Chat>,
    /// The last one on show at the end.
    recent: Vec<ThreadId>,
    /// The one on show; with two, the one that came last.
    pub shown: Option<Subject>,
    /// All on show, and what reads each. PR Review's stands beside the captain's.
    open: Vec<(Subject, Option<Follower>)>,
    /// What is unfolded and what was copied, in any chat.
    pub state: ChatState,
    pub actions: Rc<ChatActions<AppState>>,
    /// The same in a review board's chats, whose links lead to the pull request first.
    review_actions: Rc<ChatActions<AppState>>,
    pub pictures: Pictures,
    /// What a "/" offers, by where it was looked for.
    pub skills: Option<(SkillsOf, Rc<[Skill]>)>,
    /// What the list over the box shows. Only the box that is typed in has one.
    pub found: mentions::Found,
    /// The models T3 has, once they were read.
    providers: Option<Rc<[Provider]>>,
    pub starts: Starts,
    pub pressure: Pressure,
    /// The card over a pull request's link.
    pub pull_card: PullCard,
    /// How the review boards' chats start again. PR Review says so when it opens.
    pub reopen: Option<Reopen>,
    /// The list of threads to make the captain, while it is up.
    pub picker: Option<ThreadPicker>,
    /// How many times a transcript was given something new, for the tests of a quiet one.
    #[cfg(test)]
    pub heard: usize,
    /// How many rows of a transcript were built.
    #[cfg(test)]
    pub built: std::cell::Cell<usize>,
}

/// The notice on a message that wasn't sent.
pub fn message_notice(who: &str) -> DryRunNotice {
    DryRunNotice::new(format!("Send a message to the {who}"))
}

type SkillsOf = (RuntimeKind, Option<PathBuf>);

fn state_of(app: &mut AppState) -> &mut ChatState {
    &mut app.chats_mut().state
}

impl Default for Chats {
    fn default() -> Self {
        let actions = ChatActions::new(state_of, |app: &mut AppState, url, tx| {
            app.open_chat_link(url, tx);
        })
        .on_link_hover(AppState::point_at_link);
        let review_actions = ChatActions::new(state_of, |app: &mut AppState, url, tx| {
            app.open_review_link(url, tx);
        })
        .on_link_hover(AppState::point_at_link);
        Self {
            chats: HashMap::new(),
            recent: Vec::new(),
            shown: None,
            open: Vec::new(),
            state: ChatState::default(),
            actions: Rc::new(
                actions
                    .on_media(AppState::open_chat_media)
                    .on_media_seen(AppState::see_chat_media),
            ),
            review_actions: Rc::new(
                review_actions
                    .on_media(AppState::open_chat_media)
                    .on_media_seen(AppState::see_chat_media),
            ),
            pictures: Pictures::default(),
            skills: None,
            found: mentions::Found::default(),
            providers: None,
            starts: Starts::default(),
            pressure: Pressure::default(),
            pull_card: PullCard::default(),
            reopen: None,
            picker: None,
            #[cfg(test)]
            heard: 0,
            #[cfg(test)]
            built: std::cell::Cell::default(),
        }
    }
}

impl Chats {
    /// Whether a message waits in any of them, on show or not. One that is known to be to someone who isn't there any more
    /// doesn't count, as nobody can go back to it.
    pub fn has_draft(&self, view: &View) -> bool {
        // A new session has the seat a little before it is handed the message.
        let is_replaced = |of: &(BoardId, Who)| {
            let swap = self.pressure.swaps.get(of);
            self.starts.is_starting(of.0, &of.1) || swap.is_some_and(|swap| swap.is_running)
        };
        self.chats.iter().any(|(thread, chat)| {
            let is_there = |of| is_replaced(of) || subject::is_thread_of(view, of, thread);
            chat.can_send() && chat.of.as_ref().is_none_or(is_there)
        })
    }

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
        let of = from.of.clone();
        from.draft.set("");
        let to = self.chat(new);
        if !to.can_send() {
            to.draft.set(&text);
            (to.files, to.attachments) = (files, attachments);
            to.of = to.of.take().or(of);
        }
    }

    #[cfg(test)]
    pub fn is_open(&self, thread: &ThreadId) -> bool {
        self.on_show(thread).is_some()
    }

    #[cfg(test)]
    pub fn read_by(&mut self, thread: &ThreadId, follower: Follower) {
        let mut open = self.open.iter_mut();
        open.find(|(on, _)| on.thread() == thread).unwrap().1 = Some(follower);
    }

    fn on_show(&self, thread: &ThreadId) -> Option<&(Subject, Option<Follower>)> {
        self.open.iter().find(|(on, _)| on.thread() == thread)
    }

    /// Whether it is the first of the chats on show.
    pub fn is_first(&self, thread: &ThreadId) -> bool {
        let first = self.open.first();
        first.is_some_and(|(on, _)| on.thread() == thread)
    }

    /// Something was sent to a chat's agent: looks now what it says.
    fn look(&self, thread: &ThreadId) {
        if let Some((_, Some(follower))) = self.on_show(thread) {
            follower.look();
        }
    }

    /// Whether the window can be seen: what reads the chats rests while it can't.
    pub fn show(&self, is_visible: bool) {
        for follower in self
            .open
            .iter()
            .filter_map(|(_, follower)| follower.as_ref())
        {
            follower.show(is_visible);
        }
    }

    pub fn actions_in(&self, who: &Who) -> &ChatActions<AppState> {
        if who.is_review() {
            &self.review_actions
        } else {
            &self.actions
        }
    }

    pub fn hear_picture(&mut self, location: String, looked: Looked) {
        self.pictures.hear(location, looked);
    }

    pub fn providers(&self) -> &[Provider] {
        self.providers.as_deref().unwrap_or_default()
    }

    pub fn skills(&self) -> &[Skill] {
        self.skills.as_ref().map_or(&[], |(_, skills)| skills)
    }

    /// Lets go of the chats that weren't on show for the longest, and says which. One with something typed stays.
    pub(super) fn trim(&mut self, thread: &ThreadId) -> Vec<ThreadId> {
        let mut forgotten = Vec::new();
        self.recent.retain(|id| id != thread);
        self.recent.push(thread.clone());
        while self.recent.len() > KEPT {
            let gone = self.recent.iter().position(|id| self.on_show(id).is_none());
            let Some(gone) = gone else { break };
            let old = self.recent.remove(gone);
            self.pictures.forget(&old);
            if self.chats.get(&old).is_some_and(|chat| !chat.can_send()) {
                self.chats.remove(&old);
            }
            forgotten.push(old);
        }
        forgotten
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
    let index = links::index(&view, board, &app.settings().linear.team_keys);
    Some((index, canvases))
}

impl AppState {
    /// A picture or a video of a chat came on screen.
    fn see_chat_media(&mut self, media: &Media, tx: &mut Tx) {
        self.chats_mut().pictures.see(media);
        tx.live_only();
    }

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

    /// What was drawn in chats goes with them.
    fn forget_pages(&mut self, chats: &[ThreadId]) {
        if chats.is_empty() || self.canvases().is_none() {
            return;
        }
        let view = self.view();
        let boards = view.iter().flat_map(|view| &view.workspace().boards);
        let items: HashSet<_> = boards
            .flat_map(|board| &board.inbox)
            .map(|item| item.id.clone())
            .collect();
        for chat in chats {
            self.canvases_mut()
                .forget_chat(chat, |item| items.contains(item));
        }
    }

    /// A chat came on show: reads it from now on.
    pub fn open_chat_of(&mut self, subject: Subject, tx: &mut Tx) {
        let thread = subject.thread().clone();
        let board = subject.board;
        let around = surroundings(self, board);
        let forgotten = self.chats_mut().trim(&thread);
        self.forget_pages(&forgotten);
        let chats = self.chats_mut();
        let at = chats.open.iter().position(|(on, _)| on.thread() == &thread);
        let follower = at.and_then(|at| chats.open.remove(at).1);
        chats.open.push((subject.clone(), follower));
        chats.shown = Some(subject.clone());
        let chat = chats.chat(&thread);
        chat.of = Some((board, subject.who.clone()));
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
        if let (Some(handle), Some(care)) = (self.handle.clone(), self.engine().map(Engine::care)) {
            let pictures = &mut self.chats_mut().pictures;
            pictures.start(handle, super::source::home(), &care);
            pictures.look_again(&thread);
        }
        self.follow(subject.key, tx);
    }

    /// Reads a chat again that couldn't be read.
    pub fn retry_chat(&mut self, subject: &Subject, tx: &mut Tx) {
        self.chats_mut().chat(subject.thread()).status = Status::Loading;
        self.open_chat_of(subject.clone(), tx);
    }

    pub(super) fn follow(&mut self, key: Key, tx: &mut Tx) {
        let Some(handle) = self.handle.clone() else {
            return;
        };
        let reads = self.lookups().zip(self.engine().map(Engine::care));
        let is_visible = self.is_visible;
        let open = &mut self.chats_mut().open;
        let Some((_, follower)) = open.iter_mut().find(|(on, _)| on.key == key) else {
            return;
        };
        if follower.is_none() {
            let Some((lookups, care)) = reads else {
                return;
            };
            match Follower::start(Arc::new(lookups), handle, Self::hear_chat, &care) {
                Ok(started) => {
                    started.show(is_visible);
                    *follower = Some(started);
                }
                Err(why) => {
                    self.warn(format!("Can't start a thread: {why}"), tx);
                    return;
                }
            }
        }
        if let Some(follower) = follower {
            follower.follow(key);
        }
    }

    /// What reads T3 Code, Rex and the user's repos. Only off the UI thread.
    pub fn lookups(&self) -> Option<Arc<dyn Lookups>> {
        Some(self.engine()?.ports().lookups.clone())
    }

    /// The chat went off show. Another may have come on before.
    pub fn close_chat_of(&mut self, thread: &ThreadId) {
        let chats = self.chats_mut();
        // What read it ends with it.
        chats.open.retain(|(on, _)| on.thread() != thread);
        chats.shown = chats.open.last().map(|(on, _)| on.clone());
        // The link its card hangs from may have been in this one.
        chats.pull_card = PullCard::default();
    }

    /// Something new was read of a chat.
    pub fn hear_chat(&mut self, thread: &ThreadId, read: Read, _: &mut Tx) {
        let chats = self.chats_mut();
        #[cfg(test)]
        {
            chats.heard += 1;
        }
        let shown = chats.on_show(thread);
        let who = shown.map_or("agent", |(on, _)| on.who.name());
        chats.chat(thread).heard(read, who);
    }

    /// Tells a chat what its board has now.
    pub fn relink_chat(&mut self, subject: &Subject) {
        if let Some((index, canvases)) = surroundings(self, subject.board) {
            let chat = self.chats_mut().chat(subject.thread());
            chat.relink(index, canvases);
        }
    }

    /// The boards changed: names in the chat may lead elsewhere, and a finish may have come while the user looks at it.
    pub fn chats_changed(&mut self, _: &Change, tx: &mut Tx) {
        let open = self.chats().map(|chats| &chats.open[..]);
        let open = open.unwrap_or_default().iter().map(|(on, _)| on.clone());
        for shown in open.collect::<Vec<_>>() {
            self.relink_chat(&shown);
            self.read_finish(&shown, tx);
        }
        self.digest_changed(tx);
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
        let Some(lookups) = self.lookups() else {
            return;
        };
        let found = |app: &mut Self, providers: Vec<Provider>, _: &mut Tx| {
            app.chats_mut().providers = Some(providers.into());
        };
        self.in_background(move || lookups.t3_models(), found, tx);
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
        let known = self.chats().and_then(|chats| chats.skills.as_ref());
        if known.is_some_and(|(of, _)| *of == place) {
            return;
        }
        let Some(lookups) = self.lookups() else {
            return;
        };
        let of = place.clone();
        let find = move || lookups.skills(of.0, of.1.as_deref());
        let found = move |app: &mut Self, skills: Vec<Skill>, _: &mut Tx| {
            app.chats_mut().skills = Some((place, skills.into()));
        };
        self.in_background(find, found, tx);
    }

    /// Sends what is typed in the chat of `subject`: after the turn that runs, or with `steer` into it.
    pub fn send_draft(&mut self, subject: &Subject, steer: bool, tx: &mut Tx) {
        let thread = subject.thread().clone();
        let seen = self.seen();
        let Some(view) = self.view() else { return };
        let chat = self.chats_mut().chat(&thread);
        if !chat.can_send() {
            return;
        }
        let steer = steer && chat.facts.queue.active.is_some();
        let rides = note(&view, subject.board, &thread, seen);
        let (post, message) = chat.post();
        tx.scroll_to_bottom_instant(viewport(&thread));
        let to = subject.to.clone();
        let message = message + &rides.text;
        let subject = subject.clone();
        let send = move |desk: &Desk| {
            let out = &desk.tools.out;
            if !steer {
                return to.send(out, message).map_err(|why| why.to_string());
            }
            let act = ThreadAct::SendNow {
                message,
                how: Push::Steer,
            };
            out.change_thread(&thread, &act, Asker::User)
                .map_err(|why| why.to_string())
        };
        let sent = move |app: &mut Self, outcome, tx: &mut Tx| {
            app.sent(&subject, post, &outcome, &rides, tx);
        };
        self.reach_outside(send, sent, tx);
    }

    /// Stops the turn that runs. What is queued stays queued.
    pub fn stop_turn(&mut self, subject: &Subject, tx: &mut Tx) {
        let (thread, on) = (subject.thread().clone(), subject.clone());
        let chat = self.chats_mut().chat(&thread);
        if std::mem::replace(&mut chat.is_stopping, true) {
            return;
        }
        let stop = move |desk: &Desk| {
            desk.tools
                .out
                .change_thread(&thread, &ThreadAct::Stop, Asker::User)
        };
        let stopped = move |app: &mut Self, outcome, tx: &mut Tx| {
            app.chats_mut().chat(on.thread()).is_stopping = false;
            let would = format!("Stop the {}'s turn", on.who.name());
            app.acted(&on, &outcome, would, "Couldn't stop the agent", tx);
        };
        self.reach_outside(stop, stopped, tx);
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
        let (thread, on) = (subject.thread().clone(), subject.clone());
        if !self.chats_mut().chat(&thread).pushing.insert(run.clone()) {
            return;
        }
        let would = format!("{would} {}", on.who.name());
        let push = move |desk: &Desk| desk.tools.out.change_thread(&thread, &act, Asker::User);
        let pushed = move |app: &mut Self, outcome, tx: &mut Tx| {
            app.chats_mut().chat(on.thread()).pushing.remove(&run);
            app.acted(&on, &outcome, would, failed, tx);
        };
        self.reach_outside(push, pushed, tx);
    }

    /// Tells how an act on a thread went, when that isn't seen in the chat by itself.
    pub fn acted(
        &mut self,
        on: &Subject,
        outcome: &Sent<()>,
        would: String,
        failed: &str,
        tx: &mut Tx,
    ) {
        match outcome {
            Sent::Done(()) => self.chats_mut().look(on.thread()),
            Sent::DryRun => self.say_withheld(would, tx),
            Sent::Failed(why) => self.chat_failed(on, &format!("{failed}: {why}"), tx),
        }
    }

    pub(super) fn sent(
        &mut self,
        on: &Subject,
        post: u64,
        outcome: &Sent<()>,
        rides: &Note,
        tx: &mut Tx,
    ) {
        let who = on.who.name();
        let chat = self.chats_mut().chat(on.thread());
        match outcome {
            Sent::Done(()) => {
                chat.settle_post(post, Fate::Sent);
                self.chats_mut().look(on.thread());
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
            Sent::DryRun => {
                let notice = message_notice(who);
                chat.settle_post(post, Fate::NotSent(notice));
            }
            Sent::Failed(why) => {
                chat.take_back(post);
                self.chat_failed(on, why, tx);
            }
        }
    }

    /// A send, or reading the chat, went wrong. What the user can do about it stands over the message box; what just
    /// failed once is a toast.
    fn chat_failed(&mut self, on: &Subject, why: &str, tx: &mut Tx) {
        let can_reopen = self.chats_mut().reopen.is_some();
        let can_start = self.view().is_some_and(|view| {
            view.board(on.board).is_some_and(|board| match on.who {
                // These run in T3 only.
                Who::PrChat(_) | Who::ReviewBuddy(_) => can_reopen && board.t3.is_some(),
                _ => conversation::has_workspace(board),
            })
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
        let chat = self.chats_mut().chat(on.thread());
        let Some(request) = chat.facts.request.clone() else {
            return;
        };
        let Some(answer) = response(&request, reply.clone()) else {
            return;
        };
        let (thread, id, on) = (on.thread().clone(), request.id.clone(), on.clone());
        let send = move |desk: &Desk| desk.tools.out.answer(&thread, &request, &answer);
        let sent = move |app: &mut Self, outcome: Sent<()>, tx: &mut Tx| {
            let chat = app.chats_mut().chat(on.thread());
            let is_same = chat.form.as_ref().is_some_and(|(of, _)| *of == id);
            // A failure stands in the form itself, with what was filled in.
            let said = match &outcome {
                Sent::Failed(why) => Err(why.clone()),
                Sent::Done(()) | Sent::DryRun => Ok(()),
            };
            if let Some((_, form)) = chat.form.as_mut().filter(|_| is_same) {
                form.finish(said);
            }
            if outcome == Sent::Done(()) {
                chat.request_answered(id);
            }
            if !matches!(outcome, Sent::Failed(_)) {
                let would = format!("Answer the {}'s request", on.who.name());
                app.acted(&on, &outcome, would, "", tx);
            }
        };
        self.reach_outside(send, sent, tx);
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
            tx.focus_in(region(&thread), FIELD, false);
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
