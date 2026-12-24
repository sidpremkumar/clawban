//! One column: its header, its cards and what is under them.

use rune::{
    Cursor, Drag, El, GrowthSpec, Haptic, ImpactStrength, Phase, ScrollSnapAlign, ScrollSpec,
    Transition, Tx, col, el, row,
};

use super::card_view::{CardView, landing_outline};
use super::drag::{DragEvent, DragState};
use super::editing::NEW_CARD_KEY;
use super::flights::SPRINGY;
use super::metrics::{CARD_GAP, CARD_INSET, LIST_BOTTOM, LIST_TOP};
use super::model::{BoardCard, BoardColumn, BoardEvent, ColumnLook, ColumnPress, Id};
use super::stack::Stack;
use super::state::{BoardKey, BoardState, list_key};
use super::view::{Wiring, edge_scroll, is_dragging, scroll_handler};
use crate::effects::done_spark;
use crate::theme::Theme;
use crate::tokens::{Platform, REGULAR, SEMIBOLD, TypeRole, radius};
use crate::ui::icons::{self, glyph};
use crate::ui::{Button, Field, counted, name_field};

/// A collapsed column's width. The zoom leaves it alone: its name runs down it.
const STRIP: f32 = 42.0;

pub(super) fn column<S: 'static>(
    wiring: &Wiring<S>,
    state: &BoardState,
    column: &BoardColumn,
) -> El {
    let theme = &*wiring.theme;
    let p = &theme.p;
    let look = (wiring.looks)(&column.id);
    let gap = state.gap(&column.id);
    let held = !matches!(state.drag(), DragState::Settling { .. });
    let targeted = gap.is_some() && held;
    let (width, border) = if targeted {
        (1.25, p.focus_ring)
    } else {
        (1.0, p.hairline)
    };
    let collapsed = state.is_collapsed(&column.id);
    let wash = look.tint.map(|tint| {
        let fade = [(0.0, tint.faded(0.24)), (1.0, tint.faded(0.0))];
        el().absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .fill(tint.faded(0.07))
            .child(
                el().w_full()
                    .h(180.0)
                    .linear_gradient(std::f32::consts::PI, fade),
            )
    });
    let mut shell = col()
        .key(format!("column-{}", column.id))
        .w(self::width(wiring, state, &column.id))
        .shrink_by(0.0)
        .h_full()
        .radius(radius::LG)
        .clip_soft(0.0)
        .fill(p.column.color())
        .border(width, border.color())
        .children(wash);
    shell = if collapsed {
        shell.child(strip(wiring, state, column, look))
    } else {
        shell
            .child(header(wiring, state, column, look))
            .child(list(wiring, state, column, look, gap))
    };
    if theme.t.platform == Platform::IPhone {
        shell = shell.scroll_snap_align_xy(ScrollSnapAlign::Start, ScrollSnapAlign::None);
    }
    shell
}

pub(super) fn width<S: 'static>(wiring: &Wiring<S>, state: &BoardState, column: &str) -> f32 {
    if state.is_collapsed(column) {
        STRIP
    } else {
        wiring.column_width()
    }
}

/// The column's colour. In a Done column it sparks for each card that arrives.
fn dot(theme: &Theme, state: &BoardState, column: &BoardColumn, look: ColumnLook) -> El {
    let dot = el().size(7.0, 7.0).radius(3.5).fill(column.color);
    if look.done {
        done_spark(theme, dot, state.flights.arrivals(&column.id))
    } else {
        dot
    }
}

fn header<S: 'static>(
    wiring: &Wiring<S>,
    state: &BoardState,
    column: &BoardColumn,
    look: ColumnLook,
) -> El {
    let theme = &*wiring.theme;
    let p = &theme.p;
    let dot = dot(theme, state, column, look);
    let block = if wiring.has_controls() {
        let label = format!("Change {} color", column.title);
        let button = el()
            .key(format!("{}-color", column.id))
            .role("button")
            .label(label)
            .help("Change column color")
            .padding(2.0)
            .radius(radius::SM);
        theme
            .ring(button)
            .focusable(true)
            .press_on_return()
            .on_press(wiring.column_press(&column.id, ColumnPress::Color))
            .child(dot)
    } else {
        dot
    };
    let editing = state.editing.column(&column.id);
    let field = editing.and_then(|name| {
        let (access, named, id) = (wiring.access, wiring.clone(), column.id.clone());
        name_field(
            theme,
            name,
            ("Column name", 1),
            move |s| access(s)?.editing.name_mut(),
            move |s, name, tx| {
                let column = id.clone();
                named.send(s, BoardEvent::ColumnNamed { column, name }, tx);
            },
        )
    });
    let name = field.map_or_else(
        || {
            theme
                .strong(&*column.title, TypeRole::Body, p.text)
                .shrink()
                .min_w(0.0)
                .truncate()
        },
        |field| el().grow(1.0).min_w(0.0).child(field),
    );
    let tool = |icon, help: &str, part: &str| {
        Button::icon(icon, help).key(format!("{}-{part}", column.id))
    };
    let tools = wiring.has_controls().then(|| {
        let (rename, id) = (wiring.clone(), column.id.clone());
        let pencil = (look.renames && editing.is_none()).then(|| {
            let button = tool(&icons::PENCIL, "Rename column", "rename");
            let button = button.on_press(move |s: &mut S, tx| {
                rename.run(s, tx, |board, tx| {
                    board.begin_column_name(&id, tx);
                    None
                });
            });
            button.build(theme).group_opacity(0.0, 1.0)
        });
        row()
            .shrink_by(0.0)
            .gap(7.0)
            .children(pencil)
            .child(
                tool(&icons::PLUS, "Add to column", "add")
                    .on_press(wiring.column_press(&column.id, ColumnPress::Add))
                    .build(theme),
            )
            .child(
                tool(&icons::COLUMN_NARROW, "Collapse column", "collapse")
                    .on_press(wiring.column_press(&column.id, ColumnPress::Collapse(true)))
                    .build(theme),
            )
    });
    row()
        .w_full()
        .hover_group()
        .gap(7.0)
        .px(12.0)
        .pt(13.0)
        .pb(6.0)
        .center_y()
        .child(block)
        .child(name)
        .child(
            theme
                .text(column.cards.len().to_string(), TypeRole::Mono, p.text_faint)
                .a11y_hidden(),
        )
        .child(el().grow(1.0))
        .children(tools)
}

/// A column out of the way: its name runs down a strip.
fn strip<S: 'static>(
    wiring: &Wiring<S>,
    state: &BoardState,
    column: &BoardColumn,
    look: ColumnLook,
) -> El {
    let theme = &*wiring.theme;
    let p = &theme.p;
    let widen = wiring.on_event.as_ref().map(|_| {
        Button::icon(&icons::COLUMN_WIDEN, format!("Expand {}", column.title))
            .help("Expand column")
            .key(format!("{}-collapse", column.id))
            .on_press(wiring.column_press(&column.id, ColumnPress::Collapse(false)))
            .build(theme)
    });
    let count = theme.t.font_weight(TypeRole::Mono, SEMIBOLD);
    let name = theme.strong(&*column.title, TypeRole::Body, p.text);
    col()
        .w_full()
        .h_full()
        .pt(12.0)
        .gap(10.0)
        .items_center()
        .children(widen)
        .child(dot(theme, state, column, look))
        .child(theme.styled(column.cards.len().to_string(), count, p.text_dim))
        .child(
            row()
                .size(18.0, 140.0)
                .center()
                .child(name.shrink_by(0.0).rotate(std::f32::consts::FRAC_PI_2)),
        )
        .cursor(Cursor::Pointer)
        .on_press(wiring.column_press(&column.id, ColumnPress::Collapse(false)))
}

/// A column's scroll view: the cards, the gap where a held one will land, and the way to add one.
fn list<S: 'static>(
    wiring: &Wiring<S>,
    state: &BoardState,
    column: &BoardColumn,
    look: ColumnLook,
    gap: Option<usize>,
) -> El {
    let theme = &wiring.theme;
    let width = wiring.column_width() - 2.0 * CARD_INSET;
    let stack = state.stack(&column.id).cloned().unwrap_or_default();
    let hole = state.hole(&column.id);
    // A settling card is back in the column; its outline shows where, but nothing has to make room.
    let opens = gap.filter(|_| !matches!(state.drag(), DragState::Settling { .. }));
    let pitch = state.pitch();
    // Cards the claw is still coming for keep their place here until it lifts them.
    let leaving: Vec<(usize, f32)> = state
        .flights
        .gaps(&column.id, &column.cards)
        .map(|(index, height)| (index, height + CARD_GAP))
        .collect();
    let empty = column.cards.is_empty() && gap.is_none() && leaving.is_empty();
    let height = stack.height(hole)
        + if opens.is_some() { pitch } else { 0.0 }
        + leaving.iter().map(|(_, room)| room).sum::<f32>();
    let outline = gap.map(|index| {
        landing_outline(theme, width, pitch - CARD_GAP)
            .key(format!("gap-{index}"))
            .absolute(0.0, stack.slot_top(index, hole))
    });

    let (floating, ring) = (state.floating().cloned(), state.ringed().cloned());
    let carried: Vec<_> = column
        .cards
        .iter()
        .filter(|card| state.flights.is_carrying(&card.id))
        .map(|card| card.id.clone())
        .collect();
    let editing = state.editing.clone();
    let (cards, keys, heights) = (
        column.cards.clone(),
        column.cards.clone(),
        column.cards.clone(),
    );
    let (shown, wires) = (column.clone(), wiring.clone());
    // A last row of no height, with another key whenever a card has another height. Rune puts off reading the heights
    // out of sight in a long list for as long as its keys stay the same, which left the cards in sight out of place.
    let end = format!("end-{}-{}", column.id, stack.version());
    let rows = col()
        .key(format!("rows-{}", column.id))
        .w_full()
        .gap(CARD_GAP)
        .growth(GrowthSpec::default())
        .virtual_rows_key_with(
            cards.len() + 1,
            100.0,
            move |_: &S, i, emit| match keys.get(i) {
                Some(card) => emit(&card.id),
                None => emit(&end),
            },
            move |_: &S, i| {
                let Some(each) = cards.get(i) else {
                    return el().a11y_hidden();
                };
                let hidden = floating.as_ref() == Some(&each.id);
                let face = if hidden {
                    // It keeps its room and its handlers: the drag is its own, and it can be caught again as it lands.
                    el().w(width).h(each.height)
                } else if carried.contains(&each.id) {
                    landing_outline(&wires.theme, width, each.height)
                } else {
                    let face = wires.face(each);
                    let editor = editing
                        .title(&each.id)
                        .and_then(|name| title_editor(&wires, each, name));
                    CardView::new(&each.id, &face)
                        .height(each.height)
                        .selected(wires.selected.as_ref() == Some(&each.id))
                        .ringed(ring.as_ref() == Some(&each.id))
                        .lively(wires.lively)
                        .enlarged(wires.enlarged.as_ref() == Some(&shown.id))
                        .tint(look.tint)
                        .status(shown.color)
                        .editor(editor)
                        .wired(wires.card_press())
                        .build(&wires.theme, width)
                };
                let room: f32 = leaving
                    .iter()
                    .filter(|(above, _)| *above <= i)
                    .map(|(_, room)| room)
                    .sum();
                let shift = if hidden {
                    0.0
                } else {
                    Stack::shift(i, hole, opens, pitch) + room
                };
                card(face, &wires, &shown, i)
                    .offset(0.0, shift)
                    .offset_motion(SPRINGY)
            },
        )
        .virtual_row_heights(move |_: &S, i| heights.get(i).map_or(0.0, |card| card.height))
        .virtual_rows_version(stack.version())
        .virtual_row_heights_version(stack.version());
    let content = col()
        .w_full()
        .pt(LIST_TOP)
        .pb(LIST_BOTTOM)
        .px(CARD_INSET)
        .child(
            el().key("stack")
                .w_full()
                .h(height)
                .shrink_by(0.0)
                .children(outline)
                .child(rows),
        )
        .children(empty.then(|| no_cards(theme, &wiring.empty)))
        .children(
            wiring
                .has_controls()
                .then(|| foot(wiring, state, column, look)),
        );
    let mut list = col()
        .key(list_key(&column.id))
        .role("list")
        .label(format!(
            "{}, {}",
            column.title,
            counted(column.cards.len(), "card")
        ))
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        // Every height is known, so nothing above the view changes size under it.
        .no_scroll_anchor()
        .scroll_drag_auto_scroll(edge_scroll(is_dragging(state)))
        .on_scroll_offset_state(scroll_handler(wiring, Some(column.id.clone()), 1))
        .child(content);
    if let Some(probe) = state.frames.probe(&column.id) {
        list = list.drawn_rect_into(&probe.list);
    }
    list
}

fn no_cards(theme: &Theme, text: &str) -> El {
    let p = &theme.p;
    let hint = row()
        .w_full()
        .center()
        .py(18.0)
        .radius(radius::LG)
        .border(1.0, p.hairline.color())
        .border_dash(4.0, 4.0)
        .child(theme.text(text, TypeRole::Meta, p.text_faint));
    col().key("no-cards").w_full().pb(CARD_GAP).child(hint)
}

/// "Add card", or the field for its title.
fn foot<S: 'static>(
    wiring: &Wiring<S>,
    state: &BoardState,
    column: &BoardColumn,
    look: ColumnLook,
) -> El {
    let theme = &*wiring.theme;
    let p = &theme.p;
    if let Some(title) = state.editing.new_card(&column.id) {
        let access = wiring.access;
        let (add, leave) = (wiring.clone(), wiring.clone());
        return Field::new("Card title", title)
            .placeholder("Card title")
            .key(NEW_CARD_KEY)
            .lines(1, 4)
            .padding(10.0, 10.0)
            .fill(p.card)
            .on_optional_edit(move |s: &mut S| access(s)?.editing.new_card_mut())
            .on_submit(move |s: &mut S, tx| {
                let typed = (add.access)(s).and_then(BoardState::take_new_card);
                if let Some((column, title)) = typed {
                    add.send(s, BoardEvent::CardAdded { column, title }, tx);
                }
            })
            .on_escape(move |s: &mut S, _| {
                if let Some(board) = access(s) {
                    board.cancel_editing();
                }
            })
            .on_focus_lost(move |s: &mut S, _| {
                if let Some(board) = (leave.access)(s) {
                    board.leave_new_card();
                }
            })
            .build(theme);
    }
    let (begin, id) = (wiring.clone(), column.id.clone());
    let button = row()
        .key(format!("{}-new-card", column.id))
        .role("button")
        .label(format!("Add card to {}", column.title))
        .hover_group()
        .grow(1.0)
        .center_y()
        .gap(6.0)
        .pl(10.0)
        .py(7.0)
        .radius(radius::MD);
    let button = theme
        .ring(button)
        .focusable(true)
        .press_on_return()
        .on_press(move |s: &mut S, tx: &mut Tx| {
            begin.run(s, tx, |board, tx| {
                board.begin_new_card(&id, tx);
                None
            });
        })
        .child(glyph(theme, &icons::PLUS, TypeRole::Meta, p.text_faint).group_color(p.text.color()))
        .child(
            theme
                .styled(
                    "Add card",
                    theme.t.font_weight(TypeRole::Body, REGULAR),
                    p.text_faint,
                )
                .group_color(p.text.color()),
        );
    let import = look.imports.then(|| {
        Button::icon(&icons::SQUARE_DOWN, "Import from Linear…")
            .key(format!("{}-import", column.id))
            .on_press(wiring.column_press(&column.id, ColumnPress::Import))
            .build(theme)
    });
    row()
        .w_full()
        .center_y()
        .pr(4.0)
        .radius(radius::MD)
        .hover_fill(p.ink().faded(0.05))
        .child(button)
        .children(import)
}

fn title_editor<S: 'static>(
    wiring: &Wiring<S>,
    card: &BoardCard,
    name: &crate::ui::InlineName,
) -> Option<El> {
    let (access, named, id) = (wiring.access, wiring.clone(), card.id.clone());
    name_field(
        &wiring.theme,
        name,
        ("Card title", 4),
        move |s| access(s)?.editing.name_mut(),
        move |s, title, tx| {
            let card = id.clone();
            named.send(s, BoardEvent::CardNamed { card, title }, tx);
        },
    )
}

/// Drags the card and opens it. A mouse picks it up as soon as it moves; a finger that moves scrolls, so on an iPhone
/// (`touch`) the card has to be held first.
fn held_by_hand<S: 'static>(face: El, wiring: &Wiring<S>, card: &Id, touch: bool) -> El {
    let (drag, id) = (wiring.clone(), card.clone());
    let dragged = move |s: &mut S, d: &mut Drag, tx: &mut Tx| {
        let mut clicked = false;
        drag.run(s, tx, |board, tx| match d.phase {
            Phase::Down => {
                board.pointer_down(&id, d.window_point(), [d.x, d.y], tx);
                if touch && matches!(board.drag(), DragState::Pressed(_)) {
                    // It has been held already: it comes up now, not once the finger moves.
                    board.dispatch(DragEvent::Start, tx);
                    tx.haptic(Haptic::Impact(ImpactStrength::Medium));
                }
                None
            }
            Phase::Move => {
                board.pointer_moved(d.window_point(), tx);
                None
            }
            Phase::Up => {
                clicked = !d.cancelled() && matches!(board.drag(), DragState::Pressed(_));
                board.pointer_up(d.cancelled(), tx)
            }
        });
        if clicked {
            drag.open(s, &id, tx);
        }
    };
    if !touch {
        return face.on_drag(dragged);
    }
    let (open, id) = (wiring.clone(), card.clone());
    face.on_long_press_drag(dragged)
        .on_press(move |s: &mut S, tx: &mut Tx| open.open(s, &id, tx))
}

/// The card's row: what drags it, and what a screen reader hears and does.
fn card<S: 'static>(face: El, wiring: &Wiring<S>, column: &BoardColumn, index: usize) -> El {
    let card = &column.cards[index];
    let action = |el: El, id: &'static str, label: &'static str, key: BoardKey| {
        let (wiring, card) = (wiring.clone(), card.id.clone());
        el.a11y_action(id, label, move |s: &mut S, tx: &mut Tx| {
            wiring.run(s, tx, |board, tx| board.nudge(&card, key, tx));
        })
    };
    let spoken = wiring.face(card).spoken();
    let label = if spoken.is_empty() {
        format!("{}, {}", card.title, column.title)
    } else {
        format!("{}, {}, {spoken}", card.title, column.title)
    };
    let touch = wiring.theme.t.platform == Platform::IPhone;
    let pick_up = if touch {
        "Touch and hold to pick up"
    } else {
        "Press Space to pick up"
    };
    let face = held_by_hand(face.key(&*card.id), wiring, &card.id, touch)
        .role("listitem")
        .role_description("card")
        .label(label)
        .description(pick_up)
        .position_in_set(index + 1, column.cards.len())
        .transition(Transition::none());
    let face = action(face, "up", "Move up", BoardKey::Up);
    let face = action(face, "down", "Move down", BoardKey::Down);
    let face = action(face, "left", "Move to the previous column", BoardKey::Left);
    let face = action(face, "right", "Move to the next column", BoardKey::Right);
    if wiring.on_event.is_none() {
        return face;
    }
    let (open, id) = (wiring.clone(), card.id.clone());
    face.a11y_action("open", "Open", move |s: &mut S, tx: &mut Tx| {
        open.open(s, &id, tx);
    })
}
