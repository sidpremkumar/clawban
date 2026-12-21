//! The drag as a state machine: what is happening, and what each event asks for.
//!
//! Positions and springs live outside it. The caller finds the slot under the card, sends it in, and carries out the
//! effects, so every rule about when a card moves can be tested without a window.

use rune::machine::{Attempt, Effects};

use super::model::{CardMove, Id, Slot};

/// The card in hand and where it came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Held {
    pub card: Id,
    pub from: Slot,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum DragState {
    #[default]
    Idle,
    /// The pointer is down on a card but hasn't travelled far enough to lift it.
    Pressed(Held),
    /// The card follows the pointer. No `target`: it is over nothing, and a drop puts it back.
    Dragging { held: Held, target: Option<Slot> },
    /// Picked up with the keyboard. It always has somewhere to go.
    Lifted { held: Held, target: Slot },
    /// Let go: the floating copy springs into `at`, where the card already is.
    Settling {
        card: Id,
        at: Slot,
        attempt: Attempt,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DragEvent {
    Press(Held),
    /// The pressed pointer travelled past the threshold.
    Start,
    /// The pointer or the columns under it moved; `target` is the slot under the card now.
    Move {
        target: Option<Slot>,
    },
    /// Picked up with the keyboard.
    Lift(Held),
    /// An arrow key while lifted.
    Step {
        target: Slot,
    },
    /// Let go: the pointer came up, or Space.
    Drop {
        attempt: Attempt,
    },
    /// Escape, or the system took the pointer away.
    Cancel {
        attempt: Attempt,
    },
    /// The floating copy came to rest.
    Settled {
        attempt: Attempt,
    },
    /// Someone else moved or removed the card while it was held or landing.
    Lost,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DragEffect {
    /// Show the floating copy where the card is.
    PickUp,
    /// The gap moved: slide the cards aside.
    Retarget,
    /// Move the card in the data.
    Commit(CardMove),
    /// Spring the floating copy into place, then send `Settled` with this attempt.
    Settle(Attempt),
    /// Tell a screen reader.
    Announce(Announcement),
}

/// What a screen reader is told. Keyboard moves only: a pointer drag announces its drop.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Announcement {
    Lifted(Slot),
    Over(Slot),
    Dropped(Slot),
    Returned(Slot),
}

/// Applies `event`. Events that mean nothing in this state change nothing.
pub fn step(state: &mut DragState, event: DragEvent) -> Effects<DragEffect> {
    use DragEvent as E;
    use DragState as S;
    match (std::mem::take(state), event) {
        // Pressing a card while another still settles ends the settling: its data already moved.
        (S::Idle | S::Settling { .. }, E::Press(held)) => {
            *state = S::Pressed(held);
            Effects::none()
        }
        (S::Pressed(held), E::Start) => {
            let target = Some(held.from.clone());
            *state = S::Dragging { held, target };
            Effects::one(DragEffect::PickUp)
        }
        (S::Pressed(_), E::Drop { .. } | E::Cancel { .. }) => Effects::none(),
        (S::Dragging { held, target: old }, E::Move { target }) => {
            let moved = old != target;
            *state = S::Dragging { held, target };
            if moved {
                Effects::one(DragEffect::Retarget)
            } else {
                Effects::none()
            }
        }
        (S::Idle | S::Settling { .. }, E::Lift(held)) => {
            let target = held.from.clone();
            *state = S::Lifted {
                held,
                target: target.clone(),
            };
            Effects::two(
                DragEffect::PickUp,
                DragEffect::Announce(Announcement::Lifted(target)),
            )
        }
        (S::Lifted { held, target: old }, E::Step { target }) => {
            let moved = old != target;
            *state = S::Lifted {
                held,
                target: target.clone(),
            };
            if moved {
                Effects::two(
                    DragEffect::Retarget,
                    DragEffect::Announce(Announcement::Over(target)),
                )
            } else {
                Effects::none()
            }
        }
        (
            S::Dragging {
                held,
                target: Some(to),
            }
            | S::Lifted { held, target: to },
            E::Drop { attempt },
        ) => land(state, held, to, attempt),
        (S::Dragging { held, target: None }, E::Drop { attempt })
        | (S::Dragging { held, .. } | S::Lifted { held, .. }, E::Cancel { attempt }) => {
            let home = held.from.clone();
            land(state, held, home, attempt)
        }
        (
            S::Settling {
                attempt: current, ..
            },
            E::Settled { attempt },
        ) if current == attempt => Effects::none(),
        (_, E::Lost) => Effects::none(),
        (same, _) => {
            *state = same;
            Effects::none()
        }
    }
}

fn land(state: &mut DragState, held: Held, to: Slot, attempt: Attempt) -> Effects<DragEffect> {
    let Held { card, from } = held;
    *state = DragState::Settling {
        card: card.clone(),
        at: to.clone(),
        attempt,
    };
    let mut effects = Effects::none();
    if from == to {
        effects.push(DragEffect::Settle(attempt));
        effects.push(DragEffect::Announce(Announcement::Returned(to)));
    } else {
        effects.push(DragEffect::Commit(CardMove {
            card,
            from,
            to: to.clone(),
        }));
        effects.push(DragEffect::Settle(attempt));
        effects.push(DragEffect::Announce(Announcement::Dropped(to)));
    }
    effects
}

#[cfg(test)]
mod tests {
    use super::*;

    const ONE: Attempt = Attempt(1);

    fn slot(column: &str, index: usize) -> Slot {
        Slot::new(column, index)
    }

    fn held() -> Held {
        Held {
            card: "card".into(),
            from: slot("todo", 2),
        }
    }

    /// Runs `events` from idle and returns the state and the last event's effects.
    fn run(events: impl IntoIterator<Item = DragEvent>) -> (DragState, Vec<DragEffect>) {
        let mut state = DragState::default();
        let mut effects = Vec::new();
        for event in events {
            effects = step(&mut state, event).into_iter().collect();
        }
        (state, effects)
    }

    fn drag_to(target: Option<Slot>) -> [DragEvent; 3] {
        [
            DragEvent::Press(held()),
            DragEvent::Start,
            DragEvent::Move { target },
        ]
    }

    fn commit_to(to: Slot) -> Vec<DragEffect> {
        let from = held().from;
        vec![
            DragEffect::Commit(CardMove {
                card: "card".into(),
                from,
                to: to.clone(),
            }),
            DragEffect::Settle(ONE),
            DragEffect::Announce(Announcement::Dropped(to)),
        ]
    }

    fn returned() -> Vec<DragEffect> {
        vec![
            DragEffect::Settle(ONE),
            DragEffect::Announce(Announcement::Returned(slot("todo", 2))),
        ]
    }

    #[test]
    fn a_press_lifts_the_card_only_once_it_travels() {
        let (state, effects) = run([DragEvent::Press(held())]);
        assert_eq!((state, effects), (DragState::Pressed(held()), vec![]));
        let (state, effects) = run([DragEvent::Press(held()), DragEvent::Start]);
        assert_eq!(
            state,
            DragState::Dragging {
                held: held(),
                target: Some(slot("todo", 2))
            }
        );
        assert_eq!(effects, [DragEffect::PickUp]);
        // A click.
        let (state, effects) = run([DragEvent::Press(held()), DragEvent::Drop { attempt: ONE }]);
        assert_eq!((state, effects), (DragState::Idle, vec![]));
    }

    #[test]
    fn moves_across_columns_and_only_a_new_slot_retargets() {
        let (_, effects) = run(drag_to(Some(slot("done", 1))));
        assert_eq!(effects, [DragEffect::Retarget]);
        let again = DragEvent::Move {
            target: Some(slot("done", 1)),
        };
        let (state, effects) = run(drag_to(Some(slot("done", 1))).into_iter().chain([again]));
        assert_eq!(effects, []);
        assert_eq!(
            state,
            DragState::Dragging {
                held: held(),
                target: Some(slot("done", 1))
            }
        );
    }

    #[test]
    fn a_drop_commits_then_settles() {
        // In the middle, at a column's end, and into an empty column: the machine treats them alike.
        for to in [
            slot("done", 1),
            slot("done", 9),
            slot("empty", 0),
            slot("todo", 0),
        ] {
            let drop = DragEvent::Drop { attempt: ONE };
            let (state, effects) = run(drag_to(Some(to.clone())).into_iter().chain([drop]));
            assert_eq!(effects, commit_to(to.clone()));
            assert_eq!(
                state,
                DragState::Settling {
                    card: "card".into(),
                    at: to,
                    attempt: ONE
                }
            );
        }
    }

    #[test]
    fn cancelling_or_dropping_outside_puts_the_card_back() {
        let cancel = DragEvent::Cancel { attempt: ONE };
        let (state, effects) = run(drag_to(Some(slot("done", 1))).into_iter().chain([cancel]));
        assert_eq!(effects, returned());
        assert_eq!(
            state,
            DragState::Settling {
                card: "card".into(),
                at: slot("todo", 2),
                attempt: ONE
            }
        );
        let drop = DragEvent::Drop { attempt: ONE };
        assert_eq!(
            run(drag_to(None).into_iter().chain([drop.clone()])).1,
            returned()
        );
        assert_eq!(
            run(drag_to(Some(slot("todo", 2))).into_iter().chain([drop])).1,
            returned()
        );
    }

    #[test]
    fn settling_ends_with_its_own_attempt_or_a_new_press() {
        let landed = || {
            drag_to(Some(slot("done", 1)))
                .into_iter()
                .chain([DragEvent::Drop { attempt: ONE }])
        };
        let settled = |attempt| DragEvent::Settled { attempt };
        assert!(matches!(
            run(landed().chain([settled(Attempt(9))])).0,
            DragState::Settling { .. }
        ));
        assert_eq!(run(landed().chain([settled(ONE)])).0, DragState::Idle);
        let pressed = run(landed().chain([DragEvent::Press(held()), settled(ONE)])).0;
        assert_eq!(pressed, DragState::Pressed(held()));
    }

    #[test]
    fn the_keyboard_lifts_steps_drops_and_cancels_aloud() {
        let lift = || vec![DragEvent::Lift(held())];
        let (_, effects) = run(lift());
        assert_eq!(
            effects,
            [
                DragEffect::PickUp,
                DragEffect::Announce(Announcement::Lifted(slot("todo", 2)))
            ]
        );
        let mut events = lift();
        events.push(DragEvent::Step {
            target: slot("done", 1),
        });
        let (_, effects) = run(events.clone());
        assert_eq!(
            effects,
            [
                DragEffect::Retarget,
                DragEffect::Announce(Announcement::Over(slot("done", 1)))
            ]
        );
        let ended = |end| run(events.iter().cloned().chain([end])).1;
        assert_eq!(
            ended(DragEvent::Drop { attempt: ONE }),
            commit_to(slot("done", 1))
        );
        assert_eq!(ended(DragEvent::Cancel { attempt: ONE }), returned());
    }

    #[test]
    fn events_out_of_place_change_nothing() {
        let stray = [
            DragEvent::Start,
            DragEvent::Move {
                target: Some(slot("done", 0)),
            },
            DragEvent::Step {
                target: slot("done", 0),
            },
            DragEvent::Drop { attempt: ONE },
            DragEvent::Cancel { attempt: ONE },
            DragEvent::Settled { attempt: ONE },
            DragEvent::Lost,
        ];
        for event in stray {
            assert_eq!(run([event]), (DragState::Idle, vec![]));
        }
        // A second press or a lift can't take over a drag.
        let dragging = run(drag_to(Some(slot("done", 1)))).0;
        for event in [DragEvent::Press(held()), DragEvent::Lift(held())] {
            assert_eq!(
                run(drag_to(Some(slot("done", 1))).into_iter().chain([event])).0,
                dragging
            );
        }
        assert_eq!(
            run(drag_to(None).into_iter().chain([DragEvent::Lost])).0,
            DragState::Idle
        );
    }
}
