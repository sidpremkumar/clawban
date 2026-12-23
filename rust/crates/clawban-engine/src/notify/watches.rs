//! The pull requests coordinators asked Clawban to watch.

use std::collections::{BTreeMap, HashMap};

use clawban_domain::agent_runtime::RuntimeKind;
use clawban_domain::card::automation::AutomationAction;
use clawban_domain::chat::fence::Fence;
use clawban_domain::coordinator::CoordinatorThread;
use clawban_domain::ids::{BoardId, CardId, ThreadId};
use clawban_domain::pr::PrState;
use clawban_domain::pr::events::{Outcome, Via};
use clawban_domain::pr::watch::{self, PrWatch, PrWatchSnapshot};

use super::cards::{Herald, WatchKey, WatchNote};
use super::{Sent, coordinators_on};
use crate::command::{BoardCommand, WatchEdit};
use crate::engine::Engine;
use crate::events::Errand;
use crate::query::{Seen, View};

/// Something to tell a coordinator about a pull request it watches.
struct Due {
    board: BoardId,
    watch: PrWatch,
    now: PrWatchSnapshot,
    what: String,
    line: String,
}

impl Due {
    const fn is_final(&self) -> bool {
        !matches!(self.now.state, PrState::Open)
    }
}

/// What one coordinator is told.
struct Message {
    to: CoordinatorThread,
    /// It talks with the user.
    to_captain: bool,
    fence: Fence,
    due: Vec<Due>,
}

pub(super) fn key(watch: &PrWatch) -> WatchKey {
    (watch.thread_id.clone(), watch.url.clone())
}

/// The card a watch is about.
fn card_of(view: &View, watch: &PrWatch) -> Option<CardId> {
    let by_url = || view.cards_with_pr(&watch.url).next().map(|card| card.id);
    watch.card_id.or_else(by_url)
}

fn is_hands_off(view: &View, watch: &PrWatch) -> bool {
    let card = card_of(view, watch).and_then(|id| view.card(id));
    !AutomationAction::PrWatch.is_allowed_on(card)
}

/// Changes a board's watches as they are now, which others may have changed since the caller looked.
fn edit(engine: &Engine, board: BoardId, change: impl FnOnce(&mut Vec<PrWatch>)) {
    let done = engine.decide(|work, _| {
        let commands = work.boards.get(board).and_then(|on| {
            let mut watches = on.watched_prs.clone();
            change(&mut watches);
            let keep = BoardCommand::Watch(board, WatchEdit::Keep(watches.clone()));
            (watches != on.watched_prs).then(|| vec![keep.into()])
        });
        (commands.unwrap_or_default(), ())
    });
    // The board is there, or there is nothing to change.
    let _ = done;
}

impl Herald {
    /// Tells each watcher what changed on its pull requests, once that has settled and, for one that talks with the user,
    /// its chat is quiet. A watch ends when its pull request does, after two weeks, or with its coordinator.
    pub(crate) fn deliver_watched(&self) {
        let view = self.tools.engine.view();
        let messages = self.due_watches(&view);
        for message in messages.into_values() {
            self.tell_watcher(message);
        }
    }

    fn due_watches(&self, view: &View) -> BTreeMap<ThreadId, Message> {
        let engine = &self.tools.engine;
        let now = engine.now();
        let mut messages = BTreeMap::<ThreadId, Message>::new();
        let mut lulls = HashMap::new();
        let boards = view.workspace().boards.iter();
        for board in boards.filter(|board| !board.watched_prs.is_empty()) {
            let facts = view.facts(board, Seen::at(now));
            let on = board.with(&facts);
            let is_over = |watch: &PrWatch| {
                board.is_completed()
                    || !on.is_coordinator(&watch.thread_id)
                    || now.since(watch.since) > watch::EXPIRY
            };
            edit(engine, board.id, |watches| watches.retain(|w| !is_over(w)));
            for watch in board.watched_prs.iter().filter(|watch| !is_over(watch)) {
                let key = key(watch);
                let Some(pull) = self.tools.eyes.pull(&watch.url) else {
                    continue;
                };
                let snapshot = PrWatchSnapshot::from(&pull);
                if !self.may_tell(view, watch, &board.name, snapshot) {
                    continue;
                }
                let last = watch.last_reported.as_ref();
                let changes = watch::changes(last, &snapshot);
                if changes.is_empty() {
                    if last != Some(&snapshot) {
                        self.told(board.id, &key, snapshot);
                    }
                    continue;
                }
                let mut everybody = coordinators_on(board, view.missions_on(board.id));
                let Some(to) = everybody.find(|c| c.thread_id == watch.thread_id) else {
                    continue;
                };
                let captain = board.captain.as_ref().map(|c| &c.thread.thread_id);
                let to_captain = captain == Some(&watch.thread_id)
                    || on.mission_with_mate(&watch.thread_id).is_some();
                // Rex holds a message back by itself while its pane is busy.
                let has_lull = !to_captain
                    || to.effective_runtime() == RuntimeKind::Rex
                    || *lulls.entry(watch.thread_id.clone()).or_insert_with(|| {
                        let run = self.tools.eyes.latest_run(to);
                        run.is_none_or(|run| run.is_lull(now))
                    });
                let changed_at = self.desk().changed_at.get(&watch.url).copied();
                let is_final = snapshot.state != PrState::Open;
                if !watch::is_due(is_final, changed_at, now, to_captain, has_lull) {
                    continue;
                }
                let new = || Message {
                    to: to.clone(),
                    to_captain,
                    fence: self.tools.fence(),
                    due: vec![],
                };
                let message = messages.entry(watch.thread_id.clone()).or_insert_with(new);
                let (title, fence) = (Some(pull.title.as_str()), Some(&message.fence));
                let line = watch::line(watch, title, &changes, &snapshot, fence);
                let what: Vec<_> = changes.iter().map(|change| change.text()).collect();
                message.due.push(Due {
                    board: board.id,
                    watch: watch.clone(),
                    now: snapshot,
                    what: what.join(", "),
                    line,
                });
            }
        }
        messages
    }

    /// Nothing stands in the way of telling about a pull request. A hands-off card does, which is logged once.
    fn may_tell(&self, view: &View, watch: &PrWatch, board: &str, now: PrWatchSnapshot) -> bool {
        let (key, at) = (key(watch), self.tools.engine.now());
        let note = self.desk().watched.get(&key).copied();
        if is_hands_off(view, watch) {
            if note != Some(WatchNote::HandsOff) {
                self.desk().watched.insert(key, WatchNote::HandsOff);
                let card = card_of(view, watch).and_then(|id| view.card(id));
                let line = card.map(|card| {
                    let which = format!("PR #{}", watch.number);
                    AutomationAction::PrWatch.suppressed_line(card, board, Some(&which))
                });
                if let Some(line) = line {
                    self.tools.engine.tell(Errand::LogMove(line));
                }
            }
            return false;
        }
        match note {
            Some(WatchNote::FailedAt(failed)) => at.since(failed) >= watch::RETRY,
            Some(WatchNote::Withheld(told)) => told != now,
            Some(WatchNote::HandsOff) => {
                self.desk().watched.remove(&key);
                true
            }
            None => true,
        }
    }

    /// A watcher knows how a pull request stands.
    fn told(&self, board: BoardId, (thread, url): &WatchKey, now: PrWatchSnapshot) {
        let is_it = |watch: &PrWatch| watch.thread_id == *thread && watch.url == *url;
        edit(&self.tools.engine, board, |watches| {
            if now.state == PrState::Open {
                for watch in watches.iter_mut().filter(|watch| is_it(watch)) {
                    watch.last_reported = Some(now);
                }
            } else {
                watches.retain(|watch| !is_it(watch));
            }
        });
    }

    fn tell_watcher(&self, mut message: Message) {
        // Looking for a lull took a while, and the user may have taken a card since.
        let view = self.tools.engine.view();
        message.due.retain(|due| !is_hands_off(&view, &due.watch));
        let Message { to, due, .. } = &message;
        if due.is_empty() || self.tools.obstacle(to).is_some() {
            return;
        }
        let lines: Vec<_> = due.iter().map(|due| due.line.clone()).collect();
        let any_final = due.iter().any(Due::is_final);
        let text = watch::message(&lines, message.to_captain, any_final);
        let sent = self.tools.send(to, text);
        let now = self.tools.engine.now();
        for due in due {
            let key = key(&due.watch);
            let outcome = match &sent {
                Sent::Delivered => {
                    self.desk().watched.remove(&key);
                    self.told(due.board, &key, due.now);
                    Outcome::Delivered
                }
                Sent::DryRun => {
                    let note = WatchNote::Withheld(due.now);
                    self.desk().watched.insert(key, note);
                    Outcome::Dropped
                }
                Sent::NotNow(_) | Sent::Failed(_) => {
                    let note = WatchNote::FailedAt(now);
                    self.desk().watched.insert(key, note);
                    Outcome::Failed
                }
            };
            let log = &mut self.tools.mail.lock().log;
            let (thread, number) = (to.thread_id.clone(), due.watch.number);
            let id = log.add(now, thread, number, due.what.clone(), Via::Watch);
            log.set(&[id], outcome);
        }
    }
}
