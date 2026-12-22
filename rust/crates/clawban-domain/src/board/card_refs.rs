//! The lists behind a board's "2 working · 5 open · 3 done" counts.

use super::column::{Column, ColumnRole};
use super::link::DeepLink;
use super::{Board, BoardContext};
use crate::card::Card;
use crate::card::needs_you::NeedsYou;
use crate::ids::{CardId, MissionId};
use crate::pr::{PrState, PullRequestRef};
use crate::time::Timestamp;

/// Which cards a list holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Filter {
    /// An agent is at work, or about to be.
    Working,
    /// Not in Done or Canceled.
    Open,
    Done,
}

/// How many cards each filter holds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub working: usize,
    pub open: usize,
    pub done: usize,
}

/// A column's cards in a list; without a column, all of them or those whose column is gone.
#[derive(Clone, Debug, PartialEq)]
pub struct Group<'a> {
    pub column: Option<&'a Column>,
    pub cards: Vec<&'a Card>,
}

/// One board's cards, all of them or one mission's.
#[derive(Clone, Copy, Debug)]
pub struct CardRefs<'a> {
    pub board: &'a Board,
    pub cards: &'a [&'a Card],
    /// Cards whose agent is being started.
    pub starting: &'a [CardId],
    pub mission: Option<MissionId>,
}

impl<'a> CardRefs<'a> {
    fn has(&self, filter: Filter, card: &Card) -> bool {
        if self.mission.is_some() && card.mission_id != self.mission {
            return false;
        }
        match filter {
            Filter::Working => {
                card.agent.as_ref().is_some_and(|a| a.status.is_active())
                    || self.starting.contains(&card.id)
            }
            Filter::Open => !self.board.is_closed_column(card.column_id),
            Filter::Done => {
                let mut columns = self.board.columns.iter();
                columns.any(|c| c.id == card.column_id && c.role == ColumnRole::Done)
            }
        }
    }

    pub fn counts(&self) -> Counts {
        let count = |filter| self.cards.iter().filter(|c| self.has(filter, c)).count();
        Counts {
            working: count(Filter::Working),
            open: count(Filter::Open),
            done: count(Filter::Done),
        }
    }

    /// The cards a filter holds, by column and then by place in it.
    pub fn cards(&self, filter: Filter) -> Vec<&'a Card> {
        let place = |card: &Card| {
            let mut columns = self.board.columns.iter();
            columns
                .position(|c| c.id == card.column_id)
                .unwrap_or(usize::MAX)
        };
        let mut out: Vec<_> = self
            .cards
            .iter()
            .copied()
            .filter(|c| self.has(filter, c))
            .collect();
        out.sort_by(|a, b| {
            place(a)
                .cmp(&place(b))
                .then(a.sort_order.total_cmp(&b.sort_order))
                .then(a.id.cmp(&b.id))
        });
        out
    }

    /// The same cards under their columns. Working ones are few, so they stay one list.
    pub fn groups(&self, filter: Filter) -> Vec<Group<'a>> {
        let cards = self.cards(filter);
        if filter == Filter::Working {
            let all = Group {
                column: None,
                cards,
            };
            return Some(all)
                .filter(|g| !g.cards.is_empty())
                .into_iter()
                .collect();
        }
        let mut out: Vec<Group<'a>> = Vec::new();
        for card in cards {
            let column = self.board.columns.iter().find(|c| c.id == card.column_id);
            match out.last_mut().filter(|g| g.column == column) {
                Some(group) => group.cards.push(card),
                None => out.push(Group {
                    column,
                    cards: vec![card],
                }),
            }
        }
        out
    }
}

impl Counts {
    /// "1 working · 4 open · 2 done"; what is zero is left out, but for the open ones.
    pub fn summary(&self) -> String {
        let working = (self.working > 0).then(|| format!("{} working", self.working));
        let done = (self.done > 0).then(|| format!("{} done", self.done));
        [working, Some(format!("{} open", self.open)), done]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" · ")
    }
}

/// The card's pull requests: open ones first, then unknown, merged and closed ones.
pub fn shown_prs(card: &Card) -> Vec<&PullRequestRef> {
    let mut out: Vec<_> = card
        .agent
        .iter()
        .flat_map(|a| a.pull_requests.iter())
        .collect();
    out.sort_by_key(|pr| match pr.state {
        Some(PrState::Open) => 0,
        None => 1,
        Some(PrState::Merged) => 2,
        Some(PrState::Closed) => 3,
    });
    out
}

/// What the card's row says under its title.
pub fn status_line(
    card: &Card,
    on: BoardContext<'_>,
    is_starting: bool,
    with_column: bool,
    now: Timestamp,
) -> Option<String> {
    let column = on.board.columns.iter().find(|c| c.id == card.column_id);
    let column = column.filter(|_| with_column).map(|c| c.name.clone());
    let is_active = card.agent.as_ref().is_some_and(|a| a.status.is_active());
    let state = if is_starting && !is_active {
        Some("Starting…".to_owned())
    } else {
        NeedsYou::of(card, on, now).map(|n| n.headline).or_else(|| {
            let agent = card.agent.as_ref()?;
            Some(agent.display_state(on.awaits_user(card, now)))
        })
    };
    let parts: Vec<_> = column.into_iter().chain(state).collect();
    (!parts.is_empty()).then(|| parts.join(" · "))
}

/// The link ⌘C copies: the card's Linear issue, else its first pull request, else the card in Clawban.
pub fn copied_reference(card: &Card) -> String {
    let issue = card.linear_issue().map(|i| i.url.clone());
    let pr = || shown_prs(card).first().map(|pr| pr.url.clone());
    issue
        .filter(|url| !url.is_empty())
        .or_else(|| pr().filter(|url| !url.is_empty()))
        .unwrap_or_else(|| DeepLink::Card(card.id).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::fixtures::{T0, card_id, card_in, card_with, column, issue, mission_id, pr};
    use crate::card::agent::AgentStatus;
    use crate::ids::ColumnId;

    fn board() -> Board {
        let mut board = crate::board::fixtures::project_board("Work");
        board.columns.push(column("Canceled", ColumnRole::Canceled));
        board
    }

    fn list<'a>(board: &'a Board, cards: &'a [&'a Card]) -> CardRefs<'a> {
        CardRefs {
            board,
            cards,
            starting: &[],
            mission: None,
        }
    }

    fn placed(mut card: Card, sort: f64) -> Card {
        card.sort_order = sort;
        card
    }

    fn working(board: &Board, title: &str, status: AgentStatus, sort: f64) -> Card {
        placed(card_with(board, title, status), sort)
    }

    fn with_prs(board: &Board, prs: Vec<PullRequestRef>) -> Card {
        let mut card = card_with(board, "PRs", AgentStatus::Completed);
        crate::board::fixtures::edit(&mut card, |a| a.pull_requests = prs);
        card
    }

    #[test]
    fn counts_match_next_bar_and_mission_definitions() {
        let board = board();
        let starting = card_in(&board, ColumnRole::Todo, "Starting");
        let running = card_with(&board, "Running", AgentStatus::Running);
        let review = card_in(&board, ColumnRole::Review, "Review");
        let done = card_in(&board, ColumnRole::Done, "Done");
        let canceled = card_in(&board, ColumnRole::Canceled, "Canceled");
        let cards = [&starting, &running, &review, &done, &canceled];
        let refs = CardRefs {
            starting: &[starting.id],
            ..list(&board, &cards)
        };
        let expected = Counts {
            working: 2,
            open: 3,
            done: 1,
        };
        assert_eq!(refs.counts(), expected);
    }

    #[test]
    fn groups_order_by_board_columns_and_sort_order() {
        let board = board();
        let later = working(&board, "Later", AgentStatus::Running, 2.0);
        let todo = card_in(&board, ColumnRole::Todo, "First");
        let earlier = working(&board, "Earlier", AgentStatus::Queued, 1.0);
        let review = card_in(&board, ColumnRole::Review, "In review");
        let done = card_in(&board, ColumnRole::Done, "Finished");
        let cards = [&later, &todo, &earlier, &review, &done];
        let refs = list(&board, &cards);
        let titles = |filter| -> Vec<(Option<String>, Vec<&str>)> {
            let groups = refs.groups(filter).into_iter();
            groups
                .map(|g| {
                    let titles = g.cards.iter().map(|c| c.title.as_str()).collect();
                    (g.column.map(|c| c.name.clone()), titles)
                })
                .collect()
        };
        let named = |name: &str| Some(name.to_owned());
        assert_eq!(titles(Filter::Working), [(None, vec!["Earlier", "Later"])]);
        assert_eq!(
            titles(Filter::Open),
            [
                (named("To Do"), vec!["First"]),
                (named("In Progress"), vec!["Earlier", "Later"]),
                (named("In Review"), vec!["In review"]),
            ]
        );
        assert_eq!(titles(Filter::Done), [(named("Done"), vec!["Finished"])]);
    }

    #[test]
    fn mission_scoping_filters_counts_and_cards() {
        let board = board();
        let (a, b) = (mission_id(), mission_id());
        let of = |mut card: Card, mission| {
            card.mission_id = Some(mission);
            card
        };
        let open = of(card_with(&board, "A open", AgentStatus::Running), a);
        let done = of(card_in(&board, ColumnRole::Done, "A done"), a);
        let other = of(card_in(&board, ColumnRole::Todo, "B open"), b);
        let cards = [&open, &done, &other];
        let refs = CardRefs {
            mission: Some(a),
            ..list(&board, &cards)
        };
        let expected = Counts {
            working: 1,
            open: 1,
            done: 1,
        };
        assert_eq!(refs.counts(), expected);
        assert_eq!(refs.cards(Filter::Open), [&open]);
    }

    #[test]
    fn orphaned_column_cards_stay_visible_in_open_group() {
        let board = board();
        let normal = card_in(&board, ColumnRole::Todo, "Normal");
        let nowhere = ColumnId::from_bytes([9; 16]);
        let orphan = Card::new(card_id(), board.id, nowhere, "Orphan", T0);
        let cards = [&orphan, &normal];
        let groups = list(&board, &cards).groups(Filter::Open);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].cards, [&normal]);
        assert_eq!((groups[1].column, &groups[1].cards), (None, &vec![&orphan]));
    }

    #[test]
    fn display_prs_put_open_first() {
        let prs = vec![
            pr(10, Some(PrState::Merged)),
            pr(11, Some(PrState::Closed)),
            pr(12, Some(PrState::Open)),
            pr(13, None),
            pr(14, Some(PrState::Open)),
        ];
        let card = with_prs(&board(), prs);
        let numbers: Vec<_> = shown_prs(&card).iter().map(|p| p.number).collect();
        assert_eq!(numbers, [12, 14, 13, 10, 11]);
    }

    #[test]
    fn copyable_reference_prefers_linear_then_pr_then_deep_link() {
        let board = board();
        let prs = vec![pr(50, Some(PrState::Merged)), pr(99, Some(PrState::Open))];
        let mut card = with_prs(&board, prs.clone());
        assert_eq!(copied_reference(&card), prs[1].url);
        card.linear = Some(issue("ENG-42"));
        assert_eq!(copied_reference(&card), issue("ENG-42").url);
        let plain = card_in(&board, ColumnRole::Todo, "Local");
        assert_eq!(
            copied_reference(&plain),
            DeepLink::Card(plain.id).to_string()
        );
    }

    #[test]
    fn status_line_and_summary_formatting() {
        let board = board();
        let on = board.with(&[]);
        let starting = card_in(&board, ColumnRole::InProgress, "Boot");
        let line = |card, starting, column| status_line(card, on, starting, column, T0);
        assert_eq!(
            line(&starting, true, true).as_deref(),
            Some("In Progress · Starting…")
        );
        assert_eq!(line(&starting, true, false).as_deref(), Some("Starting…"));
        let plain = card_in(&board, ColumnRole::Todo, "Plain");
        assert_eq!(line(&plain, false, false), None);
        assert_eq!(line(&plain, false, true).as_deref(), Some("To Do"));
        let running = card_with(&board, "Running", AgentStatus::Running);
        assert_ne!(line(&running, true, false).as_deref(), Some("Starting…"));
        let counts = |working, open, done| Counts {
            working,
            open,
            done,
        };
        assert_eq!(counts(0, 3, 0).summary(), "3 open");
        assert_eq!(counts(1, 3, 2).summary(), "1 working · 3 open · 2 done");
    }
}
