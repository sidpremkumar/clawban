//! When the captain gets an item, when it has reviewed it, and when the user hears about it.

use super::InboxItem;
use crate::card::agent::AgentStatus;
use crate::ids::CardId;
use crate::time::{Span, Timestamp};

/// How long after the user spoke elsewhere, or on a board without a captain, before an open item notifies.
pub const NOTIFY_ANYWAY_AFTER: Span = Span::minutes(10);
/// How long the captain must have been quiet before it gets a digest.
pub const LULL: Span = Span::seconds(15);
/// At most one digest per board this often, failed sends included.
pub const DIGEST_SPACING: Span = Span::seconds(60);
/// How long the user must have had the captain's chat in view before the captain raises what waits on them.
pub const WATCHING_FOR: Span = Span::seconds(20);

/// How a thread's latest run stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LatestRun {
    /// Still going; a queued or waiting run counts.
    Active,
    /// Over.
    Ended {
        /// `None` when it never ran, or the time isn't known.
        at: Option<Timestamp>,
        /// It finished, rather than failing or being stopped.
        cleanly: bool,
    },
}

impl LatestRun {
    /// The run `status` and its end time describe. `other_active`: an earlier run of the thread is still going.
    pub fn from_status(
        status: AgentStatus,
        ended_at: Option<Timestamp>,
        other_active: bool,
    ) -> Self {
        if other_active || status.is_active() || status == AgentStatus::Waiting {
            Self::Active
        } else {
            Self::Ended {
                at: ended_at,
                cleanly: status == AgentStatus::Completed,
            }
        }
    }

    /// The thread has been quiet for [`LULL`].
    pub fn is_lull(self, now: Timestamp) -> bool {
        match self {
            Self::Active => false,
            Self::Ended { at, .. } => at.is_none_or(|at| now.since(at) >= LULL),
        }
    }
}

impl InboxItem {
    /// The captain finished a clean run after getting this item and has been quiet since, so no queued turn is about to
    /// start.
    pub fn has_captain_reviewed(&self, run: Option<LatestRun>, now: Timestamp) -> bool {
        let (
            Some(sent),
            Some(LatestRun::Ended {
                at: Some(ended),
                cleanly: true,
            }),
        ) = (self.digested_at, run)
        else {
            return false;
        };
        self.is_open() && !self.is_held() && ended >= sent && now.since(ended) >= LULL
    }

    /// The captain's latest run ended badly after it got this item, so its review won't come by itself.
    pub fn did_captain_run_fail(&self, run: Option<LatestRun>) -> bool {
        let (
            Some(sent),
            Some(LatestRun::Ended {
                at: Some(ended),
                cleanly: false,
            }),
        ) = (self.digested_at, run)
        else {
            return false;
        };
        ended >= sent
    }

    /// The user just said something elsewhere that may answer it: the thread that heard them gets time to clear it.
    fn may_be_answered(&self, now: Timestamp) -> bool {
        self.user_spoke_at
            .is_some_and(|at| now.since(at) < NOTIFY_ANYWAY_AFTER)
    }

    /// The user should be notified now. `captain_reviews` is [`crate::board::Board::captain_reviews_inbox`]: then only
    /// once the captain has reviewed it, else after [`NOTIFY_ANYWAY_AFTER`].
    pub fn should_notify(&self, now: Timestamp, captain_reviews: bool) -> bool {
        if !self.is_open_ask()
            || self.is_held()
            || self.notified_at.is_some()
            || self.may_be_answered(now)
        {
            return false;
        }
        if captain_reviews {
            self.reviewed_at.is_some()
        } else {
            now.since(self.created_at) >= NOTIFY_ANYWAY_AFTER
        }
    }

    /// The captain should raise it with a user who has its chat open: it reviewed the item, left it for them, and
    /// hasn't been asked to raise it before.
    pub fn should_present(&self, now: Timestamp) -> bool {
        self.is_open_ask()
            && !self.is_held()
            && self.reviewed_at.is_some()
            && self.presented_at.is_none()
            && !self.may_be_answered(now)
    }
}

/// The items the captain may raise now: only those about the card the user has open.
pub fn presentable(
    items: &[InboxItem],
    open_card: Option<CardId>,
    now: Timestamp,
) -> Vec<&InboxItem> {
    items
        .iter()
        .filter(|i| open_card.is_some() && i.card_id == open_card && i.should_present(now))
        .collect()
}
