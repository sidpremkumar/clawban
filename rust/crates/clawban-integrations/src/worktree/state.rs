//! What a worktree goes through, and what has to be done at each step.
//!
//! [`State::step`] is the only way from one state to the next, and [`Effect::Delete`] comes out of it in one place: the
//! answer [`Checked::Safe`] to a check that was asked for by a confirmed removal.

/// Where a worktree is in its life.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    /// Being made. Its branch may already have been renamed once because the name was taken.
    Creating {
        is_renamed: bool,
    },
    /// There, and nobody is in it.
    Ready,
    /// A program has something in it open.
    InUse,
    /// On its way out: being checked, or being deleted once `is_checked`.
    Sweeping {
        is_checked: bool,
    },
    Removed,
    /// Making or deleting it failed. Holds why.
    Failed(String),
}

/// What a check of a worktree came to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Checked {
    Safe,
    Occupied,
    /// It would lose work, or isn't Clawban's to remove.
    Unsafe,
}

/// Something that happened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Created,
    /// There is a branch with that name.
    BranchTaken(String),
    CreateFailed(String),
    /// A program opened something in it.
    Entered,
    /// The last program left.
    Left,
    RemovalConfirmed,
    Checked(Checked),
    Deleted,
    DeleteFailed(String),
}

/// Something to do. Each one answers with an [`Event`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    Create { with_suffix: bool },
    Check,
    Delete,
}

/// The event can't happen in that state.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("a worktree that is {state} can't take {event:?}")]
pub struct IllegalStep {
    state: State,
    event: Event,
}

impl std::fmt::Display for State {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Creating { .. } => "creating",
            Self::Ready => "ready",
            Self::InUse => "in use",
            Self::Sweeping { .. } => "sweeping",
            Self::Removed => "removed",
            Self::Failed(_) => "failed",
        })
    }
}

impl State {
    /// A new worktree, and the first thing to do.
    pub fn start() -> (Self, Vec<Effect>) {
        let effects = vec![Effect::Create { with_suffix: false }];
        (Self::Creating { is_renamed: false }, effects)
    }

    /// The state after `event`, and what to do now.
    pub fn step(self, event: Event) -> Result<(Self, Vec<Effect>), IllegalStep> {
        let next = match (&self, &event) {
            (Self::Creating { .. }, Event::Created) => (Self::Ready, None),
            (Self::Creating { is_renamed: false }, Event::BranchTaken(_)) => (
                Self::Creating { is_renamed: true },
                Some(Effect::Create { with_suffix: true }),
            ),
            (Self::Creating { .. }, Event::BranchTaken(why) | Event::CreateFailed(why)) => {
                (Self::Failed(why.clone()), None)
            }
            (Self::Ready | Self::InUse, Event::Entered) => (Self::InUse, None),
            (Self::Ready | Self::InUse, Event::Left) => (Self::Ready, None),
            (Self::Ready | Self::InUse | Self::Failed(_), Event::RemovalConfirmed) => {
                (Self::Sweeping { is_checked: false }, Some(Effect::Check))
            }
            (Self::Sweeping { is_checked: false }, Event::Checked(checked)) => match checked {
                Checked::Safe => (Self::Sweeping { is_checked: true }, Some(Effect::Delete)),
                Checked::Occupied => (Self::InUse, None),
                Checked::Unsafe => (Self::Ready, None),
            },
            (Self::Sweeping { is_checked: true }, Event::Deleted) => (Self::Removed, None),
            (Self::Sweeping { is_checked: true }, Event::DeleteFailed(why)) => {
                (Self::Failed(why.clone()), None)
            }
            _ => return Err(IllegalStep { state: self, event }),
        };
        Ok((next.0, next.1.into_iter().collect()))
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    fn events() -> impl Strategy<Value = Event> {
        prop_oneof![
            Just(Event::Created),
            Just(Event::BranchTaken("taken".into())),
            Just(Event::CreateFailed("no".into())),
            Just(Event::Entered),
            Just(Event::Left),
            Just(Event::RemovalConfirmed),
            Just(Event::Checked(Checked::Safe)),
            Just(Event::Checked(Checked::Occupied)),
            Just(Event::Checked(Checked::Unsafe)),
            Just(Event::Deleted),
            Just(Event::DeleteFailed("no".into())),
        ]
    }

    proptest! {
        #[test]
        fn nothing_is_deleted_without_a_confirmation_and_a_check(
            events in proptest::collection::vec(events(), 0..40),
        ) {
            let (mut state, _) = State::start();
            let mut before: Vec<Event> = Vec::new();
            for event in events {
                let Ok((next, effects)) = state.clone().step(event.clone()) else {
                    continue;
                };
                before.push(event);
                if effects.contains(&Effect::Delete) {
                    let last_two = &before[before.len() - 2..];
                    prop_assert_eq!(last_two, [Event::RemovalConfirmed, Event::Checked(Checked::Safe)]);
                }
                prop_assert_ne!(&state, &State::Removed, "nothing follows a removal");
                state = next;
            }
        }
    }

    #[test]
    fn a_taken_name_is_tried_once_more() {
        let taken = || Event::BranchTaken("taken".into());
        let (state, effects) = State::start().0.step(taken()).unwrap();
        assert_eq!(effects, [Effect::Create { with_suffix: true }]);
        assert_eq!(
            state.clone().step(Event::Created),
            Ok((State::Ready, vec![]))
        );
        assert_eq!(
            state.step(taken()),
            Ok((State::Failed("taken".into()), vec![]))
        );
    }

    #[test]
    fn a_refused_removal_leaves_the_worktree_as_it_was() {
        let sweeping = || State::InUse.step(Event::RemovalConfirmed).unwrap().0;
        let after = |checked| sweeping().step(Event::Checked(checked)).unwrap();
        assert_eq!(after(Checked::Occupied), (State::InUse, vec![]));
        assert_eq!(after(Checked::Unsafe), (State::Ready, vec![]));
        assert!(sweeping().step(Event::Deleted).is_err());
        let error = State::Removed.step(Event::RemovalConfirmed).unwrap_err();
        assert_eq!(
            error.to_string(),
            "a worktree that is removed can't take RemovalConfirmed"
        );
    }
}
