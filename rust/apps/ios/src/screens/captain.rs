//! Home: the chat with the board's captain. The captain brings missions, questions and reviews into it as live cards,
//! so most things can be done right here. The strip on top switches to a mission's own chat.

use clawban_kit::chat::{
    ChatActions, ChatBlock, ChatCx, ChatItem, ItemKind, NoLookup, Speaker, chat_block,
};
use clawban_kit::theme::ThemeColor;
use clawban_kit::tokens::TypeRole;
use clawban_kit::ui::icons::{self, glyph};
use clawban_kit::ui::{EmptyState, status_dot};
use rune::{El, KeyboardDismissMode, ScrollSpec, col, el, row};

use super::parts::{SIDE, TOUCH};
use super::{Ui, header, mission, work};
use crate::app::App;
use crate::state::model::{ChatMessage, phase_tint};
use crate::state::nav::Thread;
use crate::theme::ACCENT_TEXT;
use clawban_domain::chat::provenance::Provenance;
use clawban_domain::mission::phase::MissionPhase;

/// The key of a thread's chat. Each is its own, so each opens at its newest message.
pub fn scroll_key(thread: &Thread) -> String {
    match thread {
        Thread::Board => "chat".into(),
        Thread::Mission(id) => format!("chat-{id}"),
    }
}

pub fn captain(ui: &Ui<'_>) -> El {
    let app = ui.app;
    let nav = &app.nav;
    let mission = match &nav.thread {
        Thread::Mission(id) => app.store.mission(id),
        Thread::Board => None,
    };
    let from = match &nav.thread {
        Thread::Mission(_) => Provenance::MissionMate,
        Thread::Board => Provenance::Captain,
    };
    let messages = app.store.messages(&nav.chat(&app.store.board().id));
    let rows = messages.iter().enumerate().map(|(i, each)| {
        let id = format!("{}-{i}", scroll_key(&nav.thread));
        message(ui, &id, each, from)
    });
    let said = if messages.is_empty() {
        empty(ui)
    } else {
        col().w_full().px(SIDE).py(14.0).gap(14.0).children(rows)
    };
    let chat = col()
        .key(scroll_key(&nav.thread))
        .role("log")
        .label("Chat")
        .w_full()
        // What the rest leaves, however long it is, and enough to see and scroll under a mission's plan.
        .h(0.0)
        .grow(1.0)
        .min_h(if mission.is_some() { TOUCH } else { 0.0 })
        .scroll(ScrollSpec::stick_bottom())
        .keyboard_dismiss_mode(KeyboardDismissMode::Interactive)
        .child(said);
    let placeholder = if mission.is_some() {
        "Message this mission's mate"
    } else {
        "Message the captain"
    };
    let composer = ui.composer(
        "captain-composer",
        &app.drafts.captain,
        placeholder,
        |app| &mut app.drafts.captain,
        App::send_to_captain,
    );
    let screen = col().key("captain");
    let screen = if ui.cramped {
        screen
    } else {
        screen
            .child(header::header(ui))
            .child(threads(ui))
            .children(mission.map(|each| mission::plan(ui, each)))
    };
    screen.child(chat).child(composer)
}

/// Nobody has said anything here yet.
fn empty(ui: &Ui<'_>) -> El {
    EmptyState::new(&icons::SPARKLES, "No messages yet")
        .body("Anything you send goes to this board's captain.")
        .build(&ui.theme)
        .h_full()
}

/// The board's captain, then a chip for each open mission. An amber dot is one that needs you.
fn threads(ui: &Ui<'_>) -> El {
    let (theme, p) = (&ui.theme, &ui.theme.p);
    let chip = |thread: Thread, name: &str, lead: El| {
        let selected = ui.app.nav.thread == thread;
        let (fill, border, ink) = if selected {
            (p.accent.faded(0.22), p.accent.faded(0.6), p.text)
        } else {
            (p.card.color(), p.card_border.color(), p.text_dim)
        };
        let face = row()
            .shrink_by(0.0)
            .min_h(34.0)
            .center_y()
            .gap(6.0)
            .px(12.0)
            .radius(17.0)
            .fill(fill)
            .border(1.0, border)
            .child(lead)
            .child(ui.strong_small(name, ink));
        // The chip is smaller than a finger; what can be pressed isn't.
        let reach = row().shrink_by(0.0).min_h(TOUCH).center_y().child(face);
        let key = format!("thread-{}", scroll_key(&thread));
        ui.tap(reach, key, name, move |app, _| {
            app.open_thread(thread.clone())
        })
        .checked(selected)
    };
    let board = chip(
        Thread::Board,
        "Board captain",
        glyph(theme, &icons::SPARKLES, TypeRole::Micro, p.text_dim),
    );
    let missions = ui
        .app
        .store
        .board_missions()
        .filter(|mission| mission.phase != MissionPhase::Done)
        .map(|mission| {
            let waits = ui.app.store.waiting_in(mission) > 0;
            let tint = phase_tint(mission.phase);
            let dot = if waits { p.amber } else { tint.thinned(0.7) };
            let chip = chip(
                Thread::Mission(mission.id.clone()),
                &mission.title,
                status_dot(dot, 7.0),
            );
            if waits {
                chip.description("Needs you")
            } else {
                chip
            }
        });
    let strip = row().key("threads").w_full().scroll_x().child(
        row()
            .shrink_by(0.0)
            .gap(8.0)
            .px(SIDE)
            .py(3.0)
            .child(board)
            .children(missions),
    );
    col()
        .w_full()
        .shrink_by(0.0)
        .fill(p.toolbar.color())
        .child(strip)
        .child(ui.rule())
}

/// The sparkles in a circle that stand for the captain.
fn avatar(ui: &Ui<'_>) -> El {
    el().size(22.0, 22.0)
        .shrink_by(0.0)
        .radius(11.0)
        .center()
        .fill(ui.theme.p.accent.faded(0.15))
        .child(glyph(
            &ui.theme,
            &icons::SPARKLES,
            TypeRole::Micro,
            ACCENT_TEXT,
        ))
}

/// The words of a message, by the kit's chat.
pub fn words(ui: &Ui<'_>, id: &str, message: &ChatMessage, width: f32) -> El {
    let actions = ChatActions::new(
        |app: &mut App| &mut app.chat,
        |_, url, tx| {
            // Nothing to do about a link that no app opens.
            tx.open_url(url).ok();
        },
    );
    let cx = ChatCx {
        theme: &ui.theme,
        state: &ui.app.chat,
        actions: &actions,
        lookup: &NoLookup,
        width,
    };
    let speaker = if message.from_user {
        Speaker::User
    } else {
        Speaker::Agent
    };
    let kind = ItemKind::Message {
        speaker,
        text: message.read.clone(),
        images: Vec::new(),
    };
    chat_block(&cx, &ChatBlock::Item(ChatItem::new(id, kind)))
}

/// A message of a chat, headed by who it is `from` unless it is yours.
fn message(ui: &Ui<'_>, id: &str, message: &ChatMessage, from: Provenance) -> El {
    let words = words(ui, id, message, ui.width - 2.0 * SIDE);
    if message.from_user {
        return words;
    }
    let ink: ThemeColor = ui.theme.p.text_faint;
    let who = row()
        .center_y()
        .gap(7.0)
        .child(avatar(ui))
        .child(ui.strong_small(from.label(), ink));
    let cards = message
        .attachments
        .iter()
        .map(|each| work::attachment(ui, id, each));
    col()
        .key(id)
        .w_full()
        .gap(10.0)
        .child(who)
        .child(words)
        .children(cards.flatten())
}
