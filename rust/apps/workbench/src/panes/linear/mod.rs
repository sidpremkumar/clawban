//! Linear: an invented board beside an invented Linear, and what the sync would do between them. Nothing here talks to
//! Linear.

mod demo;

use clawban_domain::time::{Span, Timestamp};
use clawban_integrations::linear::LinearError;
use clawban_integrations::linear::sync::{Change, FieldValue, Op, Plan};
use rune::{Cx, El, ScrollSpec, col, row, text};
use rune_kit::{Badge, BadgeVariant, Button, ButtonVariant, ControlSize, Kit, SegmentedControl};

use crate::empty_state::empty_state;
use crate::pane::{Pane, Workbench};
use demo::{Act, Demo, state_name};

pub const PANE: Pane = Pane {
    id: "linear",
    title: "Linear",
    init: |states| states.insert(LinearPane::new()),
    view,
    scenes: &[
        ("linear", |w| show(w, Mode::Sample, &[])),
        ("linear/plan", |w| {
            show(w, Mode::Sample, &[Act::RenameCard(0), Act::MoveIssue(0)]);
        }),
        ("linear/conflict", |w| {
            let edits = [
                Act::RenameCard(0),
                Act::RenameIssue(0),
                Act::AddCard,
                Act::AddIssue,
            ];
            show(w, Mode::Sample, &edits);
        }),
        ("linear/synced", |w| {
            show(w, Mode::Sample, &[Act::RenameCard(0), Act::MoveIssue(0)]);
            if let Some(pane) = w.states.get_mut::<LinearPane>() {
                pane.apply();
            }
        }),
        ("linear/no-token", |w| show(w, Mode::NoToken, &[])),
        ("linear/refused", |w| show(w, Mode::Refused, &[])),
        ("linear/rate-limited", |w| show(w, Mode::RateLimited, &[])),
    ],
    commands: &[],
};

/// The sample, or one of the ways Linear can turn Clawban away.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Sample,
    NoToken,
    Refused,
    RateLimited,
}

impl Mode {
    const ALL: [Self; 4] = [
        Self::Sample,
        Self::NoToken,
        Self::Refused,
        Self::RateLimited,
    ];

    const fn label(self) -> &'static str {
        match self {
            Self::Sample => "Sample board",
            Self::NoToken => "No token",
            Self::Refused => "Sign-in refused",
            Self::RateLimited => "Rate limited",
        }
    }

    fn error(self) -> Option<LinearError> {
        match self {
            Self::Sample => None,
            Self::NoToken => Some(LinearError::NotConnected),
            Self::Refused => Some(LinearError::SignInRefused),
            Self::RateLimited => Some(LinearError::RateLimited {
                until: Some(Timestamp::from_unix(1_790_000_000) + Span::minutes(5)),
            }),
        }
    }
}

struct LinearPane {
    mode: Mode,
    demo: Demo,
    /// How many operations the last Apply had.
    applied: Option<usize>,
}

impl LinearPane {
    fn new() -> Self {
        Self {
            mode: Mode::Sample,
            demo: Demo::new(),
            applied: None,
        }
    }

    fn act(&mut self, act: Act) {
        self.demo.act(act);
        self.applied = None;
    }

    fn apply(&mut self) {
        self.applied = Some(self.demo.apply());
    }
}

/// Opens the pane at a fresh sample with these edits.
fn show(w: &mut Workbench, mode: Mode, acts: &[Act]) {
    w.open("linear");
    let mut pane = LinearPane::new();
    pane.mode = mode;
    acts.iter().for_each(|act| pane.act(*act));
    w.states.insert(pane);
}

fn view(w: &Workbench, _: &mut Cx<Workbench>, k: &Kit) -> El {
    let Some(pane) = w.states.get::<LinearPane>() else {
        return empty_state(k, "No sample", "The pane's state is missing.", None);
    };
    let body = match pane.mode.error() {
        Some(error) => problem(&error, k),
        None => sample(pane, k),
    };
    col()
        .key("linear")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .px(24.0)
        .gap(16.0)
        .child(row().child(picker(pane.mode, k)))
        .child(body)
}

fn picker(mode: Mode, k: &Kit) -> El {
    let names = Mode::ALL.map(Mode::label);
    let selected = Mode::ALL.iter().position(|m| *m == mode);
    (0..names.len())
        .fold(SegmentedControl::new(&names, selected), |all, i| {
            all.segment_key(i, format!("mode-{i}"))
        })
        .label("What to show")
        .fit()
        .on_pick(|w: &mut Workbench, i, _| {
            if let Some(pane) = w.states.get_mut::<LinearPane>() {
                pane.mode = Mode::ALL.get(i).copied().unwrap_or(Mode::Sample);
            }
        })
        .build(k)
}

/// What the user sees instead of a board.
fn problem(error: &LinearError, k: &Kit) -> El {
    let title = match error {
        LinearError::NotConnected => "No sign-in yet",
        LinearError::KeyRefused | LinearError::SignInRefused => "Linear refused the sign-in",
        LinearError::RateLimited { .. } => "Too many requests",
        _ => "Linear had a problem",
    };
    let back = Button::new("Show the sample board")
        .control_size(ControlSize::Small)
        .on_press(|w: &mut Workbench, _: &mut rune::Tx| {
            if let Some(pane) = w.states.get_mut::<LinearPane>() {
                pane.mode = Mode::Sample;
            }
        })
        .build(k)
        .key("back");
    empty_state(k, title, error.to_string(), Some(back))
}

/// The board, the plan and Linear, side by side.
fn sample(pane: &LinearPane, k: &Kit) -> El {
    let demo = &pane.demo;
    let column = |id| demo.board.columns.iter().find(|c| c.id == id);
    let cards = demo.cards.iter().enumerate().map(|(i, card)| {
        let name = card.linear.as_ref().map_or("No issue", |l| &l.identifier);
        let state = column(card.column_id).map_or("?", |c| &c.name);
        let acts = [Act::RenameCard(i), Act::MoveCard(i)];
        item(format!("card-{i}"), &card.title, name, state, acts, k)
    });
    let issues = demo.issues();
    let issues = issues.iter().enumerate().map(|(i, issue)| {
        let state = state_name(&issue.state);
        let acts = [Act::RenameIssue(i), Act::MoveIssue(i)];
        item(
            format!("issue-{i}"),
            &issue.title,
            &issue.identifier,
            state,
            acts,
            k,
        )
    });
    row()
        .key("sides")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(20.0)
        .child(side("Board", edit("Add card", Act::AddCard, k), cards, k))
        .child(plan_side(pane, k))
        .child(side(
            "Linear",
            edit("Add issue", Act::AddIssue, k),
            issues,
            k,
        ))
}

fn plan_side(pane: &LinearPane, k: &Kit) -> El {
    let plan = pane.demo.plan();
    let apply = Button::new("Apply")
        .control_size(ControlSize::Small)
        .variant(ButtonVariant::Contrast)
        .disabled(plan.ops.is_empty())
        .on_press(|w: &mut Workbench, _: &mut rune::Tx| {
            if let Some(pane) = w.states.get_mut::<LinearPane>() {
                pane.apply();
            }
        })
        .build(k)
        .key("apply");
    let agree = plan.ops.is_empty().then(|| {
        let line = match pane.applied {
            Some(1) => "1 change applied. Both sides agree.".to_owned(),
            Some(n) => format!("{n} changes applied. Both sides agree."),
            None => "Both sides agree.".to_owned(),
        };
        faint(line, k).key("agree").role("status").wrap()
    });
    side("Plan", apply, agree.into_iter().chain(ops(&plan, k)), k)
}

fn ops(plan: &Plan, k: &Kit) -> impl Iterator<Item = El> {
    plan.ops.iter().enumerate().map(|(i, op)| {
        let (badge, variant) = match op {
            Op::Conflict { .. } => ("Conflict", BadgeVariant::Warning),
            _ if op.is_push() => ("To Linear", BadgeVariant::Accent),
            _ => ("To board", BadgeVariant::Success),
        };
        let name = match op {
            Op::PullNew { issue, .. } => &issue.identifier,
            _ => op.card().map_or("", |card| &card.name),
        };
        let label = text(op.label())
            .key("label")
            .font(k.ty.ui)
            .color(k.c.text_base);
        col()
            .key(format!("op-{i}"))
            .role("listitem")
            .w_full()
            .gap(2.0)
            .child(
                row()
                    .w_full()
                    .gap(8.0)
                    .center_y()
                    .child(label.truncate().grow(1.0).min_w(0.0))
                    .child(Badge::new(badge).variant(variant).build(k)),
            )
            .child(
                faint(format!("{name}: {}", detail(op)), k)
                    .key("detail")
                    .wrap(),
            )
    })
}

/// What the operation changes, in words.
fn detail(op: &Op) -> String {
    match op {
        Op::Update { to, .. } => value(to),
        Op::Conflict { local, remote, .. } => format!(
            "{} here, {} in Linear. The board wins.",
            value(local),
            value(remote)
        ),
        Op::PullChange { changes, .. } => {
            let changes: Vec<_> = changes.iter().map(change).collect();
            changes.join(", ")
        }
        Op::PullNew { issue, .. } => format!("“{}”", issue.title),
        Op::CreateIssue { draft, .. } => {
            let state = draft.state.as_ref().map_or("Todo", state_name);
            format!("a new issue in {state}")
        }
        Op::SetAssignee { to, .. } => to
            .as_ref()
            .map_or_else(|| "nobody".to_owned(), |a| a.name.clone()),
        Op::ArchiveIssue { .. }
        | Op::Rehome { .. }
        | Op::SetMilestone { .. }
        | Op::RemoveCard { .. } => op.label().to_lowercase(),
    }
}

fn change(change: &Change) -> String {
    match change {
        Change::Field(field) => value(field),
        Change::Pin(_) => "its state in Linear".to_owned(),
        Change::Labels(labels) => format!("labels {}", labels.join(", ")),
        Change::Parent(_) => "its parent".to_owned(),
        Change::Milestone(..) => "its milestone".to_owned(),
        Change::Address(identifier, _) => identifier.clone(),
    }
}

fn value(value: &FieldValue) -> String {
    match value {
        FieldValue::Title(title) => format!("“{title}”"),
        FieldValue::State(state) => state_name(state).to_owned(),
        FieldValue::Description(_) => "a new description".to_owned(),
        FieldValue::Priority(priority) => format!("{priority:?} priority"),
        FieldValue::Due(Some(day)) => format!("due {}", day.short()),
        FieldValue::Due(None) => "no due date".to_owned(),
    }
}

/// One of the three lists, with a button beside its title.
fn side(title: &'static str, button: El, rows: impl IntoIterator<Item = El>, k: &Kit) -> El {
    let heading = text(title)
        .key("heading")
        .role("heading")
        .font(k.ty.small_medium)
        .color(k.c.text_muted);
    let rows = col()
        .key("rows")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .pb(24.0)
        .gap(14.0)
        .children(rows);
    col()
        .key(title)
        .grow(1.0)
        .flex_basis(0.0)
        .min_w(0.0)
        .h_full()
        .min_h(0.0)
        .gap(10.0)
        .child(
            row()
                .w_full()
                .center_y()
                .child(heading.grow(1.0))
                .child(button),
        )
        .child(rows)
}

/// A card or an issue.
fn item(key: String, title: &str, name: &str, state: &str, acts: [Act; 2], k: &Kit) -> El {
    let [rename, r#move] = acts;
    let title = text(title.to_owned())
        .key("title")
        .font(k.ty.ui)
        .color(k.c.text_base);
    col()
        .key(key)
        .role("listitem")
        .w_full()
        .gap(4.0)
        .child(title.truncate())
        .child(
            faint(format!("{name} · {state}"), k)
                .key("state")
                .truncate(),
        )
        .child(
            row()
                .gap(6.0)
                .child(edit("Rename", rename, k))
                .child(edit("Move on", r#move, k)),
        )
}

fn edit(label: &'static str, act: Act, k: &Kit) -> El {
    Button::new(label)
        .control_size(ControlSize::Small)
        .on_press(move |w: &mut Workbench, _: &mut rune::Tx| {
            if let Some(pane) = w.states.get_mut::<LinearPane>() {
                pane.act(act);
            }
        })
        .build(k)
        .key(format!("{act:?}"))
}

fn faint(words: String, k: &Kit) -> El {
    text(words).font(k.ty.small).color(k.c.text_faint)
}

#[cfg(test)]
mod tests {
    use rune::Env;

    use super::*;

    fn labels(pane: &LinearPane) -> Vec<String> {
        pane.demo.plan().ops.iter().map(Op::label).collect()
    }

    /// The steps of the stage's proof, pressed on screen.
    #[test]
    fn edits_on_both_sides_are_planned_and_applied() {
        let mut rt = crate::window::app().headless_runtime((900.0, 600.0), Env::new(true, 1.0));
        rt.state.open("linear");
        rt.frame(0.0);
        let mut time = 0.0;
        let mut press = |key: &str| {
            let (x, y) = rt.find(key).unwrap_or_else(|| panic!("no {key} on screen"));
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            time += 1.0 / 60.0;
            rt.frame(time);
            labels(rt.state.states.get::<LinearPane>().unwrap())
        };
        assert_eq!(press("RenameCard(0)"), ["Update title"]);
        assert_eq!(press("MoveIssue(0)"), ["Update title", "Pull change"]);
        assert!(press("apply").is_empty());
        assert_eq!(press("AddCard"), ["Create issue"]);
        assert_eq!(press("AddIssue"), ["Create issue", "Pull new issue"]);
        assert!(press("apply").is_empty());
    }

    #[test]
    fn both_sides_end_up_the_same() {
        let mut pane = LinearPane::new();
        let acts = [
            Act::RenameCard(1),
            Act::RenameIssue(1),
            Act::MoveCard(2),
            Act::AddCard,
            Act::AddIssue,
        ];
        acts.into_iter().for_each(|act| pane.act(act));
        assert!(labels(&pane).contains(&"Conflict on title".to_owned()));
        pane.apply();
        assert!(labels(&pane).is_empty());
        let mut cards: Vec<_> = pane.demo.cards.iter().map(|c| c.title.clone()).collect();
        let mut issues: Vec<_> = pane.demo.issues().into_iter().map(|i| i.title).collect();
        cards.sort();
        issues.sort();
        assert_eq!(cards, issues);
        assert!(cards.contains(&"Add elevation chart, edit 1".to_owned()));
    }
}
