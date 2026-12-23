//! The workbench's right side: the one thing the mission asks, over its chat.

use std::rc::Rc;

use clawban_domain::chat::text::flatten;
use clawban_domain::chat::transcript::ItemKind;
use clawban_domain::ids::QuestionId;
use clawban_domain::mission::Mission;
use clawban_domain::mission::phase::MissionPhase;
use clawban_engine::query::MissionState;
use clawban_kit::board::agent_claw;
use clawban_kit::markdown::Inline;
use clawban_kit::theme::Theme;
use clawban_kit::tokens::{SEMIBOLD, TypeRole, radius};
use clawban_kit::ui::icons::{self, glyph};
use clawban_kit::ui::{Button, rule};
use rune::{El, ScrollSpec, Tx, col, el, row};

use super::super::parts::{card, label, small, small_glyph};
use super::super::{approve, build, checks, tray};
use super::bay::Mate;
use super::blueprint::canvas_of;
use crate::screens::captain::conversation::{self, Room};
use crate::screens::captain::subject::{Subject, Who};
use crate::shell::sending::Sending;
use crate::shell::state::AppState;
use crate::shell::views::ring;

/// What the mission asks. It has the keyboard first, so the number keys work at once.
pub const ASKS: &str = "workbench-asks";

/// Which card the right side shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rail {
    Question,
    Approve,
    Build,
    Checks,
    /// Nothing waits on the user.
    CaughtUp,
}

impl Rail {
    pub const fn of(mission: &Mission) -> Self {
        if !mission.questions.is_empty() {
            return Self::Question;
        }
        match mission.phase {
            MissionPhase::Approve => Self::Approve,
            MissionPhase::Build => Self::Build,
            MissionPhase::Checks => Self::Checks,
            _ => Self::CaughtUp,
        }
    }
}

/// Whether there is something to read and decide, so the chat starts folded.
fn has_focus(mission: &Mission) -> bool {
    match Rail::of(mission) {
        Rail::Question | Rail::Approve => true,
        Rail::Build => !mission.acceptance.is_empty() || !mission.amendments.is_empty(),
        Rail::Checks | Rail::CaughtUp => mission.pending_amendments().next().is_some(),
    }
}

/// How tall the open chat is.
fn chat_height(height: f32, has_focus: bool) -> f32 {
    if has_focus {
        (height * 0.44).max(210.0)
    } else {
        (height * 0.68).max(260.0)
    }
}

pub fn view(
    app: &AppState,
    theme: &Rc<Theme>,
    (state, rail): (&MissionState<'_>, Rail),
    chat: &Subject,
    [width, height]: [f32; 2],
    layer: &mut Vec<El>,
) -> El {
    let p = &theme.p;
    let (board, mission) = (state.board, state.mission);
    let bench = app.missions().map(|missions| &missions.bench);
    let has_focus = has_focus(mission);
    let picked = bench.and_then(|bench| bench.chat_open);
    let typed = app.chats().and_then(|chats| chats.get(chat.thread()));
    // Something put in the box from elsewhere, like a mention, shows the box.
    let has_draft = typed.is_some_and(|chat| chat.can_send() || chat.is_waiting());
    let is_open = picked.unwrap_or(!has_focus || has_draft);
    let asks = match rail {
        Rail::Question => question(app, theme, state),
        Rail::Approve => vec![approve::view(app, theme, board, mission, true, layer)],
        Rail::Build => vec![build::view(app, theme, state, layer)],
        Rail::Checks => vec![checks::view(theme, board, mission)],
        Rail::CaughtUp => vec![caught_up(app, theme, state, chat)],
    };
    let mut focus = col().w_full().gap(10.0).children(asks);
    if let Some(bench) = bench {
        focus = focus.drawn_rect_into(&bench.claw.card);
    }
    let talk = is_open.then(|| {
        let height = chat_height(height, has_focus);
        let room = Room { width, height };
        col()
            .w_full()
            .h(height)
            .child(rule(theme))
            .child(conversation::view(app, theme, chat, room))
    });
    col()
        .w_full()
        .h_full()
        .fill(p.column.color())
        .child(
            ring(theme, col())
                .key(ASKS)
                .role("region")
                .label("What the mission asks")
                .focusable(true)
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec::default())
                .padding(12.0)
                .child(focus),
        )
        .child(rule(theme))
        .child(chat_bar(theme, chat, is_open, latest(app, chat)))
        .children(talk)
}

/// The queue, the question on show, and how to answer it.
fn question(app: &AppState, theme: &Theme, state: &MissionState<'_>) -> Vec<El> {
    let (board, mission) = (state.board, state.mission);
    let Some(asked) = app.asked(mission) else {
        return Vec::new();
    };
    let all = mission.questions.len();
    let is_first = mission.questions.first().is_some_and(|q| q.id == asked.id);
    let waiting = if is_first { all } else { 1 };
    let mut out = Vec::new();
    if all > 1 {
        out.push(queue(theme, mission, asked.id));
    }
    out.push(tray::decision(app, theme, (board, mission), asked, waiting));
    let options = asked.options.len().min(4);
    if options > 0 {
        let words = format!(
            "Press 1–{options} to lock an option, or expand chat below to ask the mate first."
        );
        out.push(small(theme, words, theme.p.text_faint).px(2.0));
    }
    out
}

/// "QUEUED DECISIONS D5 D6".
fn queue(theme: &Theme, mission: &Mission, on: QuestionId) -> El {
    let p = &theme.p;
    let style = theme.t.font_weight(TypeRole::Mono, SEMIBOLD);
    let numbers = mission.next_decision_number()..;
    let queued = numbers.zip(&mission.questions).map(|(number, asked)| {
        let (id, is_on) = (asked.id, asked.id == on);
        let (ink, fill, border) = if is_on {
            (p.text, p.selection_fill, p.selection_border)
        } else {
            (p.text_dim, p.card, p.hairline)
        };
        ring(theme, row())
            .key(format!("queued-{id}"))
            .role("tab")
            .label(format!("D{number}: {}", asked.question))
            .a11y_selected(is_on)
            .help(&asked.question)
            .focusable(true)
            .press_on_return()
            .on_press(move |app: &mut AppState, _: &mut Tx| {
                app.missions_mut().bench.asked = Some(id);
            })
            .px(6.0)
            .py(2.0)
            .radius(radius::SM)
            .fill(fill.color())
            .border(1.0, border.color())
            .child(theme.styled(format!("D{number}"), style, ink))
    });
    row()
        .role("tablist")
        .label("Queued decisions")
        .w_full()
        .flex_wrap()
        .center_y()
        .gap(5.0)
        .child(label(theme, "QUEUED DECISIONS"))
        .children(queued)
}

fn caught_up(app: &AppState, theme: &Theme, state: &MissionState<'_>, chat: &Subject) -> El {
    let p = &theme.p;
    let is_active = Mate::of(app, chat).is_active();
    let (tint, title, about) = if is_active {
        (
            p.blue,
            "Mate is updating the plan…",
            "The mission mate is incorporating your locked decisions and preparing the next question or blueprint update.",
        )
    } else {
        (
            p.green,
            "All caught up on decisions",
            "No open decisions right now. Use the chat below to steer the mate or add constraints.",
        )
    };
    let id = state.mission.id;
    let draw = (!canvas_of(state.board, state.mission)).then(|| {
        let draw = Button::secondary("Draw blueprint canvas")
            .key("caught-up-draw")
            .disabled(app.is_sending(&Sending::PlanCanvas(id)));
        let draw = draw.on_press(move |app: &mut AppState, tx| app.ask_for_plan_canvas(id, tx));
        row().child(draw.build(theme))
    });
    card(theme)
        .key("caught-up")
        .gap(8.0)
        .child(
            row()
                .center_y()
                .gap(8.0)
                .child(agent_claw(tint, theme.t.scaled(15.0), is_active))
                .child(theme.strong(title, TypeRole::Body, p.text).role("heading")),
        )
        .child(small(theme, about, p.text_dim))
        .children(draw)
}

/// The newest message of the chat, in one line.
fn latest(app: &AppState, chat: &Subject) -> Option<String> {
    let chat = app.chats()?.get(chat.thread())?;
    chat.thread.items().iter().rev().find_map(|item| {
        let ItemKind::Message { text, .. } = &item.kind else {
            return None;
        };
        // Enough for the widest side, however long the message is.
        let start: String = text.trim_start().chars().take(400).collect();
        let words = flatten(&Inline::plain(&start));
        (!words.is_empty()).then_some(words)
    })
}

/// Shows and folds the chat.
fn chat_bar(theme: &Theme, chat: &Subject, is_open: bool, latest: Option<String>) -> El {
    let p = &theme.p;
    let name = match chat.who {
        Who::Captain => "Board captain chat",
        _ => "Mission mate chat",
    };
    let (word, arrow) = if is_open {
        ("Hide", &icons::CHEVRON_DOWN)
    } else {
        ("Expand", &icons::CHEVRON_UP)
    };
    let latest = latest.map(|latest| {
        theme
            .text(format!("· {latest}"), TypeRole::Meta, p.text_faint)
            .truncate()
            .min_w(0.0)
            .shrink()
    });
    ring(theme, row())
        .key("workbench-chat")
        .role("button")
        .label(name)
        .expanded(is_open)
        .focusable(true)
        .press_on_return()
        .on_press(move |app: &mut AppState, _: &mut Tx| {
            app.missions_mut().bench.chat_open = Some(!is_open);
        })
        .w_full()
        .center_y()
        .gap(7.0)
        .px(12.0)
        .py(8.0)
        .fill(p.card.faded(0.5))
        .child(glyph(
            theme,
            &icons::BUBBLE_TEXT,
            TypeRole::Meta,
            p.text_dim,
        ))
        .child(theme.strong(name, TypeRole::Meta, p.text).shrink_by(0.0))
        .children(latest)
        .child(el().grow(1.0).min_w(4.0))
        .child(theme.text(word, TypeRole::Meta, p.text_dim).shrink_by(0.0))
        .child(small_glyph(theme, arrow, p.text_dim))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_open_chat_leaves_room_for_what_is_asked() {
        assert_eq!(chat_height(700.0, true).round(), 308.0);
        assert_eq!(chat_height(700.0, false).round(), 476.0);
        assert_eq!(chat_height(100.0, true), 210.0);
        assert_eq!(chat_height(100.0, false), 260.0);
    }
}
