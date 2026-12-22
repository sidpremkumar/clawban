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
