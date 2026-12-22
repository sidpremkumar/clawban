//! "Resync" on a "Due Today" board: the tickets due that day that aren't on it, also those the user deleted from it, to
//! pick from and add.

use std::collections::BTreeSet;

use clawban_domain::ids::LinearIssueId;
use clawban_engine::command::BoardCommand;
use clawban_integrations::linear::dates::Day;
use clawban_integrations::linear::due_today::{Missing, missing};
use clawban_kit::theme::Theme;
use clawban_kit::tokens::{TypeRole, radius};
use clawban_kit::ui::{
    Button, Chip, EmptyState, ErrorState, LoadingState, SheetChrome, icons, mono_badge,
};
use rune::{El, Tx, col, el, row};

use super::{change, list, state};
use crate::screens::settings::form;
use crate::screens::settings::outside::{Outside, Refused};
use crate::shell::state::AppState;

#[derive(Default)]
pub enum Found {
    #[default]
    Loading,
    Failed(Refused),
    Missing(Vec<Missing>),
}

#[derive(Default)]
pub struct Tickets {
    pub found: Found,
    pub picked: BTreeSet<LinearIssueId>,
    /// What became of the tickets that were picked, when not all could be added.
    pub error: Option<String>,
}

fn tickets(app: &mut AppState) -> &mut Tickets {
    &mut state(app).due
}

pub fn load(app: &mut AppState, tx: &mut Tx) {
    let view = app.view();
    let board = view.as_ref().and_then(|view| app.board(view));
    let due = board.and_then(|board| board.due_today.clone());
    let day = due.as_ref().and_then(|due| due.day.parse::<Day>().ok());
    let (Some(due), Some(day)) = (due, day) else {
        let why = "This board isn't a Due Today board.";
        tickets(app).found = Found::Failed(Refused::because(why));
        return;
    };
    let outside = Outside::of(app);
    let asked = state(app).ask();
    tickets(app).found = Found::Loading;
    app.in_background(
        move || outside.due_issues(day, due.include_overdue),
        move |app, issues, _| {
            if !state(app).is_current(asked) {
                return;
            }
            let found = issues.map(|issues| {
                let view = app.view();
                let board = view
                    .as_ref()
                    .and_then(|view| Some((app.board(view)?, view)));
                board.map_or(Vec::new(), |(board, view)| {
                    let cards: Vec<_> = view.cards_on(board.id).cloned().collect();
                    missing(board, &cards, issues)
                })
            });
            tickets(app).take(found);
        },
        tx,
    );
}

impl Tickets {
    /// New tickets start ticked; ones the user deleted need an explicit yes.
    pub fn take(&mut self, found: Result<Vec<Missing>, Refused>) {
        self.found = match found {
            Ok(found) => {
                let new = found.iter().filter(|m| !m.was_removed);
                self.picked = new.map(|m| m.issue.id.clone()).collect();
                Found::Missing(found)
            }
            Err(why) => Found::Failed(why),
        };
    }
}

fn add(app: &mut AppState, tx: &mut Tx) {
    let Some(board) = app.selected else { return };
    let tickets = tickets(app);
    let Found::Missing(found) = &tickets.found else {
        return;
    };
    let picked = found
        .iter()
        .filter(|m| tickets.picked.contains(&m.issue.id));
    let issues: Vec<_> = picked.map(|m| m.issue.clone()).collect();
    if issues.is_empty() {
        return;
    }
    let asked: Vec<_> = issues
        .iter()
        .map(|i| (i.id.clone(), i.identifier.clone()))
        .collect();
    let add = BoardCommand::AddDueIssues {
        board,
        issues,
        chosen: true,
    };
    if let Err(why) = change(app, add.into(), tx) {
        self::tickets(app).error = Some(why);
        return;
    }
    // A ticket without a column to go to is left out, and that must not go unsaid.
    let on_board: BTreeSet<LinearIssueId> = app.view().map_or_else(BTreeSet::new, |view| {
        let issues = view.cards_on(board).filter_map(|c| c.linear_issue());
        issues.map(|l| l.issue_id.clone()).collect()
    });
    let (added, left): (Vec<_>, Vec<_>) =
        asked.into_iter().partition(|(id, _)| on_board.contains(id));
    if left.is_empty() {
        app.sheet = None;
        return;
    }
    let tickets = self::tickets(app);
    if let Found::Missing(found) = &mut tickets.found {
        found.retain(|m| !on_board.contains(&m.issue.id));
    }
    let names = |of: &[(LinearIssueId, String)]| {
        let names: Vec<&str> = of.iter().map(|(_, name)| name.as_str()).collect();
        names.join(", ")
    };
    tickets.error = Some(partly(&names(&added), &names(&left)));
}

/// What an import that got only part of the way says.
pub(super) fn partly(added: &str, left: &str) -> String {
    if added.is_empty() {
        format!("Nothing was added. Not added: {left}.")
    } else {
        format!("Added {added}. Not added: {left}.")
    }
}

pub fn view(theme: &Theme, tickets: &Tickets) -> El {
    let picked = tickets.picked.len();
    let label = if picked == 0 {
        "Add".to_owned()
    } else {
        format!("Add {picked}")
    };
    let primary = Button::primary(label)
        .key("import")
        .disabled(picked == 0)
        .on_press(add);
    let body = col()
        .w_full()
        .h_full()
        .gap(10.0)
        .padding(16.0)
        .child(
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .child(content(theme, tickets)),
        )
        .children(tickets.error.as_ref().map(|why| form::trouble(theme, why)));
    SheetChrome::new("Resync Due Tickets", primary)
        .icon(icons::named("arrow.triangle.2.circlepath"))
        .subtitle(
            "Tickets due on this board's day that aren't on it. New ones show up on their own every few minutes; \
             ones you deleted stay off until you add them back here.",
        )
        .cancel(super::cancel())
        .build(theme, body)
}

fn content(theme: &Theme, tickets: &Tickets) -> El {
    match &tickets.found {
        Found::Loading => LoadingState::Spinner("Checking Linear…".to_owned()).build(theme),
        Found::Failed(Refused::DryRun(notice)) => {
            let words = "Clawban didn't check Linear for tickets.";
            col()
                .w_full()
                .h_full()
                .center()
                .gap(10.0)
                .child(theme.text(words, TypeRole::Body, theme.p.text_dim))
                .child(notice.badge(theme))
        }
        Found::Failed(Refused::Because(why)) => ErrorState::new("Clawban couldn't check Linear")
            .reason(why)
            .retry(Button::secondary("Retry").key("retry").on_press(load))
            .build(theme),
        Found::Missing(missing) if missing.is_empty() => EmptyState::new(
            icons::named("checkmark.circle.fill"),
            "Up to date. Every ticket due is on this board.",
        )
        .build(theme),
        Found::Missing(missing) => {
            let rows = missing.iter().map(|m| ticket(theme, tickets, m));
            list::list(rows)
                .h_full()
                .padding(10.0)
                .radius(radius::LG)
                .fill(theme.p.column.color())
                .border(1.0, theme.p.hairline.color())
        }
    }
}

fn ticket(theme: &Theme, tickets: &Tickets, missing: &Missing) -> El {
    let issue = &missing.issue;
    let id = issue.id.clone();
    let is_picked = tickets.picked.contains(&id);
    let flip = move |app: &mut AppState, _: &mut Tx| {
        let picked = &mut self::tickets(app).picked;
        if !picked.remove(&id) {
            picked.insert(id.clone());
        }
    };
    let removed = if missing.was_removed { ", removed" } else { "" };
    let label = format!("{} {}{removed}", issue.identifier, issue.title);
    let title = theme
        .text(&issue.title, TypeRole::Body, theme.p.text)
        .truncate()
        .shrink()
        .min_w(0.0);
    let chip = missing.was_removed.then(|| {
        Chip::new("removed")
            .icon(icons::named("trash"))
            .build(theme)
            .shrink_by(0.0)
    });
    let face = row()
        .w_full()
        .center_y()
        .gap(6.0)
        .child(mono_badge(theme, &issue.identifier, None))
        .child(title)
        .child(el().grow(1.0).min_w(4.0))
        .children(chip);
    let key = format!("ticket-{}", issue.identifier);
    form::tick(theme, (&key, &label), is_picked, face, flip)
}
