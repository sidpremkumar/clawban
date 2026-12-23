//! Any mix of edits on both sides settles in one pass, and none of the user's gets lost without a word.

use std::collections::BTreeMap;

use clawban_domain::card::Priority;
use proptest::prelude::*;

use super::fixtures::{FakeLinear, Side, issue};
use super::*;
use crate::linear::LinearError;
use crate::linear::model::Issue;

const STATES: [&str; 5] = ["s-todo", "s-prog", "s-rev", "s-done", "s-cxl"];

/// An edit on either side. Indices wrap around.
#[derive(Clone, Debug)]
enum Edit {
    Title(u8),
    Description(u8),
    Priority(u8),
    Due(Option<u8>),
    State(u8),
}

fn value(edit: &Edit) -> FieldValue {
    match edit {
        Edit::Title(n) => FieldValue::Title(format!("Title {n}")),
        Edit::Description(n) => FieldValue::Description(format!("Text {n}")),
        Edit::Priority(n) => FieldValue::Priority(Priority::ALL[usize::from(n % 5)]),
        Edit::Due(day) => {
            let day = day.map(|n| format!("2026-12-{:02}", n % 28 + 1).parse().unwrap());
            FieldValue::Due(day)
        }
        Edit::State(n) => FieldValue::State(STATES[usize::from(n % 5)].into()),
    }
}

#[derive(Clone, Debug)]
enum Step {
    Here(usize, Edit),
    There(usize, Edit),
    NewHere(u8),
    NewThere(u8),
    DeleteHere(usize),
    DeleteThere(usize),
    Pin(usize, bool),
    /// The snapshot is lost.
    Forget,
}

fn edits() -> impl Strategy<Value = Edit> {
    // Few values, so both sides often pick the same one.
    prop_oneof![
        (0..4_u8).prop_map(Edit::Title),
        (0..4_u8).prop_map(Edit::Description),
        any::<u8>().prop_map(Edit::Priority),
        proptest::option::of(0..4_u8).prop_map(Edit::Due),
        any::<u8>().prop_map(Edit::State),
    ]
}

fn steps() -> impl Strategy<Value = Vec<Step>> {
    let at = 0..6_usize;
    let step = prop_oneof![
        8 => (at.clone(), edits()).prop_map(|(i, e)| Step::Here(i, e)),
        8 => (at.clone(), edits()).prop_map(|(i, e)| Step::There(i, e)),
        1 => any::<u8>().prop_map(Step::NewHere),
        1 => any::<u8>().prop_map(Step::NewThere),
        1 => at.clone().prop_map(Step::DeleteHere),
        1 => at.clone().prop_map(Step::DeleteThere),
        1 => (at, any::<bool>()).prop_map(|(i, on)| Step::Pin(i, on)),
        1 => Just(Step::Forget),
    ];
    proptest::collection::vec(step, 0..24)
}

fn set_issue(issue: &mut Issue, value: FieldValue) {
    match value {
        FieldValue::Title(title) => issue.title = title,
        FieldValue::Description(text) => issue.description = text,
        FieldValue::Priority(priority) => issue.priority = priority,
        FieldValue::Due(due) => issue.due = due,
        FieldValue::State(state) => issue.state = state,
    }
}

fn set_card(side: &mut Side, index: usize, value: FieldValue) {
    let column = match &value {
        FieldValue::State(state) => Some(side.column(state.as_str())),
        _ => None,
    };
    side.edit(index, |card| match value {
        FieldValue::Title(title) => card.title = title,
        FieldValue::Description(text) => card.notes = text,
        FieldValue::Priority(priority) => card.priority = priority,
        FieldValue::Due(due) => {
            card.due_date = due.map(|d| d.noon(&crate::linear::dates::UTC));
        }
        FieldValue::State(_) => {
            card.column_id = column.unwrap();
            // As the store does when the user moves a card.
            if let Some(link) = &mut card.linear {
                link.pinned_state_id = None;
            }
        }
    });
}

fn take(side: &mut Side, linear: &FakeLinear, step: Step, edited: &mut Edited) {
    let cards = side.cards.len();
    let issues = linear.issues.borrow().len();
    match step {
        Step::Here(index, edit) if cards > 0 => {
            let index = index % cards;
            if !side.cards[index].pending_archive {
                let value = value(&edit);
                set_card(side, index, value.clone());
                let card = &side.cards[index];
                let link = card.linear.as_ref();
                let last = link.and_then(|l| side.base.get(&l.issue_id)?.get(value.field()));
                // Setting a field back to what it was is no edit.
                if last.as_ref() == Some(&value) {
                    edited.remove(&(card.id, value.field()));
                } else {
                    edited.insert((card.id, value.field()), value);
                }
            }
        }
        Step::There(index, edit) if issues > 0 => {
            let id = linear.issues.borrow()[index % issues].id.clone();
            let number = id.as_str().parse().unwrap();
            linear.edit(number, |issue| set_issue(issue, value(&edit)));
        }
        Step::NewHere(n) => {
            let index = side.add(&format!("New {n}"));
            side.edit(index, |_| {});
        }
        Step::NewThere(n) => {
            let number = 200 + u32::try_from(issues).unwrap() * 256 + u32::from(n);
            let mut all = linear.issues.borrow_mut();
            let new = issue(number, "From Linear", STATES[usize::from(n % 5)]);
            if all.iter().all(|i| i.id != new.id) {
                all.push(new);
            }
        }
        Step::DeleteHere(index) if cards > 0 => {
            let index = index % cards;
            side.edit(index, |c| c.pending_archive = true);
            let id = side.cards[index].id;
            edited.retain(|(card, _), _| *card != id);
        }
        Step::DeleteThere(index) if issues > 0 => {
            linear.issues.borrow_mut().remove(index % issues);
        }
        Step::Pin(index, on) if cards > 0 => {
            side.cards[index % cards].moves_with_agent = !on;
        }
        Step::Forget => side.base.clear(),
        _ => {}
    }
}

/// The last thing the user did to each field of each card.
type Edited = BTreeMap<(clawban_domain::ids::CardId, Field), FieldValue>;

fn start() -> (FakeLinear, Side) {
    let titles = ["One", "Two", "Three"];
    let issues = (1..)
        .zip(titles)
        .map(|(n, title)| issue(n, title, "s-todo"));
    let linear = FakeLinear::with(issues.collect());
    let side = Side::synced(&linear);
    (linear, side)
}

fn value_here(side: &Side, card: &clawban_domain::card::Card, field: Field) -> FieldValue {
    match field {
        Field::Title => FieldValue::Title(card.title.clone()),
        Field::Description => FieldValue::Description(card.notes.clone()),
        Field::Priority => FieldValue::Priority(card.priority),
        Field::Due => {
            let zone = &crate::linear::dates::UTC;
            let day = |at| crate::linear::dates::Day::of(at, zone);
            FieldValue::Due(card.due_date.map(day))
        }
        Field::State => {
            let mut columns = side.board.columns.iter();
            let column = columns.find(|c| c.id == card.column_id).unwrap();
            FieldValue::State(column.linear_state_id.clone().unwrap())
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig { failure_persistence: None, ..ProptestConfig::with_cases(400) })]

    #[test]
    fn a_second_plan_is_empty(rounds in proptest::collection::vec(steps(), 1..4)) {
        let (linear, mut side) = start();
        for steps in rounds {
            for step in steps {
                take(&mut side, &linear, step, &mut Edited::new());
            }
            let (_, applied) = side.pass(&linear);
            let again = side.plan(&linear.listing());
            prop_assert!(again.ops.is_empty(), "{:#?}", again.ops);
            prop_assert!(side.cards.iter().all(|c| !c.dirty));
            // What Linear refused concerns only issues that are gone.
            prop_assert!(applied.refused.iter().all(|r| r.contains("has no issue")));
        }
    }

    #[test]
    fn no_edit_is_dropped_without_a_word(steps in steps()) {
        let (linear, mut side) = start();
        let mut edited = Edited::new();
        for step in steps {
            take(&mut side, &linear, step, &mut edited);
        }
        let before = side.cards.clone();
        let (plan, _) = side.pass(&linear);
        for ((id, field), value) in edited {
            // Gone from Linear too, so the card is all there is: it stays.
            let card = side.cards.iter().find(|c| c.id == id);
            let was = before.iter().find(|c| c.id == id).unwrap();
            let Some(card) = card else {
                prop_assert!(!was.dirty, "{} was removed", was.title);
                continue;
            };
            prop_assert_eq!(value_here(&side, card, field), value.clone());
            if let Some(link) = &card.linear {
                let issues = linear.issues.borrow();
                let issue = issues.iter().find(|i| i.id == link.issue_id).unwrap();
                let there = match field {
                    Field::Title => FieldValue::Title(issue.title.clone()),
                    Field::Description => FieldValue::Description(issue.description.clone()),
                    Field::Priority => FieldValue::Priority(issue.priority),
                    Field::Due => FieldValue::Due(issue.due),
                    Field::State => FieldValue::State(issue.state.clone()),
                };
                prop_assert_eq!(there, value);
            }
        }
        // Whoever loses a conflict is named, and it is never the card.
        for op in &plan.ops {
            if let Op::Conflict { card, local, .. } = op {
                let sent = plan.ops.iter().any(|op| {
                    matches!(op, Op::Update { card: c, to, .. } if c == card && to == local)
                });
                prop_assert!(sent, "{} lost its {}", card.name, local.field().label());
            }
        }
    }

    #[test]
    fn a_refused_edit_is_undone_and_reported(steps in steps()) {
        let (mut linear, mut side) = start();
        let mut edited = Edited::new();
        for step in steps {
            take(&mut side, &linear, step, &mut edited);
        }
        linear.error = Some(LinearError::Refused("no".to_owned()));
        let (plan, applied) = side.pass(&linear);
        for op in plan.ops.iter().filter(|op| op.is_push()) {
            let name = &op.card().unwrap().name;
            let is_listed = |i: &Issue| i.identifier == *name;
            let is_archive = matches!(op, Op::ArchiveIssue { .. });
            // Archiving what is already gone is no news.
            if !is_archive || linear.issues.borrow().iter().any(is_listed) {
                prop_assert!(applied.refused.iter().any(|r| r.starts_with(name.as_str())), "{name}");
            }
        }
    }
}
