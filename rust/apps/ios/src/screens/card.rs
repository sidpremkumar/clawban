//! One card: where it is, what its agent asks, its pull request, and a chat with the agent.

use clawban_domain::card::Priority;
use clawban_kit::theme::ThemeColor;
use clawban_kit::tokens::{TypeRole, radius};
use clawban_kit::ui::icons::{self, glyph};
use clawban_kit::ui::{Button, Chip};
use rune::{El, KeyboardDismissMode, ScrollSpec, col, el, row};

use super::Ui;
use super::captain::words;
use super::parts::TOUCH;
use crate::app::App;
use crate::state::model::{Column, Question, WorkItem, runtime_label};
use crate::state::nav::Thread;
use crate::state::store::Chat;
use crate::theme::{ACCENT_TEXT, WORKING_TEXT};

/// The key of what scrolls.
pub const SCROLL: &str = "card-scroll";
const SIDE: f32 = 18.0;

pub fn card(ui: &Ui<'_>, item: &WorkItem) -> El {
    let question = item
        .open_question()
        .map(|question| asks(ui, item, question));
    let review = (item.column == Column::Review).then(|| review(ui, item));
    let body = col()
        .w_full()
        .padding(SIDE)
        .gap(18.0)
        .child(about(ui, item))
        .children(question)
        .children(review)
        .child(chat(ui, item));
    let composer = ui.composer(
        "card-composer",
        &ui.app.drafts.card,
        &format!("Message the agent on {}", item.id),
        |app| &mut app.drafts.card,
        App::send_to_agent,
    );
    col()
        .key(format!("card-{}", item.id))
        .fill(ui.theme.p.canvas.color())
        .children((!ui.rail).then(|| bar(ui, item)))
        .child(
            col()
                .key(SCROLL)
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec::default())
                .keyboard_dismiss_mode(KeyboardDismissMode::Interactive)
                .child(body),
        )
        .child(composer)
}

/// Back, and Approve for a review. The rail has them where there is one.
fn bar(ui: &Ui<'_>, item: &WorkItem) -> El {
    let p = &ui.theme.p;
    let back = Button::secondary("Back")
        .leading(&icons::CHEVRON_LEFT)
        .key("back")
        .on_press(|app: &mut App, _| app.nav.back())
        .build(&ui.theme);
    let approve = (item.column == Column::Review).then(|| {
        let id = item.id.clone();
        Button::secondary("Approve")
            .leading(&icons::CHECK_CIRCLE)
            .tint(p.green)
            .key("bar-approve")
            .on_press(move |app: &mut App, tx| app.approve(&id, tx))
            .build(&ui.theme)
    });
    col()
        .w_full()
        .shrink_by(0.0)
        .fill(p.toolbar.color())
        .child(
            row()
                .w_full()
                .center_y()
                .px(12.0)
                .py(4.0)
                .child(back)
                .child(el().grow(1.0))
                .children(approve),
        )
        .child(ui.rule())
}

fn about(ui: &Ui<'_>, item: &WorkItem) -> El {
    let p = &ui.theme.p;
    let store = &ui.app.store;
    let mission = store.mission_of(&item.id).map(|mission| {
        let stage = mission.cards.iter().position(|id| *id == item.id);
        let stage = stage.map(|at| format!("· stage {} of {}", at + 1, mission.cards.len()));
        let stage = stage.unwrap_or_default();
        let line = if ui.large() { row().flex_wrap() } else { row() };
        let face = line
            .min_h(TOUCH)
            .center_y()
            .gap(5.0)
            .child(glyph(
                &ui.theme,
                &icons::MISSION,
                TypeRole::Micro,
                WORKING_TEXT,
            ))
            .child(ui.strong_small(&mission.title, WORKING_TEXT))
            .child(ui.small(&stage, WORKING_TEXT).key("card-mission-stage"));
        let thread = Thread::Mission(mission.id.clone());
        let label = format!("Mission {} {stage}", mission.title);
        ui.tap(face, "card-mission", label, move |app, _| {
            app.open_thread(thread.clone());
        })
        .self_start()
    });
    let place = format!("{} · {}", item.id, store.board_name(&item.id));
    let chips = row()
        .w_full()
        .flex_wrap()
        .gap(8.0)
        .child(
            ui.chip(Chip::new(item.column.label()).tint(match item.column {
                Column::Working => WORKING_TEXT,
                column => column.tint(),
            })),
        )
        .children((item.priority != Priority::None).then(|| {
            let chip = Chip::new(item.priority.label()).icon(&icons::FLAG_FILL);
            ui.chip(chip.tint(p.red))
        }))
        .child(
            ui.chip(
                Chip::new(runtime_label(item.runtime))
                    .icon(&icons::TERMINAL)
                    .tint(ACCENT_TEXT),
            ),
        );
    col()
        .w_full()
        .gap(10.0)
        .children(mission)
        .child(ui.strong_small(&place, p.text_dim))
        .child(ui.headline(&item.title).wrap())
        .child(chips)
        .children(item.pr.as_ref().map(|pr| ui.pull_request(pr)))
}

/// A part of the screen that wants something from you.
fn panel(ui: &Ui<'_>, title: &str, ink: ThemeColor, tint: ThemeColor) -> El {
    col()
        .w_full()
        .padding(14.0)
        .gap(10.0)
        .radius(radius::LG)
        .fill(tint.faded(0.07))
        .border(1.0, tint.faded(0.35))
        .child(ui.label(title, ink).role("heading"))
}

fn asks(ui: &Ui<'_>, item: &WorkItem, question: &Question) -> El {
    let p = &ui.theme.p;
    let id = item.id.clone();
    panel(ui, "The agent asks", p.amber, p.amber)
        .child(ui.body(&question.prompt))
        .child(
            ui.answers("card", &question.options, move |app, choice, tx| {
                app.answer(&id, choice, tx);
            }),
        )
        .child(
            ui.small(
                "Tap an answer to send it, or write your own below.",
                p.text_faint,
            )
            .wrap(),
        )
}

fn review(ui: &Ui<'_>, item: &WorkItem) -> El {
    let p = &ui.theme.p;
    panel(ui, "Ready for review", ACCENT_TEXT, p.accent)
        .child(ui.body(&item.summary))
        .child(row().w_full().child(ui.approve("card", &item.id)))
        .child(
            ui.small("Want changes? Tell the agent below.", p.text_faint)
                .wrap(),
        )
}

fn chat(ui: &Ui<'_>, item: &WorkItem) -> El {
    let title = format!("Chat with the agent on {}", item.id);
    let messages = ui.app.store.messages(&Chat::Card(item.id.clone()));
    let empty = messages
        .is_empty()
        .then(|| ui.dim("No messages yet. Anything you send goes to the agent on this card."));
    let rows = messages.iter().enumerate().map(|(i, each)| {
        let id = format!("{}-{i}", item.id);
        words(ui, &id, each, ui.width - 2.0 * SIDE)
    });
    col()
        .role("log")
        .label(title.clone())
        .w_full()
        .gap(10.0)
        .child(ui.label(&title, ui.theme.p.text_faint))
        .children(empty)
        .children(rows)
}
