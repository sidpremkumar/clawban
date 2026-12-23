//! Keeps running coordinators in order: their threads' titles, what they know of their instructions, and their
//! sessions, which have to be restarted to get new tools or to get back lost ones.
//!
//! Only coordinators in T3. After an update a board's coordinators are woken when the user opens the board, not all at
//! once.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, TryLockError};

use clawban_domain::agent_runtime::RuntimeKind;
use clawban_domain::board::Board;
use clawban_domain::card::title::captain_title_for;
use clawban_domain::coordinator::CoordinatorThread;
use clawban_domain::coordinator::updates::{self, CURRENT_VERSION};
use clawban_domain::ids::{BoardId, ThreadId};
use clawban_domain::time::{Span, Timestamp};

use super::restarts::Restarts;
use super::{connection, seats};
use crate::command::CoordinatorCommand;
use crate::files::FileError;
use crate::notify::{Sent, Tools};
use crate::outbound::{Answer, Attempt};
use crate::query::{Seen, View};

/// How often each thing is looked at.
pub const EVERY: Span = Span::seconds(60);
/// T3 may have undone a title, which isn't fought over.
pub const TITLE_RETRY: Span = Span::minutes(10);
pub const UPDATE_RETRY: Span = Span::minutes(5);

/// None of it is saved.
#[derive(Default)]
struct Desk {
    titles_at: Option<Timestamp>,
    titles: HashMap<ThreadId, Attempt>,
    /// The board whose coordinators were last woken.
    shown: Option<BoardId>,
    updates_at: Option<Timestamp>,
    updates: HashMap<ThreadId, Attempt>,
    connections_at: Option<Timestamp>,
    restarts: HashMap<ThreadId, Attempt>,
}

fn is_due(last: &mut Option<Timestamp>, now: Timestamp) -> bool {
    let is_due = last.is_none_or(|last| now.since(last) >= EVERY);
    if is_due {
        *last = Some(now);
    }
    is_due
}

fn holds(attempts: &HashMap<ThreadId, Attempt>, id: &ThreadId, now: Timestamp, wait: Span) -> bool {
    attempts.get(id).is_some_and(|last| last.holds(now, wait))
}

pub struct Upkeep {
    tools: Tools,
    /// The build of the app: another one has other tools.
    build: String,
    restarts: Restarts,
    turn: Mutex<()>,
    desk: Mutex<Desk>,
}

/// The boards whose coordinators still hear something.
fn open_boards(view: &View) -> impl Iterator<Item = &Board> {
    let boards = view.workspace().boards.iter();
    boards.filter(|board| !board.is_completed())
}

/// The coordinators at work on a board, those in T3.
fn in_t3(view: &View, board: BoardId) -> Vec<&CoordinatorThread> {
    let threads = seats(view, board).into_iter().filter_map(|p| p.thread());
    let in_t3 = threads.filter(|thread| thread.effective_runtime() == RuntimeKind::T3);
    in_t3.collect()
}

impl Upkeep {
    /// `restarts` is the file of [`super::restarts::path`].
    pub fn new(tools: Tools, build: impl Into<String>, restarts: PathBuf) -> Self {
        Self {
            tools,
            build: build.into(),
            restarts: Restarts::new(restarts),
            turn: Mutex::default(),
            desk: Mutex::default(),
        }
    }

    fn desk(&self) -> MutexGuard<'_, Desk> {
        self.desk.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Why the file of restarts can't be used. No session is restarted meanwhile.
    pub fn trouble(&self) -> Option<Arc<FileError>> {
        self.restarts.trouble()
    }

    /// Does what is due. Call it every few seconds: a board the user opens is seen to at once.
    pub fn check(&self) {
        let _turn = match self.turn.try_lock() {
            Ok(turn) => turn,
            Err(TryLockError::Poisoned(broken)) => broken.into_inner(),
            // Somebody is at it.
            Err(TryLockError::WouldBlock) => return,
        };
        self.mark_titles();
        self.update_instructions();
        self.recover_connections();
        self.tidy();
    }

    /// Lets go of what was tried with threads that coordinate no open board any more.
    fn tidy(&self) {
        let mut desk = self.desk();
        let Desk {
            titles,
            updates,
            restarts,
            ..
        } = &mut *desk;
        let tried = [titles, updates, restarts];
        if tried.iter().all(|attempts| attempts.is_empty()) {
            return;
        }
        // Only this round adds any, so none is of a newer board than these.
        let view = self.tools.engine.view();
        let at_work = open_boards(&view).flat_map(|board| in_t3(&view, board.id));
        let at_work: HashSet<_> = at_work.map(|thread| &thread.thread_id).collect();
        for attempts in tried {
            attempts.retain(|thread, _| at_work.contains(thread));
        }
    }

    /// Gives a captain's thread its mark, when it was adopted or T3 renamed it. It keeps its name.
    fn mark_titles(&self) {
        let now = self.tools.engine.now();
        if !is_due(&mut self.desk().titles_at, now) || !self.tools.can_reach_t3() {
            return;
        }
        let view = self.tools.engine.view();
        let captains = open_boards(&view).filter_map(|board| {
            let thread = &board.captain.as_ref()?.thread;
            let is_in_t3 = thread.effective_runtime() == RuntimeKind::T3;
            is_in_t3.then_some((board, &thread.thread_id))
        });
        let captains: Vec<_> = {
            let desk = self.desk();
            captains
                .filter(|(_, thread)| !holds(&desk.titles, thread, now, TITLE_RETRY))
                .collect()
        };
        let threads: Vec<_> = captains
            .iter()
            .map(|(_, thread)| (*thread).clone())
            .collect();
        let titles = self.tools.eyes.titles(&threads);
        for (board, thread) in captains {
            // T3 may not know a new thread yet.
            let title = titles.get(thread);
            let marked = title.and_then(|title| captain_title_for(Some(title), &board.name));
            let attempt = marked.map(|title| {
                let renamed = self.tools.out.rename(thread, &title);
                Attempt::of(&renamed, now)
            });
            let mut desk = self.desk();
            match attempt {
                Some(attempt) => desk.titles.insert(thread.clone(), attempt),
                None => desk.titles.remove(thread),
            };
        }
    }

    /// Tells coordinators that started before their instructions last changed what is new for them, once. Those of
    /// other boards than the shown one stay behind until theirs is.
    fn update_instructions(&self) {
        let now = self.tools.engine.now();
        let on_show = self.tools.on_show.lock();
        let on_show = on_show.unwrap_or_else(PoisonError::into_inner).board;
        let shown = {
            let mut desk = self.desk();
            let shown = on_show.or(desk.shown);
            if shown != desk.shown {
                desk.updates_at = None;
            }
            if !is_due(&mut desk.updates_at, now) || !self.tools.can_reach_t3() {
                return;
            }
            desk.shown = shown;
            shown
        };
        let view = self.tools.engine.view();
        let mut due = Vec::new();
        for board in open_boards(&view) {
            let facts = view.facts(board, Seen::at(now));
            for thread in in_t3(&view, board.id) {
                let known = thread.instructions_version;
                if known.unwrap_or(0) >= CURRENT_VERSION {
                    continue;
                }
                let Some(role) = updates::role(&thread.thread_id, board.with(&facts)) else {
                    continue;
                };
                match updates::message(known, role) {
                    Some(message) if shown == Some(board.id) => {
                        due.push((board.id, thread, message))
                    }
                    Some(_) => {}
                    None => self.is_current(board.id, &thread.thread_id),
                }
            }
        }
        let shown = shown.and_then(|id| view.board(id));
        if let Some(board) = shown.filter(|board| !board.is_completed()) {
            // First, so the message starts the fresh session.
            self.restart_stale(board, now);
        }
        for (board, to, message) in due {
            let id = &to.thread_id;
            if holds(&self.desk().updates, id, now, UPDATE_RETRY) {
                continue;
            }
            match self.tools.send(to, message) {
                Sent::Delivered => {
                    self.is_current(board, id);
                    self.desk().updates.remove(id);
                }
                Sent::DryRun => {
                    let mut desk = self.desk();
                    desk.updates.insert(id.clone(), Attempt::Withheld);
                }
                Sent::NotNow(_) | Sent::Failed(_) => {
                    let mut desk = self.desk();
                    desk.updates.insert(id.clone(), Attempt::At(now));
                }
            }
        }
    }

    fn is_current(&self, board: BoardId, thread: &ThreadId) {
        // The board can be gone by now, and its coordinators with it.
        let _ = self
            .tools
            .engine
            .apply(CoordinatorCommand::SetInstructionsVersion {
                board,
                thread: thread.clone(),
                version: CURRENT_VERSION,
            });
    }

    /// Restarts a thread's session, unless that was just tried. Returns whether it was.
    fn restart(&self, thread: &ThreadId, now: Timestamp) -> bool {
        if holds(&self.desk().restarts, thread, now, EVERY) {
            return false;
        }
        let restarted = self.tools.out.restart_session(thread);
        let mut desk = self.desk();
        if matches!(restarted, Ok(Answer::Done(_))) {
            desk.restarts.remove(thread);
            return true;
        }
        desk.restarts
            .insert(thread.clone(), Attempt::of(&restarted, now));
        false
    }

    /// Ends the sessions of a board's captain and minion once for each build, so their next message starts a new one:
    /// a session keeps the tools it found when it started.
    fn restart_stale(&self, board: &Board, now: Timestamp) {
        let captain = board.captain.as_ref().map(|c| &c.thread);
        let minion = board.minion.as_ref().map(|m| &m.thread);
        let both = captain.into_iter().chain(minion);
        for thread in both.filter(|t| t.effective_runtime() == RuntimeKind::T3) {
            let thread = &thread.thread_id;
            let record = self.restarts.of(thread);
            let is_stale = record.is_some_and(|record| !record.knows(&self.build));
            if is_stale && self.restart(thread, now) {
                self.restarts
                    .note(thread, |record| record.restarted_for(&self.build, now));
            }
        }
    }

    /// Restarts the session of a coordinator whose Clawban tools failed to load, and gets it going again.
    fn recover_connections(&self) {
        let now = self.tools.engine.now();
        if !is_due(&mut self.desk().connections_at, now) || !self.tools.can_reach_t3() {
            return;
        }
        let view = self.tools.engine.view();
        let mut seen = HashSet::new();
        for board in open_boards(&view) {
            for to in in_t3(&view, board.id) {
                let thread = &to.thread_id;
                let record = self.restarts.of(thread);
                let Some(record) = record.filter(|record| record.may_recover(now)) else {
                    continue;
                };
                if !seen.insert(thread) {
                    continue;
                }
                let recent = self.tools.eyes.recent(thread);
                let is_at_work = recent.iter().any(|recent| recent.item.streaming);
                let is_lost = connection::is_lost_in(&recent, record.last());
                if !is_at_work && is_lost && self.restart(thread, now) {
                    self.restarts.note(thread, |record| record.recovered(now));
                    // Without it the thread's next message still starts a session that has them.
                    self.tools.send(to, connection::RESTARTED.to_owned());
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
