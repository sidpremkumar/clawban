//! Every card of the board in the kit's columns, with what needs you first. A press opens a card; holding one picks it
//! up.

use std::rc::Rc;

use clawban_domain::card::Priority;
use clawban_kit::board::{
    self as kit, BoardCard, BoardColumn, BoardEvent, CARD_INSET, CardFace, CardMeta, CardPress,
    CardStatus, Issue,
};
use clawban_kit::theme::Theme;
use clawban_kit::ui::{EmptyState, icons};
use rune::{Cx, El, col};

use super::{Ui, header};
use crate::app::{App, Fit};
use crate::state::model::{Board, Column, WorkItem, runtime_label};

/// Two columns are side by side when there is this much room for them; else one, with the next one peeking in.
const ROOM_FOR_TWO: f32 = 500.0;
/// Between two columns, as the kit has it.
const GAP: f32 = 10.0;
/// Beside the first and the last column, as the kit has it.
const SIDE: f32 = 14.0;

pub fn column_width(width: f32) -> f32 {
    let room = width - 2.0 * SIDE;
    if room >= ROOM_FOR_TWO {
        (room - GAP) / 2.0
    } else {
        room * 0.86
    }
}

/// What the kit's board shows of a board, in columns made for a screen this wide.
pub fn columns(board: &Board, theme: &Theme, width: f32) -> Vec<BoardColumn> {
    let card_width = column_width(width) - 2.0 * CARD_INSET;
    let card = |item: &WorkItem| BoardCard {
        id: item.id.as_str().into(),
        title: item.title.as_str().into(),
        height: kit::card_height(&face(item), card_width, theme.t),
    };
    let column = |column: Column| BoardColumn {
        id: column.label().into(),
        title: column.label().into(),
        color: column.tint().color(),
        cards: board.items_in(column).map(card).collect(),
    };
    Column::BOARD_ORDER.map(column).to_vec()
}

fn face(item: &WorkItem) -> CardFace {
    let mut labels: Vec<Rc<str>> = vec![runtime_label(item.runtime).into()];
    labels.extend(item.pr.as_ref().map(|pr| format!("#{}", pr.number).into()));
    let summary: Rc<str> = item.summary.as_str().into();
    let needs = |headline: &str| CardStatus::NeedsYou {
        headline: headline.into(),
        detail: Some(summary.clone()),
        failed: false,
        help: summary.clone(),
    };
    let status = match item.column {
        Column::NeedsYou => Some(needs("Agent has a question for you")),
        Column::Review => Some(needs("Ready for your review")),
        Column::Working => Some(CardStatus::Holding {
            text: summary.clone(),
            help: summary.clone(),
        }),
        Column::Backlog | Column::Done => None,
    };
    CardFace {
        done: item.column == Column::Done,
        meta: CardMeta {
            issue: Some(Issue {
                id: item.id.as_str().into(),
                assignee: None,
            }),
            priority: priority(item.priority),
            labels,
            ..CardMeta::default()
        },
        status,
        ..CardFace::new(item.title.as_str())
    }
}

const fn priority(priority: Priority) -> kit::Priority {
    match priority {
        Priority::None => kit::Priority::None,
        Priority::Urgent => kit::Priority::Urgent,
        Priority::High => kit::Priority::High,
        Priority::Medium => kit::Priority::Medium,
        Priority::Low => kit::Priority::Low,
    }
}

pub fn board(ui: &Ui<'_>, cx: &mut Cx<App>) -> El {
    let shown = ui.app.store.board();
    let screen = col().key("board-screen").child(header::header(ui));
    if shown.items.is_empty() {
        let empty = EmptyState::new(&icons::BOARD, "No cards yet")
            .body("Cards added on your Mac show up here.")
            .build(&ui.theme);
        return screen.child(empty.grow(1.0).min_h(0.0));
    }
    let faces: std::collections::HashMap<String, Rc<CardFace>> = shown
        .items
        .iter()
        .map(|item| (item.id.clone(), Rc::new(face(item))))
        .collect();
    let columns = kit::Board::new(|app: &mut App| Some(&mut app.board))
        .theme(ui.theme.clone())
        .column_width(column_width(ui.app.fit.width))
        .column_controls(false)
        .empty_text("Nothing here")
        .faces(move |id| faces.get(id).cloned())
        .on_move(|app, mv, _| app.card_moved(mv))
        .on_event(|app, event, _| {
            // The other presses are on parts of a card that these faces don't have.
            if let BoardEvent::Card {
                card,
                press: CardPress::Open,
            } = event
            {
                app.open_card(card);
            }
        })
        .build(&ui.app.board, cx);
    let zoom = ui.theme.t.zoom;
    screen.child(
        // Another key for another text size, so it is told of its size again.
        col()
            .key(format!("board-fit-{}", zoom.get()))
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .on_layout_tx(move |app: &mut App, [_, _, width, _], tx| {
                app.fit_board(Fit { width, zoom }, tx);
            })
            .child(columns),
    )
}
