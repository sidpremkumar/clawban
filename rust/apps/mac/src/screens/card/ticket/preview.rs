//! The ticket that was found, and what linking it does to the card.

use clawban_domain::board::Board;
use clawban_domain::card::Card;
use clawban_domain::ids::{BoardId, CardId};
use clawban_engine::query::View;
use clawban_integrations::linear::import::syncing_board;
use clawban_integrations::linear::model::IssueDetail;
use clawban_kit::theme::Theme;
use clawban_kit::tokens::{SEMIBOLD, TypeRole};
use clawban_kit::ui::{Button, Chip, LoadingState, mono_badge, panel_section};
use rune::{El, Tx, el, row};

use super::state;
use crate::screens::settings::form;
use crate::shell::state::AppState;

/// What linking a ticket to a card would do.
pub struct Plan<'v> {
    is_personal: bool,
    /// Whether the card's own notes make way for the ticket's description.
    replaces_notes: bool,
    /// The Linear board that syncs the ticket, for a card on a board of the user's own.
    target: Option<&'v Board>,
    /// The card that syncs the ticket already, and its board.
    copy: Option<(&'v Card, Option<&'v Board>)>,
    is_moving: bool,
}

impl<'v> Plan<'v> {
    pub fn of(view: &'v View, id: CardId, issue: &IssueDetail, stays: bool) -> Option<Self> {
        let card = view.card(id)?;
        let is_personal = view.board(card.board_id)?.linear.is_none();
        // Only the few boards that sync are copied.
        let boards = view
            .workspace()
            .boards
            .iter()
            .filter(|b| b.linear.is_some());
        let boards: Vec<Board> = boards.cloned().collect();
        let target = syncing_board(issue, &boards).filter(|_| is_personal);
        let target = target.and_then(|board| view.board(board.id));
        let copy = view.card_syncing(&issue.id).filter(|copy| copy.id != id);
        Some(Self {
            is_personal,
            replaces_notes: !card.notes.is_empty() && card.notes != issue.description,
            target,
            copy: copy.map(|copy| (copy, view.board(copy.board_id))),
            is_moving: target.is_some() && copy.is_none() && !stays,
        })
    }

    pub fn moves_to(&self) -> Option<BoardId> {
        self.target.filter(|_| self.is_moving).map(|board| board.id)
    }

    /// The card stays as it is and only points at the ticket.
    pub const fn is_reference(&self) -> bool {
        self.is_personal && !self.is_moving
    }
}

pub fn preview(
    theme: &Theme,
    issue: &IssueDetail,
    plan: &Plan<'_>,
    keeps_title: bool,
    waits_for_sync: bool,
) -> El {
    let name = &issue.identifier;
    let title = theme.t.font_weight(TypeRole::Body, SEMIBOLD);
    let ticket = row()
        .w_full()
        .center_y()
        .gap(8.0)
        .child(mono_badge(theme, name, Some(theme.p.indigo)))
        .child(
            theme
                .styled(&issue.title, title, theme.p.text)
                .max_lines(2)
                .shrink()
                .min_w(0.0),
        )
        .child(el().grow(1.0).min_w(4.0))
        .child(Chip::new(&issue.state.name).build(theme));
    let help = if plan.is_reference() {
        "Rename the card to the ticket's title. Off: the card keeps its title."
    } else {
        "Rename the card to the ticket's title. Off: the card keeps its title (until the ticket changes in Linear)."
    };
    let flip = |app: &mut AppState, _: &mut Tx| {
        let state = state(app);
        state.keeps_title = !state.keeps_title;
    };
    let takes_title = form::toggle(
        theme,
        "use-ticket-title",
        "Use ticket title",
        !keeps_title,
        flip,
    )
    .help(help);
    let mut rows = vec![ticket, takes_title];
    rows.extend(
        plan.target
            .map(|target| moves(theme, name, plan, &target.name)),
    );
    if let (Some(_), Some((copy, board))) = (plan.target, plan.copy) {
        let board = board.map_or("another board".to_owned(), |b| format!("“{}”", b.name));
        let title = &copy.title;
        rows.push(form::note(
            theme,
            format!("{name} already syncs on {board} (card “{title}”), so this card can only keep it for reference."),
        ));
    }
    let details = if plan.is_reference() {
        Some(
            "The card keeps its notes, priority and column; only the ticket's ID and link are added.",
        )
    } else {
        plan.replaces_notes
            .then_some("The card's notes are replaced by the ticket's description.")
    };
    rows.extend(details.map(|words| form::note(theme, words)));
    if waits_for_sync {
        let words = "Waiting for the current sync to finish…";
        rows.push(LoadingState::Spinner(words.to_owned()).build(theme));
    }
    let again = Button::secondary("Choose another ticket")
        .key("another-ticket")
        .on_press(|app: &mut AppState, _: &mut Tx| {
            let state = state(app);
            (state.found, state.stays, state.error) = (None, false, None);
        });
    rows.push(row().child(again.build(theme)));
    panel_section(theme, None, None, rows)
}

fn moves(theme: &Theme, name: &str, plan: &Plan<'_>, board: &str) -> El {
    let label = format!("Move to {board} and sync with Linear");
    let help = format!(
        "Move the card (with its agent) to {board}, the board that syncs {name}. Off: the card stays here and shows the ticket for reference only."
    );
    let flip = |app: &mut AppState, _: &mut Tx| {
        let state = state(app);
        state.stays = !state.stays;
    };
    let can_move = plan.copy.is_none();
    form::toggle_if(
        theme,
        ("move-to-board", &label),
        plan.is_moving,
        can_move,
        flip,
    )
    .help(help)
}
