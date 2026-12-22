//! Cards for the things you act on: a mission, an agent's question, a review and a mission's decision. Captain shows
//! them in the chat, and the inbox in a list.

use clawban_domain::mission::phase::MissionPhase;
use clawban_kit::theme::ThemeColor;
use clawban_kit::tokens::{BOLD, TypeRole};
use clawban_kit::ui::icons::{self, glyph};
use clawban_kit::ui::{Button, counted, status_dot};
use rune::{El, col, el, row};

use super::Ui;
use super::parts::TOUCH;
use crate::app::App;
use crate::state::model::{
    Attachment, Column, Mission, Question, WorkItem, phase_label, phase_tint,
};
use crate::state::nav::Thread;
use crate::theme::ACCENT_TEXT;

/// What a message has under it, as it stands now. Once it is dealt with, that is a line that says so.
pub fn attachment(ui: &Ui<'_>, key: &str, attachment: &Attachment) -> Option<El> {
    let store = &ui.app.store;
    // A mission's own chat needn't say which mission.
    let names_mission = ui.app.nav.thread == Thread::Board;
    Some(match attachment {
        Attachment::Mission(id) => mission(ui, key, store.mission(id)?),
        Attachment::Card(id) => {
            let item = store.card(id)?;
            if item.is_waiting() {
                waiting(ui, key, item, names_mission)
            } else {
                let open = id.clone();
                let text = format!("{} · {}", item.id, item.summary);
                done(ui, key, &item.id, text, move |app| app.open_card(&open))
            }
        }
        Attachment::Decision(id) => {
            let mission = store.mission(id)?;
            if let Some(question) = &mission.question {
                return Some(decision(ui, key, mission, question, names_mission));
            }
            let last = mission.decisions.last()?;
            let thread = Thread::Mission(id.clone());
            let text = format!("{} recorded · {}", last.id, last.text);
            done(ui, key, id, text, move |app| {
                app.open_thread(thread.clone())
            })
        }
    })
}

/// What a card becomes once it is dealt with.
fn done(ui: &Ui<'_>, key: &str, id: &str, text: String, open: impl Fn(&mut App) + 'static) -> El {
    let p = &ui.theme.p;
    let mark = glyph(
        &ui.theme,
        &icons::CHECK_CIRCLE_FILL,
        TypeRole::Body,
        p.green,
    );
    let words = ui.dim(&text).max_lines(2).grow(1.0).min_w(0.0);
    let line = row()
        .w_full()
        .min_h(TOUCH - 28.0)
        .center_y()
        .gap(8.0)
        .child(mark.shrink_by(0.0))
        .child(words)
        .child(ui.chevron());
    let face = ui.card(None).child(line);
    ui.tap(face, format!("{key}-done-{id}"), text, move |app, _| {
        open(app)
    })
}

/// "BUILD · stage 2 of 4".
pub fn phase(ui: &Ui<'_>, mission: &Mission, cards: &[&WorkItem]) -> El {
    let tint = phase_tint(mission.phase);
    let stage = (mission.phase == MissionPhase::Build && !cards.is_empty()).then(|| {
        let done = done_count(cards);
        let at = (done + 1).min(cards.len());
        let stage = format!("· stage {at} of {}", cards.len());
        ui.theme.text(stage, TypeRole::Micro, tint)
    });
    row()
        .shrink_by(0.0)
        .center_y()
        .gap(5.0)
        .px(8.0)
        .py(3.0)
        .radius(11.0)
        .fill(tint.faded(0.13))
        .child(ui.label(phase_label(mission.phase), tint))
        .children(stage)
}

fn done_count(cards: &[&WorkItem]) -> usize {
    let done = cards.iter().filter(|card| card.column == Column::Done);
    done.count()
}

/// A piece for each stage, in the colour of where its card is.
pub fn stage_bar(ui: &Ui<'_>, cards: &[&WorkItem]) -> El {
    let p = &ui.theme.p;
    let piece = |card: &&WorkItem| {
        let color = match card.column {
            Column::Backlog => p.hairline,
            column => column.tint(),
        };
        el().grow(1.0).h(6.0).radius(3.0).fill(color.color())
    };
    let bar = row()
        .w_full()
        .gap(4.0)
        .a11y_hidden()
        .children(cards.iter().map(piece));
    let says = format!(
        "{} of {} done",
        done_count(cards),
        counted(cards.len(), "stage")
    );
    col()
        .w_full()
        .gap(6.0)
        .child(bar)
        .child(ui.small(&says, p.text_faint))
}

/// A mission at a glance. It opens the mission's chat.
fn mission(ui: &Ui<'_>, key: &str, mission: &Mission) -> El {
    let (theme, p) = (&ui.theme, &ui.theme.p);
    let store = &ui.app.store;
    let (cards, waiting) = (store.cards_of(mission), store.waiting_in(mission));
    let (tint, says) = match waiting {
        0 => (p.green, "Running on its own".to_owned()),
        1 => (p.amber, "1 thing needs you".to_owned()),
        many => (p.amber, format!("{many} things need you")),
    };
    let ink = if waiting > 0 { tint } else { p.text_dim };
    let goal = ui.dim(&mission.goal).max_lines(2);
    let face = ui
        .card((waiting > 0).then_some(p.amber))
        .gap(10.0)
        .child(
            row()
                .w_full()
                .center_y()
                .child(phase(ui, mission, &cards))
                .child(el().grow(1.0))
                .child(ui.chevron()),
        )
        .child(
            col()
                .w_full()
                .gap(3.0)
                .child(theme.styled(
                    &*mission.title,
                    theme.t.font_weight(TypeRole::Title, BOLD),
                    p.text,
                ))
                .child(goal),
        )
        .children((!cards.is_empty()).then(|| stage_bar(ui, &cards)))
        .child(
            row()
                .center_y()
                .gap(8.0)
                .child(status_dot(tint, 7.0))
                .child(ui.strong_small(&says, ink)),
        );
    let thread = Thread::Mission(mission.id.clone());
    let label = format!("{}, {says}", mission.title);
    ui.tap(
        face,
        format!("{key}-mission-{}", mission.id),
        label,
        move |app, _| app.open_thread(thread.clone()),
    )
    .description(mission.goal.clone())
}

/// "QUESTION · Review before merge · CLW-212", and what it is about under it. It opens that.
fn kicker(ui: &Ui<'_>, kind: &str, tint: ThemeColor, detail: &str, title: &str) -> El {
    let p = &ui.theme.p;
    let detail = ui
        .small(&format!("· {detail}"), p.text_faint)
        .shrink()
        .min_w(0.0)
        .truncate();
    col()
        .w_full()
        .gap(5.0)
        .child(
            row()
                .w_full()
                .center_y()
                .gap(6.0)
                .child(ui.label(kind, tint).shrink_by(0.0))
                .child(detail)
                .child(el().grow(1.0))
                .child(ui.chevron()),
        )
        .child(ui.theme.strong(title, TypeRole::Body, p.text).wrap())
}

/// The captain needs a decision before it can plan on.
pub fn decision(
    ui: &Ui<'_>,
    key: &str,
    mission: &Mission,
    question: &Question,
    names_mission: bool,
) -> El {
    let p = &ui.theme.p;
    let detail = if names_mission {
        format!("{} · planning", mission.title)
    } else {
        "the captain is planning".to_owned()
    };
    let (thread, id) = (Thread::Mission(mission.id.clone()), mission.id.clone());
    let key = format!("{key}-decide-{id}");
    let head = kicker(ui, "Decision", p.amber, &detail, &question.prompt);
    let head = ui.tap(
        head,
        format!("{key}-open"),
        format!("Decision, {detail}: {}", question.prompt),
        move |app, _| app.open_thread(thread.clone()),
    );
    let answers = ui.answers(&key, &question.options, move |app, choice, tx| {
        app.decide(&id, choice, tx);
    });
    ui.card(Some(p.amber)).key(key).child(head).child(answers)
}

/// A card that waits for you, with what to do about it: answers to pick from, or a review to approve.
pub fn waiting(ui: &Ui<'_>, key: &str, item: &WorkItem, names_mission: bool) -> El {
    let p = &ui.theme.p;
    let mission = ui.app.store.mission_of(&item.id).filter(|_| names_mission);
    let detail = match mission {
        Some(mission) => format!("{} · {}", mission.title, item.id),
        None => item.id.clone(),
    };
    let (kind, tint, border) = if item.column == Column::NeedsYou {
        ("Question", p.amber, p.amber)
    } else {
        ("Review", ACCENT_TEXT, p.accent)
    };
    let key = format!("{key}-waiting-{}", item.id);
    let id = item.id.clone();
    let head = ui.tap(
        kicker(ui, kind, tint, &detail, &item.title),
        format!("{key}-open"),
        format!("{kind}, {detail}: {}", item.title),
        move |app, _| app.open_card(&id),
    );
    let face = ui.card(Some(border)).key(key.clone()).child(head);
    if let Some(question) = item.open_question() {
        let id = item.id.clone();
        return face.child(ui.dim(&question.prompt)).child(ui.answers(
            &key,
            &question.options,
            move |app, choice, tx| {
                app.answer(&id, choice, tx);
            },
        ));
    }
    if item.column != Column::Review {
        return face;
    }
    let id = item.id.clone();
    let look = Button::secondary("Look first")
        .key(format!("{key}-look"))
        .on_press(move |app: &mut App, _| app.open_card(&id))
        .build(&ui.theme);
    face.child(ui.dim(&item.summary))
        .children(item.pr.as_ref().map(|pr| ui.pull_request(pr)))
        .child(if ui.narrow() {
            // Each in a row of its own, so it is as wide as that.
            let approve = row().w_full().child(ui.approve(&key, &item.id));
            col().w_full().gap(8.0).child(approve).child(look)
        } else {
            row()
                .w_full()
                .gap(8.0)
                .child(ui.approve(&key, &item.id))
                .child(look)
        })
}
