//! The columns themselves: the kit's board on the engine's data, and what lies on it.

use clawban_domain::ids::{CardId, ColumnId};
use clawban_domain::time::Span;
use clawban_kit::board::{Board, BoardState};
use clawban_kit::effects::shimmer;
use clawban_kit::theme::Theme;
use clawban_kit::tokens::radius;
use rune::{Align, Beat, Cx, El, LoopSpec, PointerPress, Sequence, Side, Tx, col, el, row};
use std::rc::Rc;

use super::header_drag::{self, draggable, moving};
use super::state::access;
use super::{events, menus};
use crate::shell::state::AppState;

/// How long the board points at a card.
const POINTED: Span = Span::seconds(6);

pub fn view(app: &AppState, theme: &Rc<Theme>, cx: &Cx<AppState>) -> Option<El> {
    let (board, screen) = (app.selected?, app.board_screen()?);
    screen.still.set(cx.is_reduced_motion());
    app.sync_board(None);
    let canvas = screen.canvas();
    let (faces, looks) = (canvas.faces.clone(), canvas.looks.clone());
    let kit = Board::new(access)
        .theme(theme.clone())
        .faces(move |id| faces.get(id).cloned())
        .looks(move |id| looks.get(id).copied().unwrap_or_default())
        .selected(app.card.map(|id| id.to_string().into()))
        .lively(true)
        .moving_column(moving(app))
        .on_move(events::moved)
        .on_event(events::happened)
        .build(&canvas.state, cx);
    let area = el()
        .key(format!("canvas-{board}"))
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .on_mount(AppState::board_appeared)
        .on_hover_change(|app: &mut AppState, is_in, tx| {
            if !is_in {
                app.save_scroll(tx);
            }
        })
        .on_secondary_press(context_menu)
        .child(col().w_full().h_full().child(draggable(kit)));
    let ring = pointed(app, theme, &canvas.state);
    Some(area.children(ring))
}

/// The menu of what is under the pointer, or of the card the keyboard is on.
fn context_menu(_: &mut AppState, at: PointerPress, tx: &mut Tx) {
    tx.elements_at(
        at.x,
        at.y,
        move |app: &mut AppState, under: Vec<rune::Picked>, tx: &mut Tx| {
            let keys = || under.iter().filter_map(|e| e.key());
            let known = |id: &str| access_ref(app).is_some_and(|b| b.find(id).is_some());
            let card = keys().find(|key| known(key));
            if let Some(card) = card.and_then(|key| key.parse::<CardId>().ok()) {
                menus::open_card(app, card, at, tx);
            } else if let Some(Some(column)) = header_drag::column_at(app, [at.x, at.y])
                && let Ok(column) = column.parse::<ColumnId>()
            {
                menus::open_column(app, column, at, tx);
            }
        },
    );
}

fn access_ref(app: &AppState) -> Option<std::cell::Ref<'_, BoardState>> {
    let canvas = app.board_screen()?.canvas();
    Some(std::cell::Ref::map(canvas, |c| &c.state))
}

/// The ring round the card a notification or the next bar pointed at. It pulses three times and goes.
fn pointed(app: &AppState, theme: &Theme, state: &BoardState) -> Option<El> {
    /// Each beat's time counts from the start. The last one holds until the ring goes.
    const PULSE: &[Beat] = &[
        Beat::new(0.0).opacity(0.3),
        Beat::new(0.45).opacity(1.0),
        Beat::new(0.9).opacity(0.3),
        Beat::new(1.35).opacity(1.0),
        Beat::new(1.8).opacity(0.3),
        Beat::new(2.25).opacity(1.0),
        Beat::new(2.7).opacity(0.3),
        Beat::new(3.5).opacity(0.0),
    ];
    let spot = app.pointed_card()?;
    if Some(spot.board) != app.selected || app.now().since(spot.at) >= POINTED {
        return None;
    }
    let id = spot.card.to_string();
    let slot = state.find(&id)?;
    let column = state.columns().iter().find(|c| c.id == slot.column)?;
    let height = column.cards.get(slot.index)?.height;
    let width = clawban_kit::board::card_width(theme.t);
    let ring = el()
        .key(format!("pointed-{}", spot.at.unix_millis()))
        .size(width + 4.0, height + 4.0)
        .radius(radius::LG + 2.0)
        .border(2.0, theme.p.focus_ring.color())
        .hover_passes_below()
        .a11y_hidden()
        .anchored(id, Side::Bottom, Align::Center, -(height + 2.0))
        .looping(LoopSpec::sequence(Sequence::new(PULSE)))
        .on_mount(|_: &mut AppState, tx| {
            let due = tx.clock() + 6.1;
            tx.wake_at(due);
        });
    Some(ring)
}

/// What stands in for the columns until a new board has them. Light runs over it while they are on their way.
pub fn skeleton(theme: &Theme, is_loading: bool) -> El {
    let p = &theme.p;
    let bar = |width: f32, height: f32, ink: f64| {
        el().size(width, height)
            .radius(3.0)
            .fill(p.ink().faded(ink))
    };
    let column = |index: usize| {
        let cards = (0..3 - index % 2).map(|row_| {
            #[expect(clippy::cast_precision_loss, reason = "three rows")]
            let short = 140.0 - row_ as f32 * 20.0;
            col()
                .w_full()
                .gap(8.0)
                .padding(11.0)
                .radius(radius::LG)
                .fill(p.card.color())
                .border(1.0, p.hairline.color())
                .child(bar(238.0, 11.0, 0.08))
                .child(bar(short, 11.0, 0.06))
                .child(
                    row()
                        .gap(5.0)
                        .children((0..3).map(|_| bar(44.0, 9.0, 0.05))),
                )
        });
        let width = clawban_kit::board::column_width(theme.t);
        let face = col()
            .w(width)
            .h_full()
            .padding(8.0)
            .gap(8.0)
            .fill(p.column.color())
            .border(1.0, p.hairline.color())
            .child(el().px(4.0).py(6.0).child(bar(90.0, 12.0, 0.07)))
            .children(cards);
        if is_loading {
            shimmer(theme, width, radius::LG, face)
        } else {
            face.radius(radius::LG).clip_rounded(radius::LG)
        }
    };
    row()
        .key("board-loading")
        .role("status")
        .label(if is_loading {
            "Loading the board"
        } else {
            "No columns yet"
        })
        .busy(is_loading)
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .clip_soft(0.0)
        .gap(10.0)
        .px(14.0)
        .py(12.0)
        .children((0..4).map(|n| column(n).a11y_hidden()))
}
