//! A Linear board's columns, which mirror its team's workflow states.

use clawban_domain::board::Board;
use clawban_domain::board::column::{Column, ColumnRole, LinearState};
use clawban_domain::card::{Card, CardMove};
use clawban_domain::ids::ColumnId;
use clawban_domain::time::Timestamp;

use crate::linear::model::WorkflowState;

/// Makes the board's columns match `states`, which are in Linear's order. Renames and colours are followed; the order of
/// the columns is the user's, and a new state goes right after the nearest one before it in Linear. Cards whose state is
/// gone move to the first shown column. An empty list changes nothing. `new_id` gives random bytes for a new column.
pub fn reconcile(
    board: &mut Board,
    cards: &mut [Card],
    states: &[WorkflowState],
    now: Timestamp,
    mut new_id: impl FnMut() -> [u8; 16],
) {
    if states.is_empty() {
        return;
    }
    let mut columns: Vec<Column> = Vec::new();
    for column in &board.columns {
        let state = states
            .iter()
            .find(|s| Some(&s.state.id) == column.linear_state_id.as_ref());
        let is_taken = |c: &Column| c.linear_state_id == column.linear_state_id;
        if let Some(state) = state.filter(|_| !columns.iter().any(is_taken)) {
            columns.push(Column {
                name: state.state.name.clone(),
                role: state.state.role(),
                // The sign-in's server may leave colours out; the last one known stays.
                color_hex: state.color.or(column.color_hex),
                ..column.clone()
            });
        }
    }
    let place = |columns: &[Column], state: &WorkflowState| {
        columns
            .iter()
            .position(|c| c.linear_state_id.as_ref() == Some(&state.state.id))
    };
    for (index, state) in states.iter().enumerate() {
        if place(&columns, state).is_some() {
            continue;
        }
        let role = state.state.role();
        let column = Column {
            linear_state_id: Some(state.state.id.clone()),
            color_hex: state.color,
            hidden: role == ColumnRole::Canceled,
            ..Column::new(ColumnId::random_from(new_id()), &state.state.name, role)
        };
        // Those before it are placed by now.
        let mut before = states[..index].iter().rev();
        let after = before.find_map(|s| place(&columns, s));
        columns.insert(after.map_or(0, |at| at + 1), column);
    }
    let shown = columns.iter().find(|c| !c.hidden);
    let Some(fallback) = shown.or(columns.first()).cloned() else {
        return;
    };
    for card in cards.iter_mut().filter(|c| c.board_id == board.id) {
        if columns.iter().all(|c| c.id != card.column_id) {
            card.column_id = fallback.id;
            card.last_move = Some(CardMove {
                from: "a removed column".to_owned(),
                to: fallback.name.clone(),
                by: "Linear sync (its Linear state was removed)".to_owned(),
                at: now,
            });
        }
    }
    board.columns = columns;
}

/// Puts `card` in another column of `board`, noting what moved it.
pub(in crate::linear) fn enter_column(
    card: &mut Card,
    board: &Board,
    to: ColumnId,
    sort_order: f64,
    by: &str,
    now: Timestamp,
) {
    let name = |id| {
        let column = board.columns.iter().find(|c| c.id == id);
        column.map_or("?", |c| &c.name).to_owned()
    };
    card.last_move = Some(CardMove {
        from: name(card.column_id),
        to: name(to),
        by: by.to_owned(),
        at: now,
    });
    card.column_id = to;
    card.sort_order = sort_order;
}

/// The state for an issue whose card, on a personal board, was moved to a column: the one named like the column, else
/// the one for its role. `None` leaves Linear as it is.
pub fn follow_move<'s>(
    states: &'s [LinearState],
    column: &str,
    role: ColumnRole,
) -> Option<&'s LinearState> {
    let column = column.to_lowercase();
    let named = states.iter().find(|s| s.name.to_lowercase() == column);
    named.or_else(|| role.linear_state(states))
}
