//! The card's due date and its calendar.

use clawban_domain::ids::CardId;
use clawban_domain::time::Timestamp;
use clawban_engine::command::{CardCommand, CardField};
use clawban_integrations::linear::dates::{Day, FixedOffset};
use clawban_kit::tokens::TypeRole;
use clawban_kit::ui::icons::{self, glyph};
use clawban_kit::ui::{Button, PopoverTrigger, popover};
use rune::{El, Tx, el, row};
use rune_kit::{DatePicker, DatePickerState, DateValue};

use super::Shown;
use super::parts::key;
use crate::screens::board::words::Now;
use crate::shell::state::AppState;
use crate::shell::views::ring;

/// The user's day at a moment, as the calendar takes it.
fn date(now: Now, at: Timestamp) -> Option<DateValue> {
    let day = Day::of(at, &FixedOffset(now.offset)).to_string();
    let mut parts = day.rsplitn(3, '-');
    let (day, month, year) = (parts.next()?, parts.next()?, parts.next()?);
    DateValue::new(year.parse().ok()?, month.parse().ok()?, day.parse().ok()?)
}

/// Noon of a day of the calendar's.
fn noon(now: Now, date: DateValue) -> Option<Timestamp> {
    let (year, month, day) = (date.year(), date.month(), date.day());
    let day: Day = format!("{year:04}-{month:02}-{day:02}").parse().ok()?;
    Some(day.noon(&FixedOffset(now.offset)))
}

pub fn control(shown: &Shown<'_>, layer: &mut Vec<El>) -> Vec<El> {
    let (theme, now, id) = (shown.theme, shown.now, shown.detail.card.id);
    let p = &theme.p;
    let panel = shown.app.card_panel(id).filter(|p| p.is_due_open);
    let open = panel.and_then(|p| p.due.as_ref());
    let due = shown.detail.card.due_date;
    let button = match due {
        Some(due) => {
            let button = Button::secondary(now.due(due));
            if now.is_late(due) {
                button.tint(p.red_text)
            } else {
                button
            }
        }
        None => Button::secondary("Set due"),
    };
    let name = if due.is_some() {
        "Due date"
    } else {
        "Set due date"
    };
    let button = button
        .leading(&icons::CALENDAR)
        .key(key("due", id))
        .on_press(move |app: &mut AppState, tx: &mut Tx| app.toggle_due(id, tx))
        .build(theme)
        .label(name)
        .has_popup(rune::HasPopup::Dialog)
        .expanded(open.is_some());
    let button = match due {
        Some(due) => button.description(now.due(due)),
        None => button,
    };
    let popover_key = key("calendar", id);
    let trigger = PopoverTrigger {
        key: &popover_key,
        label: "Due date",
        open: open.is_some(),
        button,
    };
    let kit = theme.kit.clone();
    let calendar = || {
        let Some(open) = open else { return el() };
        let mut picker = DatePicker::new(open)
            .key(key("days", id))
            .label("Due date")
            .on_edit(move |app: &mut AppState| {
                let panel = app.card_panel_mut(id);
                panel.due.get_or_insert_with(|| DatePickerState::new(None))
            })
            .on_select_tx(move |app: &mut AppState, picked: DateValue, tx: &mut Tx| {
                app.set_due(id, noon(now, picked), tx);
                app.close_due(id, tx);
            })
            .on_escape(move |app: &mut AppState, tx: &mut Tx| app.close_due(id, tx));
        if let Some(today) = date(now, now.at) {
            picker = picker.today(today);
        }
        el().padding(10.0).child(picker.build(&kit))
    };
    let close = move |app: &mut AppState, _: &mut Tx| app.card_panel_mut(id).is_due_open = false;
    let mut parts = vec![popover(theme, trigger, calendar, close, layer).shrink_by(0.0)];
    if due.is_some() {
        parts.push(
            ring(theme, row())
                .key(key("due-clear", id))
                .role("button")
                .label("Remove due date")
                .help("Remove due date")
                .focusable(true)
                .press_on_return()
                .shrink_by(0.0)
                .radius(8.0)
                .on_press(move |app: &mut AppState, tx: &mut Tx| app.set_due(id, None, tx))
                .child(glyph(
                    theme,
                    &icons::XMARK_CIRCLE_FILL,
                    TypeRole::Meta,
                    p.text_faint,
                )),
        );
    }
    parts
}

impl AppState {
    /// Opens the calendar, or closes it. A card without a date is due today until another is picked.
    pub fn toggle_due(&mut self, id: CardId, tx: &mut Tx) {
        if self.card_panel(id).is_some_and(|panel| panel.is_due_open) {
            self.card_panel_mut(id).is_due_open = false;
            return;
        }
        let now = Now::of(self);
        let view = self.view();
        let due = view.as_ref().and_then(|view| view.card(id)?.due_date);
        let shown = date(now, due.unwrap_or(now.at));
        if due.is_none() {
            self.set_due(id, shown.and_then(|day| noon(now, day)), tx);
        }
        let panel = self.card_panel_mut(id);
        (panel.is_due_open, panel.due) = (true, Some(DatePickerState::new(shown)));
        // The arrow keys move from day to day, so the shown one takes the keyboard.
        if let Some(day) = shown {
            let (year, month, day) = (day.year(), day.month(), day.day());
            let day = format!("{}-day-{year:04}-{month:02}-{day:02}", key("days", id));
            tx.focus_when_shown(day, true);
        }
    }

    /// Closes the calendar and gives the keyboard back to its button.
    fn close_due(&mut self, id: CardId, tx: &mut Tx) {
        self.card_panel_mut(id).is_due_open = false;
        tx.focus(key("due", id), true);
    }

    fn set_due(&mut self, id: CardId, due: Option<Timestamp>, tx: &mut Tx) {
        self.apply(CardCommand::Edit(id, vec![CardField::Due(due)]), tx);
    }
}
