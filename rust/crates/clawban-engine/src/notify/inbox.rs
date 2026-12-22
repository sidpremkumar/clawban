//! The boards' Inboxes: the captain hears of new items when its chat is quiet, and the user of what it left for them.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::{Mutex, MutexGuard, PoisonError};

use clawban_domain::board::Board;
use clawban_domain::coordinator::CoordinatorThread;
use clawban_domain::coordinator::obligations::{self, Obligation};
use clawban_domain::ids::{BoardId, InboxItemId};
use clawban_domain::inbox::messages::{digest, watching};
use clawban_domain::inbox::review::{DIGEST_SPACING, LatestRun, WATCHING_FOR, presentable};
use clawban_domain::inbox::{InboxItem, InboxKind};
use clawban_domain::time::{Span, Timestamp};

use super::{OnShow, Sent, Tools};
use crate::command::{Command, Digest, InboxCommand, InboxMark};
use crate::events::Change;
use crate::outbound::Answer;
use crate::ports::{Notification, Target};
use crate::query::{Seen, View, captain_chat_shows};

/// How often to look.
pub const CHECK_EVERY: Span = Span::seconds(15);
/// Items resolved longer ago have no notification left to take back.
const TAKE_BACK_WITHIN: Span = Span::hours(24);

/// Why the Inbox couldn't be sent to the captain again.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ResendError {
    #[error("This board has no captain.")]
    NoCaptain,
    #[error("{0}")]
    NotSent(String),
}

/// What is known of one board between two looks.
#[derive(Default)]
struct Note {
    /// Since when the user has the captain's chat in view.
    in_view_since: Option<Timestamp>,
    /// The last send, one that failed too.
    tried_at: Option<Timestamp>,
    /// How the captain's latest run stood.
    run: Option<LatestRun>,
    /// Items the captain would have been sent if this weren't a dry run.
    withheld: BTreeSet<InboxItemId>,
}

#[derive(Default)]
struct Desk {
    checked_at: Option<Timestamp>,
    boards: HashMap<BoardId, Note>,
    /// Resolved items whose notification has been taken back.
    taken_back: HashSet<InboxItemId>,
    /// What each board's coordinators are owed, as last told.
    owed: HashMap<BoardId, Vec<Obligation>>,
}

/// A message for a captain.
struct Letter {
    board: BoardId,
    digested: BTreeSet<InboxItemId>,
    presented: BTreeSet<InboxItemId>,
}

type Letters = Vec<(Letter, (CoordinatorThread, String))>;

/// When a board's Inbox was looked after, for a bug report.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rounds {
    /// The last look at all Inboxes.
    pub checked_at: Option<Timestamp>,
    /// The last send to the captain, one that failed too.
    pub tried_at: Option<Timestamp>,
    /// Since when the captain's chat is in view, as of the last look.
    pub in_view_since: Option<Timestamp>,
}

/// Looks after the Inboxes.
pub struct Triage {
    tools: Tools,
    desk: Mutex<Desk>,
}

fn ids<'a>(items: impl IntoIterator<Item = &'a InboxItem>) -> BTreeSet<InboxItemId> {
    items.into_iter().map(|item| item.id.clone()).collect()
}

impl Triage {
    pub fn new(tools: Tools) -> Self {
        Self {
            tools,
            desk: Mutex::default(),
        }
    }

    fn desk(&self) -> MutexGuard<'_, Desk> {
        self.desk.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn note<T>(&self, board: BoardId, change: impl FnOnce(&mut Note) -> T) -> T {
        change(self.desk().boards.entry(board).or_default())
    }

    pub fn rounds(&self, board: BoardId) -> Rounds {
        let desk = self.desk();
        let note = desk.boards.get(&board);
        Rounds {
            checked_at: desk.checked_at,
            tried_at: note.and_then(|note| note.tried_at),
            in_view_since: note.and_then(|note| note.in_view_since),
        }
    }

    /// One look at every Inbox, at most every [`CHECK_EVERY`].
    pub fn check(&self) {
        let now = self.tools.engine.now();
        {
            let mut desk = self.desk();
            let last = desk.checked_at;
            if last.is_some_and(|last| now.since(last) < CHECK_EVERY) {
                return;
            }
            desk.checked_at = Some(now);
        }
        let view = self.tools.engine.view();
        let boards = view.workspace().boards.iter();
        let boards = boards.filter(|b| !b.is_completed() && b.captain_reviews_inbox());
        let (mut letters, mut again) = (Letters::new(), Vec::new());
        for board in boards {
            self.check_board(&view, board, now, &mut letters, &mut again);
        }
        self.notify_user(now);
        self.tidy();
        self.send(letters);
        for (board, items) in again {
            // It is tried again after the spacing.
            let _ = self.send_again(board, Some(&items), Digest::AgainByItself);
        }
    }

    fn check_board(
        &self,
        view: &View,
        board: &Board,
        now: Timestamp,
        letters: &mut Letters,
        again: &mut Vec<(BoardId, BTreeSet<InboxItemId>)>,
    ) {
        let Some(captain) = board.captain.as_ref().map(|c| &c.thread) else {
            return;
        };
        let on_show = *self
            .tools
            .on_show
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let ui = self.tools.engine.ui_state();
        let panel = ui.boards.captain_panels.get(&board.id);
        let is_in_view = on_show.board == Some(board.id) && panel.is_some_and(captain_chat_shows);
        let (is_watched, is_spaced, withheld) = self.note(board.id, |note| {
            let since = note.in_view_since.unwrap_or(now);
            note.in_view_since = is_in_view.then_some(since);
            let tried = note.tried_at;
            (
                is_in_view && now.since(since) >= WATCHING_FOR,
                tried.is_none_or(|at| now.since(at) >= DIGEST_SPACING),
                note.withheld.clone(),
            )
        });
        let is_new = |item: &&InboxItem| !withheld.contains(&item.id);
        let fresh = board.open_inbox().filter(|item| item.digested_at.is_none());
        let fresh: Vec<_> = fresh.filter(is_new).collect();
        let withdrawn: Vec<_> = board.unheard_withdrawals().filter(is_new).collect();
        let unreviewed = board.open_inbox().filter(|item| {
            !item.is_held() && item.digested_at.is_some() && item.reviewed_at.is_none()
        });
        let unreviewed: Vec<_> = unreviewed.collect();
        let may_send = is_spaced && self.tools.obstacle(captain).is_none();
        let has_news = may_send && !(fresh.is_empty() && withdrawn.is_empty());
        let may_present = may_send && is_watched;
        let presents = |board: &Board| {
            let items = presentable(&board.inbox, on_show.card, now).into_iter();
            ids(items.filter(is_new).filter(|_| may_present))
        };
        if unreviewed.is_empty() && !has_news && presents(board).is_empty() {
            return;
        }

        let run = self.tools.eyes.latest_run(captain);
        if run.is_some() {
            self.note(board.id, |note| note.run = run);
        }
        let reviewed = unreviewed.iter().copied();
        let reviewed = ids(reviewed.filter(|item| item.has_captain_reviewed(run, now)));
        self.mark(board.id, reviewed, InboxMark::Reviewed);
        if may_send {
            let failed = unreviewed.iter().copied().filter(is_new);
            let failed = ids(failed
                .filter(|item| item.auto_resent_at.is_none() && item.did_captain_run_fail(run)));
            if !failed.is_empty() {
                again.push((board.id, failed));
            }
        }

        // The review may have left more for the user.
        let view_now = self.tools.engine.view();
        let presented = view_now.board(board.id).map(presents).unwrap_or_default();
        let has_lull = run.is_some_and(|run| run.is_lull(now));
        if !has_lull || (!has_news && presented.is_empty()) {
            return;
        }
        self.note(board.id, |note| note.tried_at = Some(now));
        let (cards, fence) = (view.all_cards().on(board.id), self.tools.fence());
        let mut parts = Vec::new();
        let mut digested = BTreeSet::new();
        if has_news {
            parts.push(digest(&fresh, &withdrawn, board.id, cards, false, &fence));
            digested = ids(fresh.into_iter().chain(withdrawn));
        }
        if !presented.is_empty() {
            let items = board.inbox.iter();
            let items: Vec<_> = items.filter(|i| presented.contains(&i.id)).collect();
            parts.push(watching(&items, cards, &fence));
        }
        let letter = Letter {
            board: board.id,
            digested,
            presented,
        };
        letters.push((letter, (captain.clone(), parts.join("\n\n"))));
    }

    fn send(&self, letters: Letters) {
        let (letters, messages): (Vec<_>, Vec<_>) = letters.into_iter().unzip();
        let sent = self.tools.send_all(&messages);
        for (letter, sent) in letters.into_iter().zip(sent) {
            let Letter {
                board,
                digested,
                presented,
            } = letter;
            match sent {
                Sent::Delivered => {
                    self.mark(board, digested, InboxMark::Digested(Digest::First));
                    self.mark(board, presented, InboxMark::Presented);
                }
                Sent::DryRun => self.note(board, |note| {
                    note.withheld.extend(digested);
                    note.withheld.extend(presented);
                }),
                Sent::NotNow(_) | Sent::Failed(_) => {}
            }
        }
    }

    fn mark(&self, board: BoardId, items: BTreeSet<InboxItemId>, what: InboxMark) {
        if !items.is_empty() {
            // The board can be gone by now, and its items with it.
            let mark = InboxCommand::Mark { board, items, what };
            let _ = self.tools.engine.apply(mark);
        }
    }

    /// "Send the Inbox to the captain again": what it hasn't finished reviewing, now, without waiting for its chat to go
    /// quiet. The user is still only notified once the captain has reviewed an item.
    pub fn resend(&self, board: BoardId) -> Result<Answer<()>, ResendError> {
        self.send_again(board, None, Digest::Again)
    }

    fn send_again(
        &self,
        id: BoardId,
        only: Option<&BTreeSet<InboxItemId>>,
        how: Digest,
    ) -> Result<Answer<()>, ResendError> {
        let view = self.tools.engine.view();
        let board = view.board(id).ok_or(ResendError::NoCaptain)?;
        let captain = board.captain.as_ref().ok_or(ResendError::NoCaptain)?;
        let items = board.open_inbox().filter(|item| {
            board.is_pending_captain_review(item) && only.is_none_or(|only| only.contains(&item.id))
        });
        let items: Vec<_> = items.collect();
        if items.is_empty() {
            return Ok(Answer::Done(()));
        }
        let now = self.tools.engine.now();
        self.note(id, |note| note.tried_at = Some(now));
        let cards = view.all_cards().on(id);
        let message = digest(&items, &[], id, cards, true, &self.tools.fence());
        match self.tools.send(&captain.thread, message) {
            Sent::Delivered => {
                self.mark(id, ids(items), InboxMark::Digested(how));
                self.refresh_owed();
                Ok(Answer::Done(()))
            }
            Sent::DryRun => {
                self.note(id, |note| note.withheld.extend(ids(items)));
                Ok(Answer::DryRun)
            }
            Sent::NotNow(why) | Sent::Failed(why) => Err(ResendError::NotSent(why)),
        }
    }

    /// Notifies the user of what waits on them, and takes back the notifications of what was answered anywhere.
    fn notify_user(&self, now: Timestamp) {
        let view = self.tools.engine.view();
        let boards = || view.workspace().boards.iter();
        let answered = boards().flat_map(|board| &board.inbox).filter(|item| {
            let resolved = item.resolved_at.filter(|_| item.notified_at.is_some());
            resolved.is_some_and(|at| now.since(at) < TAKE_BACK_WITHIN)
        });
        let answered: Vec<_> = answered.collect();
        let answered: Vec<_> = {
            let recent: HashSet<_> = answered.iter().map(|item| &item.id).collect();
            let taken_back = &mut self.desk().taken_back;
            // An older one isn't asked about any more.
            taken_back.retain(|id| recent.contains(id));
            let new = answered
                .iter()
                .filter(|item| taken_back.insert(item.id.clone()));
            new.map(|item| notification_id(&item.id)).collect()
        };
        if !answered.is_empty() {
            self.tools.engine.ports().notifier.clear(&answered);
        }

        let mut marks = Vec::<Command>::new();
        for board in boards().filter(|board| !board.is_completed()) {
            let captain_reviews = board.captain_reviews_inbox();
            let due = board.open_inbox();
            let due: Vec<_> = due
                .filter(|item| item.should_notify(now, captain_reviews))
                .collect();
            for item in &due {
                let title = match item.kind {
                    InboxKind::Decision => "Decision needed",
                    InboxKind::Action | InboxKind::Fyi => "Action needed",
                };
                let card = item.linked_card_id().and_then(|id| view.card(id));
                let summary = item.display_summary();
                let body = match card {
                    Some(card) => format!("{} — {summary}", card.label()),
                    None => summary.to_owned(),
                };
                self.tools.post(Notification {
                    id: notification_id(&item.id),
                    title: title.to_owned(),
                    body,
                    target: Some(Target::Inbox(board.id)),
                    card: card.map(|card| card.id),
                    sound: true,
                });
            }
            if !due.is_empty() {
                let notified = InboxCommand::Mark {
                    board: board.id,
                    items: ids(due),
                    what: InboxMark::Notified,
                };
                marks.push(notified.into());
            }
        }
        if !marks.is_empty() {
            // A board can be gone by now, and its items with it.
            let _ = self.tools.engine.apply_all(marks);
        }
    }

    /// Lets go of what is known of boards and items that are gone.
    fn tidy(&self) {
        // What is known now, and only then the boards: what is learned meanwhile may be of something newer than they are.
        let (boards, withheld) = {
            let desk = self.desk();
            let boards = desk.boards.keys().chain(desk.owed.keys());
            let boards: HashSet<_> = boards.copied().collect();
            let withheld = desk.boards.iter().flat_map(|(board, note)| {
                let items = note.withheld.iter();
                items.map(|item| (*board, item.clone()))
            });
            (boards, withheld.collect::<Vec<_>>())
        };
        let view = self.tools.engine.view();
        let mut desk = self.desk();
        for board in boards.into_iter().filter(|id| view.board(*id).is_none()) {
            desk.boards.remove(&board);
            desk.owed.remove(&board);
        }
        for (id, item) in withheld {
            let is_there = view
                .board(id)
                .is_some_and(|b| b.inbox.iter().any(|i| i.id == item));
            if let Some(note) = desk.boards.get_mut(&id).filter(|_| !is_there) {
                note.withheld.remove(&item);
            }
        }
    }

    /// What a board's coordinators are still owed: messages that never arrived, and items the captain hasn't reviewed.
    pub fn owed(&self, board: BoardId) -> Vec<Obligation> {
        let dead = self.tools.mail.lock().outbox.dead_letters();
        let (view, now) = (self.tools.engine.view(), self.tools.engine.now());
        let Some(board) = view.board(board) else {
            return vec![];
        };
        let run = self.desk().boards.get(&board.id).and_then(|note| note.run);
        let facts = view.facts(board, Seen::at(now));
        obligations::open(board.with(&facts), &dead, run, now)
    }

    /// Works out what every board owes, and says so for those where it changed: it does with the time too.
    pub fn refresh_owed(&self) {
        let boards = &self.tools.engine.view();
        let boards = boards.workspace().boards.iter().map(|board| board.id);
        for board in boards.collect::<Vec<_>>() {
            let owed = self.owed(board);
            let before = self.desk().owed.insert(board, owed.clone());
            if before.unwrap_or_default() != owed {
                self.tools.engine.announce(Change::InboxChanged(board));
            }
        }
    }

    /// The user looks at something else now.
    pub fn shows(&self, what: OnShow) {
        let on_show = self.tools.on_show.lock();
        *on_show.unwrap_or_else(PoisonError::into_inner) = what;
    }
}

#[cfg(test)]
impl Triage {
    /// How many boards, boards that are owed something, items taken back and items withheld are known.
    pub fn known(&self) -> [usize; 4] {
        let desk = self.desk();
        let withheld = desk.boards.values().map(|note| note.withheld.len());
        let (boards, owed) = (desk.boards.len(), desk.owed.len());
        [boards, owed, desk.taken_back.len(), withheld.sum()]
    }
}

fn notification_id(item: &InboxItemId) -> String {
    format!("inbox-{item}")
}
