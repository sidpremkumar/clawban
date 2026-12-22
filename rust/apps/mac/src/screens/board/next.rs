//! The bar over the board: what to do next, then how things stand. The rule is a pure function of the engine's data.

use std::rc::Rc;

use clawban_domain::board::Board;
use clawban_domain::card::Card;
use clawban_domain::card::needs_you::NeedsYou;
use clawban_domain::ids::{CardId, MissionId};
use clawban_engine::query::{Seen, View};
use clawban_kit::board::{LinearNote, MissionFilter, NextBar, WaitingCard};

use super::words::Now;

/// What the window adds to the engine's data.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Shown {
    pub mission: Option<MissionId>,
    pub syncing: bool,
    /// The list behind "3 more" is open.
    pub more_open: bool,
}

/// Failed cards come first, then questions, then "your turn", as the engine puts them.
pub fn bar(view: &View, board: &Board, seen: Seen<'_>, now: Now, shown: Shown) -> NextBar {
    let Some(summary) = view.board_summary(board.id, seen) else {
        return NextBar::default();
    };
    let facts = view.facts(board, seen);
    let on = board.with(&facts);
    let waiting = |id: &CardId| {
        let card = view.card(*id)?;
        let need = NeedsYou::of(card, on, seen.now)?;
        Some(WaitingCard {
            card: id.to_string().into(),
            title: card.title.as_str().into(),
            headline: need.headline.into(),
            detail: need.detail.map(Into::into),
            asks: !need.failed && asks(card),
            failed: need.failed,
        })
    };
    let starting = seen.starting.iter().filter(|id| {
        let card = view.card(**id);
        card.is_some_and(|c| c.board_id == board.id) && !summary.active.contains(id)
    });
    let missions = view.missions_on(board.id).iter();
    let mission = missions.into_iter().find(|m| Some(m.id) == shown.mission);
    NextBar {
        waiting: summary.needing_user.iter().filter_map(waiting).collect(),
        inbox: summary.inbox_needing_user,
        mission: mission.map(|m| {
            let progress = summary.missions.get(&m.id);
            MissionFilter {
                title: m.title.as_str().into(),
                cards: progress.map_or(0, |p| p.total),
                done: progress.map_or(0, |p| p.done),
            }
        }),
        working: summary.active.len() + starting.count(),
        open: summary.open,
        repo: repo(board),
        linear: linear(board, now),
        canvases: view.canvases(board.id).map_or_else(Vec::new, |list| {
            let titles = list.canvases.iter().map(|c| c.title.as_str().into());
            titles.collect()
        }),
        syncing: shown.syncing && board.linear.is_some(),
        more_open: shown.more_open,
    }
}

fn asks(card: &Card) -> bool {
    let agent = card.agent.as_ref();
    agent.is_some_and(|a| a.waiting_request.is_some())
}

fn repo(board: &Board) -> Option<(Rc<str>, Rc<str>)> {
    let (title, branch, moves) = match (&board.t3, &board.rex) {
        (Some(t3), _) => (&t3.project_title, &t3.base_branch, t3.auto_move_cards),
        (None, Some(rex)) => (&rex.repo_title, &rex.base_branch, rex.auto_move_cards),
        (None, None) => return None,
    };
    let help = if moves {
        "Cards move on their own as their agents work"
    } else {
        "Cards stay where you put them"
    };
    Some((format!("{title} ({branch})").into(), help.into()))
}

fn linear(board: &Board, now: Now) -> Option<LinearNote> {
    let link = board.linear.as_ref()?;
    if let Some(error) = &link.last_sync_error {
        let error = error.as_str().into();
        return Some(LinearNote::Failed { error });
    }
    let name: Rc<str> = link
        .project_name
        .as_ref()
        .unwrap_or(&link.team_name)
        .as_str()
        .into();
    let text = link.last_synced_at.map_or_else(
        || name.clone(),
        |at| format!("Linear synced {}", now.ago(at)).into(),
    );
    Some(LinearNote::Quiet { text, help: name })
}

#[cfg(test)]
mod tests {
    use clawban_domain::board::LinearLink;
    use clawban_domain::board::column::ColumnRole;
    use clawban_domain::time::Span;
    use clawban_engine::command::{
        BoardCommand, BoardField, CardCommand, CardField, LinearCommand,
    };

    use super::*;
    use crate::ports::DEMO_NOW;
    use crate::testing::{Demo, demo_engine};

    fn draw(demo: &Demo, name: &str, shown: Shown, starting: &[CardId]) -> NextBar {
        let view = demo.engine.view();
        let at = DEMO_NOW;
        let seen = Seen {
            now: at,
            pulls: &[],
            starting,
        };
        let offset = Span::seconds(0);
        let board = view.board(demo.board(name)).unwrap();
        bar(&view, board, seen, Now { at, offset }, shown)
    }

    #[test]
    fn failed_cards_come_before_questions() {
        let bar = draw(&demo_engine(), "Trailhead", Shown::default(), &[]);
        let failed: Vec<_> = bar.waiting.iter().map(|w| (w.failed, w.asks)).collect();
        assert_eq!(failed, [(true, false), (true, false), (false, true)]);
        assert_eq!(&*bar.waiting[2].headline, "Needs a secret from you");
        assert_eq!((bar.working, bar.open, bar.inbox), (1, 11, 2));
        let (repo, _) = bar.repo.unwrap();
        assert!(repo.ends_with("(main)"), "{repo}");
    }

    #[test]
    fn a_quiet_board_has_only_its_count() {
        let bar = draw(&demo_engine(), "Chores", Shown::default(), &[]);
        let quiet = NextBar {
            open: 3,
            ..NextBar::default()
        };
        assert_eq!(bar, quiet);
    }

    #[test]
    fn an_agent_being_started_counts_as_working_once() {
        let demo = demo_engine();
        let view = demo.engine.view();
        let cards = || view.cards_on(demo.board("Trailhead"));
        let is_active = |c: &&Card| c.agent.as_ref().is_some_and(|a| a.status.is_active());
        let idle = cards().find(|c| c.agent.is_none()).unwrap().id;
        let running = cards().find(is_active).unwrap().id;
        let bar = draw(&demo, "Trailhead", Shown::default(), &[idle, running]);
        assert_eq!(bar.working, 2);
        let other = draw(&demo, "Chores", Shown::default(), &[idle]);
        assert_eq!(other.working, 0, "another board's");
    }

    #[test]
    fn a_picked_mission_says_how_far_it_is() {
        let demo = demo_engine();
        let board = demo.board("Trailhead");
        let view = demo.engine.view();
        let mission = view.missions_on(board).iter().next().unwrap().clone();
        let columns = &view.board(board).unwrap().columns;
        let done = columns
            .iter()
            .find(|c| c.role == ColumnRole::Done)
            .unwrap()
            .id;
        let finished = view.cards_on(board).find(|c| c.column_id == done).unwrap();
        let open = view.cards_on(board).find(|c| c.column_id != done).unwrap();
        for card in [finished.id, open.id] {
            let fields = vec![CardField::Mission(Some(mission.id))];
            demo.engine.apply(CardCommand::Edit(card, fields)).unwrap();
        }
        let shown = Shown {
            mission: Some(mission.id),
            ..Shown::default()
        };
        let said = draw(&demo, "Trailhead", shown, &[]).mission.unwrap();
        assert_eq!(*said.title, *mission.title);
        assert_eq!((said.done, said.cards), (1, 2));
    }

    #[test]
    fn linear_says_its_project_then_when_it_synced_then_what_failed() {
        let demo = demo_engine();
        let board = demo.board("Chores");
        let link = LinearLink {
            team_id: "team".into(),
            team_key: "HOM".to_owned(),
            team_name: "Home".to_owned(),
            project_id: None,
            project_name: None,
            last_synced_at: None,
            last_sync_error: None,
        };
        let link = BoardField::Linear(Some(link));
        demo.engine.apply(BoardCommand::Edit(board, link)).unwrap();
        let said = || draw(&demo, "Chores", Shown::default(), &[]).linear.unwrap();
        let quiet = |text: &str| LinearNote::Quiet {
            text: text.into(),
            help: "Home".into(),
        };
        assert_eq!(said(), quiet("Home"));
        let finished = |error: Option<&str>| {
            let error = error.map(str::to_owned);
            let command = LinearCommand::Finished { board, error };
            demo.engine.apply(command).unwrap();
        };
        finished(None);
        assert_eq!(said(), quiet("Linear synced now"));
        finished(Some("offline"));
        let error = "offline".into();
        assert_eq!(said(), LinearNote::Failed { error });
    }
}
