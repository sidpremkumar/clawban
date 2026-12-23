//! The panel's "…" menu, in the Swift app's order and words.

use clawban_domain::agent_runtime::{RuntimeKind, WorktreeKind};
use clawban_domain::card::Card;
use clawban_domain::card::agent::CardAgent;
use clawban_domain::card::session::Workspace;
use clawban_domain::ids::CardId;
use rune::Tx;

use super::parts::key;
use crate::screens::board::menus::{Menu, Pick};
use crate::shell::command::Command;
use crate::shell::state::AppState;

pub fn open(app: &AppState, id: CardId, tx: &mut Tx) {
    if let Some(menu) = menu(app, id) {
        menu.open(Some(id), key("menu", id), tx);
    }
}

pub fn menu(app: &AppState, id: CardId) -> Option<Menu> {
    let view = app.view()?;
    let card = view.card(id)?;
    let board = view.board(card.board_id)?;
    let workspace = Workspace::of(card, Some(board));
    let mut menu = Menu::default();
    if let Some(agent) = &card.agent {
        agent_entries(&mut menu, app, card, agent, workspace.auto_moves());
        menu.separator();
    }
    let hands_off = card.hands_off;
    menu.add_with(
        "Hands-off: the captain leaves this card alone",
        Pick::HandsOff(!hands_off),
        |item| item.checked(hands_off),
    );
    if card.agent.is_some() || workspace.root().is_some() {
        menu.add("PR labels…", Pick::Run(Command::EditCardLabels(id)));
    }
    if card.can_link_linear_issue() {
        menu.add(
            "Link Linear ticket…",
            Pick::Run(Command::LinkLinearIssue(id)),
        );
    }
    if board.linear.is_some() && card.linear_issue().is_none() && card.local_only {
        menu.add("Create Linear ticket", Pick::CreateTicket);
    }
    menu.separator();
    let delete = if card.linear.is_some() {
        "Delete card (archives the Linear issue)"
    } else {
        "Delete card"
    };
    menu.add_with(delete, Pick::Delete, |item| item.destructive(true));
    Some(menu)
}

fn agent_entries(
    menu: &mut Menu,
    app: &AppState,
    card: &Card,
    agent: &CardAgent,
    auto_moves: bool,
) {
    // Not while the last of these is on its way.
    let is_kept = !app.is_letting_go(card.id);
    let let_go = |menu: &mut Menu, title: &str, pick| {
        menu.add_with(title, pick, |item| item.enabled(is_kept));
    };
    menu.add("Refresh status", Pick::Refresh);
    if let Some(path) = &agent.worktree_path {
        menu.add("Reveal worktree", Pick::Reveal(path.clone()));
    }
    let is_free = !agent.status.is_active();
    let runtime = agent.effective_runtime();
    match (runtime, agent.settled) {
        (RuntimeKind::Rex, false) if is_free => {
            let_go(menu, "Settle pane", Pick::Settle(true));
            if has_worktree(agent) {
                let_go(menu, "Settle pane & remove worktree", Pick::SettleAndRemove);
            }
        }
        (RuntimeKind::T3, true) => let_go(menu, "Unsettle thread", Pick::Settle(false)),
        (RuntimeKind::T3, false) if is_free => let_go(menu, "Settle thread", Pick::Settle(true)),
        _ => {}
    }
    if auto_moves {
        let moves = card.moves_with_agent;
        menu.add_with("Auto-move with agent", Pick::AutoMove(!moves), |item| {
            item.checked(moves)
        });
    }
    if agent.loop_state.is_some() {
        menu.add("Reset Loop & Resume", Pick::ResetLoop);
    }
    let detach = match runtime {
        RuntimeKind::Rex => "Detach pane",
        RuntimeKind::T3 => "Detach thread",
    };
    let_go(menu, detach, Pick::Detach);
}

/// The agent has a worktree of its own that settling can remove.
pub fn has_worktree(agent: &CardAgent) -> bool {
    let kind = agent.rex.as_ref().map(|rex| rex.worktree_kind);
    agent.worktree_path.is_some() && kind.is_some_and(|kind| kind != WorktreeKind::None)
}
