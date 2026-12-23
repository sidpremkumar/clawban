//! One chat, whoever it is with: the transcript, what the agent is doing, and what is docked under it.

use std::rc::Rc;

use clawban_domain::board::Board;
use clawban_kit::theme::Theme;
use rune::{Cx, El, col, el};

use super::composer;
use super::pull_card;
use super::subject::{Subject, Who};
use super::transcript::{self, Draw};
use crate::screens::inbox;
use crate::shell::state::AppState;
use crate::shell::toolbar;

/// How wide a line of a chat gets in a wide panel.
const READABLE: f32 = 860.0;

/// The room a chat is drawn in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Room {
    pub width: f32,
    pub height: f32,
}

impl Room {
    /// A panel this wide beside the board.
    pub fn docked(width: f32, cx: &Cx<AppState>) -> Self {
        let bar = toolbar::HEIGHT;
        Self {
            width,
            height: (cx.window_height() - bar).max(0.0),
        }
    }

    /// The room another screen gives a chat. It is known once the chat was laid out there.
    pub fn standing_in(self, laid_out: Option<[f32; 2]>) -> Self {
        laid_out.map_or(self, |[width, height]| Self { width, height })
    }
}

pub fn view(app: &AppState, theme: &Rc<Theme>, subject: &Subject, room: Room) -> El {
    let (opened, thread) = (subject.clone(), subject.thread().clone());
    let mount = el()
        .key(format!("reads-{thread}"))
        .on_mount(move |app: &mut AppState, tx| app.open_chat_of(opened.clone(), tx))
        .on_unmount(move |app: &mut AppState, _| app.close_chat_of(&thread));
    let empty = super::chat::Chat::default();
    let Some(chats) = app.chats() else {
        return mount;
    };
    let chat = chats.get(subject.thread()).unwrap_or(&empty);
    let width = room.width.min(READABLE);
    let draw = Draw {
        app,
        theme,
        chats,
        subject,
        pictures: chats.pictures.in_chat(subject.thread()),
        width,
    };
    let bar = chat
        .open_form()
        .is_none()
        .then(|| transcript::run_bar(&draw, chat))
        .flatten();
    // The board's inbox stands between the captain's transcript and the box.
    let tray = (subject.who == Who::Captain).then(|| {
        let tallest = composer::tray_height(room.height, chat.open_form().is_some());
        inbox::dock(app, theme, width, tallest)
    });
    let body = col()
        .w(width)
        .h_full()
        .child(mount)
        .child(transcript::view(&draw, chat))
        .children(bar)
        .children(tray.flatten())
        .child(composer::view(app, theme, subject, chat, room.height));
    let thread = subject.thread().clone();
    let hovers = thread.clone();
    let dropping = chat.dropping.then(|| drop_overlay(theme));
    col()
        .key(super::chats::region(&thread))
        .role("region")
        .label(format!("Chat with the {}", subject.who.name()))
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .items_center()
        .on_drop_files(move |app: &mut AppState, files, tx| {
            app.chats_mut().chat(&thread).dropping = false;
            app.attach_to_chat(&thread, files.to_vec(), tx);
        })
        .on_drop_hover(move |app: &mut AppState, over, _| {
            app.chats_mut().chat(&hovers).dropping = over;
        })
        .child(body)
        .children(dropping)
        .children(pull_card::view(app, theme, subject))
}

fn drop_overlay(theme: &Theme) -> El {
    use clawban_kit::tokens::{TypeRole, radius};
    use clawban_kit::ui::icons::{self, glyph};
    let p = &theme.p;
    let face = rune::row()
        .w_full()
        .h_full()
        .center()
        .gap(6.0)
        .radius(radius::LG)
        .border(1.5, p.focus_ring.color())
        .fill(p.selection_fill.color())
        .child(glyph(theme, &icons::PAPERCLIP, TypeRole::Body, p.text))
        .child(theme.strong("Drop files to attach", TypeRole::Body, p.text));
    el().absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .padding(6.0)
        .inert()
        .child(face)
}

/// Whether the board has somewhere to start a captain in.
pub const fn has_workspace(board: &Board) -> bool {
    board.t3.is_some() || board.rex.is_some()
}
