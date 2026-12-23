//! What of a board's inbox shows, in which order, and how the bar over the chat counts it.

use clawban_kit::ui::counted;
use std::cmp::Reverse;

use clawban_domain::board::Board;
use clawban_domain::inbox::InboxItem;

/// How many resolved items the Inbox tab lists.
pub const RESOLVED_ON_PAGE: usize = 25;
/// The same for the tray, which has less room.
pub const RESOLVED_IN_TRAY: usize = 10;

/// A board's open items, the newest first and those the captain holds last.
#[derive(Debug, Default, PartialEq)]
pub struct Items<'a> {
    /// What the user may act on.
    pub open: Vec<&'a InboxItem>,
    /// What the captain looks at first.
    pub in_review: Vec<&'a InboxItem>,
    /// The newest first, as many as the tab lists.
    pub resolved: Vec<&'a InboxItem>,
}

/// The same by their places on the board, which hold as long as the board stays as it is.
#[derive(Default)]
pub struct Places {
    open: Vec<usize>,
    in_review: Vec<usize>,
    resolved: Vec<usize>,
}

impl Places {
    pub fn of(board: &Board) -> Self {
        Self::among(&board.inbox, |item| board.is_pending_captain_review(item))
    }

    fn among(items: &[InboxItem], is_in_review: impl Fn(&InboxItem) -> bool) -> Self {
        let mut out = Self::default();
        for (at, item) in items.iter().enumerate() {
            if !item.is_open() {
                out.resolved.push(at);
            } else if is_in_review(item) {
                out.in_review.push(at);
            } else {
                out.open.push(at);
            }
        }
        for open in [&mut out.open, &mut out.in_review] {
            open.sort_by_key(|at| (items[*at].is_held(), Reverse(items[*at].created_at)));
        }
        out.resolved
            .sort_by_key(|at| Reverse(items[*at].resolved_at));
        out.resolved.truncate(RESOLVED_ON_PAGE);
        out
    }

    /// The items there. `board` is the one these are of, as it was then.
    pub fn on<'a>(&self, board: &'a Board) -> Items<'a> {
        self.found_in(&board.inbox)
    }

    fn found_in<'a>(&self, items: &'a [InboxItem]) -> Items<'a> {
        let there = |places: &[usize]| places.iter().filter_map(|at| items.get(*at)).collect();
        Items {
            open: there(&self.open),
            in_review: there(&self.in_review),
            resolved: there(&self.resolved),
        }
    }
}

impl Items<'_> {
    /// Those that wait on the user, and those that only tell something. What the captain holds is neither.
    fn split(&self) -> (usize, usize) {
        let mine = self.open.iter().filter(|item| !item.is_held());
        let needs = mine.clone().filter(|item| item.kind.needs_user()).count();
        (needs, mine.count() - needs)
    }

    /// How many wait on the user, the `waiting` agents with them.
    pub fn needs_user(&self, waiting: usize) -> usize {
        self.split().0 + waiting
    }

    /// Whether something in it, or one of the `waiting` agents, can't go on without the user.
    pub fn is_blocking(&self, waiting: usize) -> bool {
        self.needs_user(waiting) > 0
    }

    /// "1 agent waiting · 2 need you · 1 fyi · 1 with captain". `None` when there is nothing to count.
    pub fn bar_text(&self, waiting: usize) -> Option<String> {
        let (needs, fyi) = self.split();
        let held = self.open.iter().filter(|item| item.is_held()).count();
        let parts = [
            (waiting, format!("{} waiting", counted(waiting, "agent"))),
            (needs, format!("{needs} need you")),
            (fyi, format!("{fyi} fyi")),
            (held, format!("{held} with captain")),
        ];
        let parts = parts.into_iter().filter(|(count, _)| *count > 0);
        let parts: Vec<_> = parts.map(|(_, words)| words).collect();
        (!parts.is_empty()).then(|| parts.join(" · "))
    }
}

#[cfg(test)]
mod tests {
    use clawban_domain::ids::InboxItemId;
    use clawban_domain::inbox::InboxKind;
    use clawban_domain::time::{Span, Timestamp};

    use super::*;

    const NOW: Timestamp = Timestamp::from_unix(1_000);

    /// An item that came `age` seconds before [`NOW`].
    fn item(kind: InboxKind, age: i64) -> InboxItem {
        let id = InboxItemId::new(format!("ib-{age}"));
        InboxItem::new(id, kind, "s", "d", NOW - Span::seconds(age))
    }

    fn done(kind: InboxKind, age: i64) -> InboxItem {
        InboxItem {
            resolved_at: Some(NOW - Span::seconds(age)),
            ..item(kind, age)
        }
    }

    fn held(kind: InboxKind, age: i64) -> InboxItem {
        InboxItem {
            discussed_at: Some(NOW),
            ..item(kind, age)
        }
    }

    fn all(items: &[InboxItem]) -> Items<'_> {
        Places::among(items, |_| false).found_in(items)
    }

    /// With a captain that looks at each item before the user does.
    fn reviewed(items: &[InboxItem]) -> Items<'_> {
        let is_new = |item: &InboxItem| !item.is_held() && !item.is_reviewed_by_captain();
        Places::among(items, is_new).found_in(items)
    }

    #[test]
    fn the_bar_counts_what_needs_the_user_and_what_only_tells() {
        use InboxKind::{Action, Decision, Fyi};
        let text = |items: &[InboxItem]| all(items).bar_text(0);
        assert_eq!(text(&[]), None);
        assert_eq!(text(&[done(Fyi, 0)]), None);
        assert_eq!(text(&[item(Decision, 0)]).as_deref(), Some("1 need you"));
        assert_eq!(text(&[item(Fyi, 0)]).as_deref(), Some("1 fyi"));
        let some = [
            item(Decision, 0),
            item(Action, 1),
            item(Fyi, 2),
            done(Decision, 3),
        ];
        assert_eq!(text(&some).as_deref(), Some("2 need you · 1 fyi"));
        assert_eq!(
            all(&some).bar_text(2).as_deref(),
            Some("2 agents waiting · 2 need you · 1 fyi")
        );
        assert_eq!(all(&some).needs_user(2), 4);
        assert_eq!(all(&[held(Decision, 0)]).needs_user(0), 0);
    }

    #[test]
    fn the_newest_comes_first_and_what_the_captain_holds_last() {
        let items = [
            item(InboxKind::Fyi, 100),
            held(InboxKind::Action, 0),
            done(InboxKind::Decision, 0),
            item(InboxKind::Action, 1),
        ];
        let shown = all(&items).open;
        assert_eq!(shown, [&items[3], &items[0], &items[1]]);
    }

    #[test]
    fn the_newest_resolved_comes_first() {
        let items: Vec<_> = (0..15).rev().map(|age| done(InboxKind::Fyi, age)).collect();
        let shown = all(&items).resolved;
        assert_eq!(shown.len(), 15);
        assert_eq!(shown[0], &items[14]);
    }

    #[test]
    fn what_the_captain_has_not_looked_at_is_not_counted() {
        let new = [item(InboxKind::Decision, 0), item(InboxKind::Fyi, 1)];
        assert_eq!(reviewed(&new).bar_text(0), None);
        assert_eq!(
            reviewed(&new).bar_text(1).as_deref(),
            Some("1 agent waiting")
        );
        assert!(reviewed(&new).open.is_empty());
        assert_eq!(reviewed(&new).in_review.len(), 2);

        let looked_at = InboxItem {
            reviewed_at: Some(NOW),
            ..item(InboxKind::Action, 2)
        };
        let items = [
            item(InboxKind::Decision, 0),
            looked_at,
            held(InboxKind::Decision, 3),
        ];
        let shown = reviewed(&items);
        assert_eq!(
            shown.bar_text(0).as_deref(),
            Some("1 need you · 1 with captain")
        );
        assert_eq!(shown.open, [&items[1], &items[2]]);
    }

    #[test]
    fn only_a_decision_an_action_or_an_agent_blocks() {
        let quiet = [
            item(InboxKind::Fyi, 0),
            done(InboxKind::Decision, 1),
            held(InboxKind::Decision, 2),
        ];
        assert!(!all(&[]).is_blocking(0));
        assert!(!all(&quiet).is_blocking(0));
        assert!(all(&quiet).is_blocking(1));
        let asks = [item(InboxKind::Decision, 0)];
        assert!(all(&asks).is_blocking(0));
        assert!(!reviewed(&asks).is_blocking(0));
    }
}
