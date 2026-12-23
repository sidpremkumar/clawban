//! What floats over the columns: the card in a hand, and the cards the app's claw carries.

use rune::machine::Attempt;
use rune::{AnimExt, El, Spring, Transition, el};

use super::card_view::{CardView, Carried};
use super::claw::PIVOT_ABOVE;
use super::drag::DragState;
use super::flights::{self, SPRINGY};
use super::model::BoardCard;
use super::state::BoardState;
use super::view::Wiring;

// The springs of `BoardDragController`.
const SETTLE: Spring = Spring::from_response(0.26, 0.82);
const LEAN: Spring = Spring::from_response(0.28, 0.7);
const SWING_BACK: Spring = Spring::from_response(0.6, 0.32);

/// Where a hanging card turns: the top of the claw's cable.
fn pivot(card: &BoardCard) -> f32 {
    -PIVOT_ABOVE / card.height.max(1.0)
}

/// The shadow of a card in the air, or one coming down.
fn shadow<S: 'static>(wiring: &Wiring<S>, lifted: bool, card: El) -> El {
    let (drop, blur, alpha) = if lifted {
        (16.0, 48.0, 0.6)
    } else {
        (1.0, 6.0, 0.25)
    };
    let shade = wiring.theme.p.shadow(alpha);
    card.radius(9.0).shadow(drop, blur, shade)
}

/// The card in hand, over everything: it follows the pointer, leans with its speed and springs into its slot.
pub(super) fn in_hand<S: 'static>(
    wiring: &Wiring<S>,
    state: &BoardState,
    reduced_motion: bool,
) -> Option<El> {
    let id = state.floating()?;
    let carry = &state.carry;
    let held = carry.card.as_ref().filter(|card| card.id == *id)?;
    let settling = match state.drag() {
        DragState::Settling { attempt, .. } => Some(*attempt),
        _ => None,
    };
    let (travel, lean) = match (settling, carry.resting) {
        (Some(_), _) => (SETTLE, SETTLE),
        (None, true) => (SPRINGY, SWING_BACK),
        (None, false) => (SPRINGY, LEAN),
    };
    // The scale changes on every landing, however short the way, so its end is the landing's end.
    let scale = match settling {
        Some(attempt) => carry
            .scale
            .smooth_with(SETTLE.completion(u64::from(attempt.0))),
        None => carry.scale.smooth(SPRINGY),
    };
    let (done, grips) = (wiring.clone(), wiring.clone());
    let face = wiring.face(held);
    let card = CardView::<S>::new(&held.id, &face)
        .height(held.height)
        .selected(wiring.selected.as_ref() == Some(id))
        .carried(Carried {
            grip: &carry.grip,
            held: carry.gripped,
            hoist: None,
            empty: false,
        })
        .build(&wiring.theme, carry.width);
    let card = shadow(wiring, settling.is_none(), card)
        .live_scale(scale)
        .on_mount(move |s: &mut S, tx| {
            grips.run(s, tx, |board, tx| {
                board.grip(tx);
                None
            });
        })
        .on_anim_complete(move |s: &mut S, token, _, tx| {
            let Ok(attempt) = u32::try_from(token) else {
                return;
            };
            done.run(s, tx, |board, tx| {
                board.settled(Attempt(attempt), tx);
                None
            });
        });
    let mut hanging = el().origin(0.5, pivot(held)).child(card);
    if !reduced_motion {
        hanging = hanging.live_rotation(carry.tilt.smooth(lean));
    }
    Some(
        el().key("floating-card")
            .absolute(0.0, 0.0)
            .live_offset(carry.origin.smooth(travel))
            .transition(Transition::none())
            .a11y_hidden()
            .hover_passes_below()
            .wheel_passes_below()
            .child(hanging),
    )
}

/// The cards the app moved, each in its own claw. The board clips them: its top edge is where the cables come from.
pub(super) fn in_flight<S: 'static>(wiring: &Wiring<S>, state: &BoardState) -> Vec<El> {
    state
        .flights
        .iter()
        .filter(|flight| flight.shown)
        .map(|flight| flying(wiring, flight))
        .collect()
}

fn flying<S: 'static>(wiring: &Wiring<S>, flight: &flights::Carried) -> El {
    let card = &flight.card;
    let paces = flight.paces;
    let face = wiring.face(card);
    let view = CardView::<S>::new(&card.id, &face)
        .height(card.height)
        .carried(Carried {
            grip: &flight.grip,
            held: flight.held,
            hoist: Some((&flight.reach, paces.reach)),
            empty: flight.landed || flight.vanishing,
        })
        .build(&wiring.theme, flight.width);
    let view = if flight.landed || flight.vanishing {
        view
    } else {
        shadow(wiring, flight.lifted, view)
    };
    let hanging = el()
        .origin(0.5, pivot(card))
        .live_rotation(flight.tilt.smooth_with(paces.tilt))
        .child(view.live_scale(flight.scale.smooth(SPRINGY)));
    el().key(format!("flight-{}", card.id))
        .absolute(0.0, 0.0)
        .live_offset(flight.x.smooth_with(paces.x))
        .transition(Transition::none())
        .a11y_hidden()
        .hover_passes_below()
        .wheel_passes_below()
        .child(
            el().live_offset(flight.y.smooth_with(paces.y))
                .child(hanging),
        )
}
