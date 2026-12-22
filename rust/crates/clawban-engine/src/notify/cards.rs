//! What happened to an agent: who hears of it, and in which words.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Mutex, MutexGuard, PoisonError};

use clawban_domain::agent_runtime::RuntimeKind;
use clawban_domain::card::Card;
use clawban_domain::card::agent::CardAgent;
use clawban_domain::chat::fence::Fence;
use clawban_domain::coordinator::report::{
    self, ASKER_HAS_THE_REPLY, AgentWatch, CardEvent, ReadyAnnouncements,
};
use clawban_domain::ids::{CardId, ThreadId, TranscriptItemId};
use clawban_domain::inbox::messages::answered_elsewhere_hint;
use clawban_domain::pr::watch::PrWatchSnapshot;
use clawban_domain::time::Timestamp;
use clawban_integrations::t3::db::failures::suggested_fix;

use super::watches::key as watch_key;
use super::{Tools, on_board, watches};
use crate::command::{InboxCommand, InboxMark};
use crate::monitor::Progress;
use crate::outbox::{Line, MailState};
use crate::ports::Target;
use crate::query::View;

/// What was said to somebody, or couldn't be. None of it is saved: after a launch it starts over.
#[derive(Default)]
pub(super) struct Desk {
    pub agents: AgentWatch,
    pub ready: ReadyAnnouncements,
    /// Since when a pull request is ready for review, until that is told.
    pub ready_since: BTreeMap<String, Timestamp>,
    /// When GitHub last said something new about a pull request.
    pub changed_at: HashMap<String, Timestamp>,
    /// Pull requests that were on cards at the launch: how they stood then is no news.
    pub at_launch: HashSet<String>,
    /// When the user last answered an agent's question.
    pub answered_at: HashMap<ThreadId, Timestamp>,
    /// The last message of the user's in each thread.
    pub said: HashMap<ThreadId, TranscriptItemId>,
    pub watched: HashMap<WatchKey, WatchNote>,
}

/// Who watches which pull request.
pub(super) type WatchKey = (ThreadId, String);

/// Why nothing is told about a watched pull request right now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum WatchNote {
    /// Its card is hands-off, which `moves.log` has a line about.
    HandsOff,
    FailedAt(Timestamp),
    /// It would have been told that it is so.
    Withheld(PrWatchSnapshot),
}

/// Tells coordinators and the user about agents and pull requests.
pub struct Herald {
    pub(super) tools: Tools,
    desk: Mutex<Desk>,
}

impl Herald {
    pub fn new(tools: Tools) -> Self {
        let view = tools.engine.view();
        let agents = view.cards_with_agents().filter_map(|c| c.agent.as_ref());
        let pulls = agents.flat_map(|agent| &agent.pull_requests);
        let desk = Desk {
            at_launch: pulls.map(|pull| pull.url.clone()).collect(),
            ..Desk::default()
        };
        Self {
            tools,
            desk: Mutex::new(desk),
        }
    }

    /// Never call the engine while holding it: [`Self::observe`] is called from within a change.
    pub(super) fn desk(&self) -> MutexGuard<'_, Desk> {
        self.desk.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Takes a look at a card's agent and says what is news. Every look counts, one that found nothing new too: the
    /// first after a launch is what later ones are compared with.
    pub(crate) fn observe(&self, card: CardId, agent: &CardAgent) -> Vec<CardEvent> {
        self.desk().agents.observe(card, agent)
    }

    /// Clawban started the agent itself, so how it is now is no news.
    pub(crate) fn began(&self, card: CardId, agent: &CardAgent) {
        self.desk().agents.set_baseline(card, agent.clone());
    }

    /// Marks what others wrote in one message.
    pub(crate) fn fence(&self) -> Fence {
        self.tools.fence()
    }

    pub(crate) fn forget(&self, card: CardId) {
        self.desk().agents.forget(card);
    }

    /// Lets go of what is known of cards, threads and pull requests that are gone.
    pub(crate) fn tidy(&self) {
        // What is known now, and only then the boards: what is learned meanwhile may be of something newer than they are.
        let (cards, threads, pulls, watched) = {
            let desk = self.desk();
            let cards: HashSet<_> = desk.agents.cards().collect();
            let threads = desk.answered_at.keys().chain(desk.said.keys());
            let threads: HashSet<_> = threads.cloned().collect();
            let pulls = desk.ready_since.keys().chain(desk.changed_at.keys());
            let pulls = pulls.map(String::as_str).chain(desk.ready.told());
            let pulls: HashSet<_> = pulls.map(str::to_owned).collect();
            let watched: Vec<_> = desk.watched.keys().cloned().collect();
            (cards, threads, pulls, watched)
        };
        let view = self.tools.engine.view();
        let boards = view.workspace().boards.iter();
        let watches: HashSet<_> = boards.flat_map(|b| &b.watched_prs).map(watch_key).collect();
        let watched_urls: HashSet<_> = watches.iter().map(|(_, url)| url.as_str()).collect();

        let mut desk = self.desk();
        for card in cards.into_iter().filter(|id| view.card(*id).is_none()) {
            desk.agents.forget(card);
        }
        for thread in threads {
            if view.card_with_thread(&thread).is_none() {
                desk.answered_at.remove(&thread);
                desk.said.remove(&thread);
            }
        }
        for url in pulls {
            if view.cards_with_pr(&url).next().is_none() && !watched_urls.contains(url.as_str()) {
                desk.ready_since.remove(&url);
                desk.changed_at.remove(&url);
                desk.ready.forget(&url);
            }
        }
        for key in watched.iter().filter(|key| !watches.contains(*key)) {
            desk.watched.remove(key);
        }
    }

    /// The failure of a run, in the runtime's words and with what to do about it.
    pub(crate) fn failure(agent: &CardAgent) -> CardEvent {
        let generic = clawban_domain::card::needs_you::GENERIC_FAILURE;
        let message = agent.failure.clone().unwrap_or_else(|| generic.to_owned());
        CardEvent::Failed {
            fix: suggested_fix(Some(&message), agent.branch.as_deref()),
            message,
        }
    }

    /// Tells what came of a look.
    pub(crate) fn agent_changed(&self, progress: &Progress) {
        let Progress { card, events, .. } = progress;
        let Some(agent) = progress.new.as_ref().filter(|_| !events.is_empty()) else {
            return;
        };
        self.tell_user(*card, agent, events);
        let is_answer = |event: &CardEvent| matches!(event, CardEvent::Answered(_));
        let was_answered = events.iter().any(is_answer);
        let reply = was_answered.then(|| self.answer(agent)).flatten();

        // Whoever hears of it can't be replaced as long as the mail is held.
        let mut mail = self.tools.mail.lock();
        let view = self.tools.engine.view();
        let now = self.tools.engine.now();
        let told = on_board(&view, *card, now, |card, on| {
            let mut card = card.clone();
            card.agent = Some(agent.clone());
            let hears = report::events_thread(&card, on)?.clone();
            let talks = report::talker_thread(&card, on).cloned();
            Some((card, hears, talks))
        });
        match told.flatten() {
            Some((card, hears, talks)) => {
                let hears = Hearing {
                    hears,
                    talks,
                    reply,
                };
                self.report(&mut mail, &view, &card, events, hears);
            }
            // Nobody hears of this card, but the answer can still settle what the Inbox asks about it.
            None if was_answered => {
                drop(mail);
                let via = match agent.effective_runtime() {
                    RuntimeKind::T3 => "T3",
                    RuntimeKind::Rex => "Rex",
                };
                self.user_wrote(*card, "(answered the agent's question)", via);
            }
            None => {}
        }
    }

    fn tell_user(&self, card: CardId, agent: &CardAgent, events: &[CardEvent]) {
        let view = self.tools.engine.view();
        let Some(card) = view.card(card) else { return };
        for notice in report::user_notices(events, agent) {
            let body = match notice.body {
                Some(body) => format!("{} — {body}", card.label()),
                None => card.label(),
            };
            let id = format!("input-{}", card.id);
            let target = Target::Card(card.id);
            self.tools.notify(id, &notice.title, &body, target);
        }
    }

    /// What the user answered, when T3 can tell.
    fn answer(&self, agent: &CardAgent) -> Option<String> {
        let thread = &agent.thread_id;
        self.desk()
            .answered_at
            .insert(thread.clone(), self.tools.engine.now());
        if agent.effective_runtime() != RuntimeKind::T3 {
            return None;
        }
        let eyes = &self.tools.eyes;
        let mut said = eyes.user_messages(std::slice::from_ref(thread));
        said.remove(thread).map(|message| message.text)
    }

    fn report(
        &self,
        mail: &mut MailState,
        view: &View,
        card: &Card,
        events: &[CardEvent],
        to: Hearing,
    ) {
        let Some(agent) = &card.agent else { return };
        let (now, fence) = (self.tools.engine.now(), self.tools.fence());
        let runtime = agent.effective_runtime();
        let hears = &to.hears;
        let ends_wait = events.iter().any(CardEvent::ends_wait_for_reply);
        let asker = ends_wait
            .then(|| mail.replies.take(&agent.thread_id, hears, now))
            .flatten();
        for event in events {
            match event {
                CardEvent::Answered(_) => {
                    let event = CardEvent::Answered(to.reply.clone());
                    let words = report::describe(&event, runtime, None);
                    let text = words + &self.open_asks(view, card);
                    let line = Line::about(card.id, report::line(card, &text));
                    mail.outbox.queue(hears, line);
                    continue;
                }
                CardEvent::PrMerged(pull) if watches(view, hears, &pull.url) => continue,
                // The question goes to whoever talks with the user, who passes the answer on.
                CardEvent::NeedsInput { .. } => {
                    if let Some(talks) = to.talks.as_ref().filter(|talks| *talks != hears) {
                        let line = report::event_line(card, event, Some(&fence));
                        mail.outbox.queue(talks, Line::about(card.id, line));
                        continue;
                    }
                }
                _ => {}
            }
            let mut words = report::describe(event, runtime, Some(&fence));
            let reply = report::reply_for_asker(event, Some(&fence));
            if let Some((asker, reply)) = asker.as_ref().zip(reply) {
                let line = Line::about(card.id, report::line(card, &reply));
                mail.outbox.queue(asker, line);
                if matches!(event, CardEvent::Completed { .. }) {
                    words += ASKER_HAS_THE_REPLY;
                }
            }
            queue(mail, hears, card, event, &words, now);
        }
    }

    /// The asks that are still open about a card, for the end of a line that carries the user's words. They may be
    /// answered by them, so their notifications wait.
    pub(super) fn open_asks(&self, view: &View, card: &Card) -> String {
        let Some(board) = view.board(card.board_id) else {
            return String::new();
        };
        let asks: Vec<_> = board.open_asks_about(card.id).collect();
        if !asks.is_empty() {
            let mark = InboxCommand::Mark {
                board: board.id,
                items: asks.iter().map(|ask| ask.id.clone()).collect(),
                what: InboxMark::UserSpoke,
            };
            // The board can be gone by now, and its items with it.
            let _ = self.tools.engine.apply(mark);
        }
        answered_elsewhere_hint(&asks)
    }

    /// A coordinator wrote to a card's agent. When the card's events go to another thread, it is told how the run that
    /// follows ends, so the answer comes back to whoever asked.
    pub fn asked(&self, card: CardId, by: &ThreadId) {
        let mut mail = self.tools.mail.lock();
        let (view, now) = (self.tools.engine.view(), self.tools.engine.now());
        on_board(&view, card, now, |card, on| {
            if let Some(agent) = &card.agent {
                let hears = report::events_thread(card, on);
                mail.replies.asked(&agent.thread_id, by, hears, now);
            }
        });
    }
}

/// Who hears of a card.
struct Hearing {
    /// Of what its agent does.
    hears: ThreadId,
    /// Of its questions.
    talks: Option<ThreadId>,
    /// What the user answered.
    reply: Option<String>,
}

/// Puts an event down for a coordinator, and in the log when it is about a pull request.
pub(super) fn queue(
    mail: &mut MailState,
    to: &ThreadId,
    card: &Card,
    event: &CardEvent,
    words: &str,
    now: Timestamp,
) {
    let noted = mail.log.add_card_event(now, to.clone(), event);
    let line = Line {
        events: noted.into_iter().collect(),
        ..Line::about(card.id, report::line(card, words))
    };
    mail.outbox.queue(to, line);
}
