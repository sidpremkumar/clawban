//! Keeping a board and Linear the same, both ways.
//!
//! One pass over a board, off the UI thread:
//! 1. [`columns::reconcile`] makes the columns mirror the team's workflow states.
//! 2. [`plan`] compares the cards, Linear's issues and the [`Snapshot`] of what both agreed on last, and lists what to
//!    do. It does no I/O.
//! 3. [`execute`] makes the changes in Linear.
//! 4. [`apply`] brings the cards and the snapshot up to date, leaving edits made meanwhile for the next pass.
//!
//! [`schedule`] says when.

mod apply;
pub mod columns;
mod execute;
mod plan;
pub mod schedule;

use std::collections::BTreeMap;

use clawban_domain::card::Priority;
use clawban_domain::ids::{LinearIssueId, LinearStateId};
use serde::{Deserialize, Serialize};

use super::dates::Day;

pub use apply::{Applied, World, apply};
pub use execute::{Executed, Outcome, execute};
pub use plan::{CardRef, Change, Local, Op, Plan, plan};

/// The fields that sync both ways.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IssueFields {
    pub title: String,
    pub description: String,
    pub priority: Priority,
    pub due: Option<Day>,
    /// `None` when it wasn't known.
    pub state: Option<LinearStateId>,
}

/// What a board's cards and their issues agreed on after the last pass. Kept with the board; losing it only means the
/// next pass can't tell which side changed, and the card wins.
pub type Snapshot = BTreeMap<LinearIssueId, IssueFields>;

/// One of [`IssueFields`], by name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Field {
    Title,
    Description,
    Priority,
    Due,
    State,
}

/// A field with a value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FieldValue {
    Title(String),
    Description(String),
    Priority(Priority),
    Due(Option<Day>),
    State(LinearStateId),
}

impl Field {
    /// Every field.
    pub const ALL: [Self; 5] = [
        Self::Title,
        Self::Description,
        Self::Priority,
        Self::Due,
        Self::State,
    ];

    /// "title", "due date".
    pub const fn label(self) -> &'static str {
        match self {
            Self::Title => "title",
            Self::Description => "description",
            Self::Priority => "priority",
            Self::Due => "due date",
            Self::State => "state",
        }
    }
}

impl FieldValue {
    /// Which field it is.
    pub const fn field(&self) -> Field {
        match self {
            Self::Title(_) => Field::Title,
            Self::Description(_) => Field::Description,
            Self::Priority(_) => Field::Priority,
            Self::Due(_) => Field::Due,
            Self::State(_) => Field::State,
        }
    }
}

impl IssueFields {
    /// The field's value; `None` for a state that isn't known.
    pub fn get(&self, field: Field) -> Option<FieldValue> {
        Some(match field {
            Field::Title => FieldValue::Title(self.title.clone()),
            Field::Description => FieldValue::Description(self.description.clone()),
            Field::Priority => FieldValue::Priority(self.priority),
            Field::Due => FieldValue::Due(self.due),
            Field::State => FieldValue::State(self.state.clone()?),
        })
    }

    /// Sets one field.
    pub fn set(&mut self, value: FieldValue) {
        match value {
            FieldValue::Title(title) => self.title = title,
            FieldValue::Description(description) => self.description = description,
            FieldValue::Priority(priority) => self.priority = priority,
            FieldValue::Due(due) => self.due = due,
            FieldValue::State(state) => self.state = Some(state),
        }
    }
}

#[cfg(test)]
mod fixtures;
#[cfg(test)]
#[path = "property_tests.rs"]
mod property_tests;
#[cfg(test)]
#[path = "sync_tests.rs"]
mod tests;
