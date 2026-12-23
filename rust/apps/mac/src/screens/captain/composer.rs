//! What stands under the transcript: the request the agent waits for, or the box to write to it in.

use clawban_domain::agent_runtime::RuntimeKind;
use clawban_domain::ids::{BoardId, ThreadId};
use clawban_engine::command::{PanelEdit, UiCommand};
use clawban_kit::chat::{FormActions, FormReply, request_form};
use clawban_kit::composer::{Composer, ComposerActions, ComposerKey, SendButton};
use clawban_kit::theme::Theme;
use clawban_kit::tokens::TypeRole;
use clawban_kit::ui::Button;
use clawban_kit::ui::icons::{self, glyph};
use rune::{El, Tx, col, el, row};

use super::chat::Chat;
use super::chats::{Chats, FIELD, region};
use super::recovery::Notice;
use super::subject::{Subject, Who};
use super::{mentions, model};
use crate::shell::command::Command;
use crate::shell::dictation;
use crate::shell::state::AppState;

/// What the form needs beside its questions, and the folded inbox.
const CHROME: f32 = 130.0;

/// How tall the inbox over the box may get in a panel this tall, so that all of it fits.
pub fn tray_height(panel: f32, has_form: bool) -> f32 {
    if has_form {
        (panel - CHROME).max(0.0) * 0.3
    } else {
        panel * 0.45
    }
}

/// The same for the form's questions.
pub fn form_height(panel: f32) -> f32 {
    (panel - CHROME).max(0.0) * 0.6
}

/// A turn that Stop can stop, and "steer" can go into.
fn is_active(chat: &Chat, subject: &Subject) -> bool {
    subject.runtime == RuntimeKind::T3 && chat.facts.queue.active.is_some()
}

/// What the empty box says.
pub fn placeholder(chat: &Chat, subject: &Subject) -> String {
    let who = subject.who.name();
    if !chat.files.is_empty() {
        "Add a message, or just send the files".to_owned()
    } else if chat.is_waiting() {
        format!("Message the {who} (waits until you've answered)…")
    } else if is_active(chat, subject) {
        format!("Message the {who} (⏎ queues, ⌘⇧⏎ steers)…")
    } else {
        format!("Message the {who}, @ for a card, / for a skill…")
    }
}

/// The form, or the box with what goes over it.
pub fn view(app: &AppState, theme: &Theme, subject: &Subject, chat: &Chat, panel: f32) -> El {
    let hairline = el().w_full().h(1.0).fill(theme.p.hairline.color());
    if let Some(form) = chat.open_form() {
        let form = request_form(theme, form, &form_actions(subject), form_height(panel));
        return col().key("request").w_full().child(hairline).child(form);
    }
    let list = mentions::list(app, subject, chat);
    let button = match is_active(chat, subject) && !chat.can_send() {
        true if chat.is_stopping => SendButton::Stopping,
        true => SendButton::Stop,
        false => SendButton::Send,
    };
    let mut composer = Composer::new(&chat.draft, placeholder(chat, subject))
        .files(&chat.attachments)
        .button(button);
    let providers = app.chats().map(Chats::providers).unwrap_or_default();
    for control in model::controls(theme, subject, chat, providers) {
        composer = composer.control(control);
    }
    for control in dictation::controls(
        app,
        theme,
        dictation::Target::Chat(subject.thread().clone()),
    ) {
        composer = composer.extra(control);
    }
    if !matches!(subject.who, Who::Agent(_)) {
        composer = composer.extra(copy_debug(theme, subject));
    }
    col()
        .key("message-box")
        .w_full()
        .child(hairline)
        .children(chat.notice.as_ref().map(|notice| {
            let chats = app.chats();
            let is_starting =
                chats.is_some_and(|chats| chats.starts.is_starting(subject.board, &subject.who));
            recovery(theme, subject, notice, is_starting)
        }))
        .children(list)
        .child(
            el().w_full()
                .padding(10.0)
                .child(composer.build(theme, actions(subject))),
        )
}

fn copy_debug(theme: &Theme, subject: &Subject) -> El {
    let subject = subject.clone();
    Button::icon(&icons::COPY, "Copy debug info")
        .key("copy-debug")
        .help("Copy debug info (inbox state, digests, recent chat) to paste into a bug report")
        .on_press(move |app: &mut AppState, tx| app.copy_debug_info(&subject, tx))
        .build(theme)
}

fn form_actions(subject: &Subject) -> FormActions<AppState> {
    let is_review = subject.who.is_review();
    let (of_form, replies, opens, writes) = (
        subject.thread().clone(),
        subject.clone(),
        subject.clone(),
        subject.thread().clone(),
    );
    FormActions::new(
        move |app: &mut AppState| {
            let form = app.chats_mut().chat(&of_form).form.as_mut();
            form.map(|(_, form)| form)
        },
        move |app: &mut AppState, reply: FormReply, tx: &mut Tx| {
            app.answer_request(&replies, &reply, tx);
        },
    )
    .on_open_url(move |app: &mut AppState, url, tx| {
        if is_review {
            app.open_review_link(url, tx);
        } else {
            app.open_chat_link(url, tx);
        }
    })
    .on_open_in_t3(move |app: &mut AppState, tx| app.open_in_runtime(&opens, tx))
    .on_write_message(move |app: &mut AppState, tx| {
        let chat = app.chats_mut().chat(&writes);
        chat.aside = chat.form.as_ref().map(|(id, _)| id.clone());
        tx.focus_when_shown_in(region(&writes), FIELD, false);
    })
}

fn actions(subject: &Subject) -> ComposerActions<AppState> {
    let on = |f: fn(&mut AppState, &Subject, &mut Tx)| {
        let subject = subject.clone();
        move |app: &mut AppState, tx: &mut Tx| f(app, &subject, tx)
    };
    let of_draft = subject.thread().clone();
    let (drops, pastes, keys, opens, removes) = (
        subject.thread().clone(),
        subject.thread().clone(),
        subject.clone(),
        subject.thread().clone(),
        subject.thread().clone(),
    );
    let actions = ComposerActions::new(
        move |app: &mut AppState| &mut app.chats_mut().chat(&of_draft).draft,
        on(|app, subject, tx| app.send_draft(subject, false, tx)),
    )
    .on_stop(on(|app, subject, tx| app.stop_turn(subject, tx)))
    .on_attach(on(|app, subject, tx| app.pick_files(subject.thread(), tx)))
    .on_drop_files(move |app: &mut AppState, files, tx| {
        app.attach_to_chat(&drops, files.to_vec(), tx);
    })
    .on_paste(move |app: &mut AppState, content, tx| app.paste_files(&pastes, content, tx))
    .on_key(move |app: &mut AppState, key, tx| app.composer_key(&keys, key, tx))
    .on_open_file(move |app: &mut AppState, at, tx| {
        let file = app.chats_mut().chat(&opens).files.get(at).cloned();
        if let Some(file) = file
            && let Err(why) = tx.open_path(&file)
        {
            app.warn(why.to_string(), tx);
        }
    })
    .on_remove_file(move |app: &mut AppState, at, tx| app.remove_file(&removes, at, tx));
    if subject.runtime == RuntimeKind::T3 {
        actions.on_steer(on(|app, subject, tx| app.send_draft(subject, true, tx)))
    } else {
        actions
    }
}

/// Why a message wasn't sent and what helps, over the box it went back into.
fn recovery(theme: &Theme, subject: &Subject, notice: &Notice, is_starting: bool) -> El {
    let p = &theme.p;
    let of = subject.clone();
    let start = notice.start.map(|label| {
        Button::primary(label)
            .key("recover-start")
            .busy(is_starting)
            .disabled(is_starting)
            .on_press(move |app: &mut AppState, tx| app.recover(&of, tx))
            .build(theme)
    });
    let of = subject.clone();
    let switch = notice.can_switch.then(|| {
        Button::secondary("Switch Thread…")
            .key("recover-switch")
            .on_press(move |app: &mut AppState, tx| match of.who {
                Who::Agent(card) => app.run(Command::SwitchCardThread(card), tx),
                _ => app.open_thread_picker(of.board, tx),
            })
            .build(theme)
    });
    let thread = subject.thread().clone();
    let close = Button::icon(&icons::XMARK, "Dismiss")
        .key("recover-dismiss")
        .on_press(move |app: &mut AppState, _| app.chats_mut().chat(&thread).notice = None);
    let words = col()
        .gap(2.0)
        .min_w(0.0)
        .shrink()
        .child(theme.strong(&notice.title, TypeRole::Body, p.red_text))
        .child(
            theme
                .text(&notice.detail, TypeRole::Meta, p.text_dim)
                .wrap(),
        );
    let top = row()
        .w_full()
        .gap(8.0)
        .child(glyph(theme, &icons::WARNING_FILL, TypeRole::Body, p.red_text).a11y_hidden())
        .child(words)
        .child(el().grow(1.0))
        .child(close.build(theme));
    let has_acts = start.is_some() || switch.is_some();
    let acts = has_acts.then(|| row().gap(8.0).children(start).children(switch));
    col()
        .key("recovery")
        .role("alert")
        .label(format!("{}. {}", notice.title, notice.detail))
        .w_full()
        .gap(8.0)
        .px(12.0)
        .py(8.0)
        .fill(p.red.faded(0.08))
        .child(top)
        .children(acts)
}

impl AppState {
    /// Keys the list over the box takes. Without a list, Escape goes back to the board.
    pub fn composer_key(&mut self, subject: &Subject, key: ComposerKey, tx: &mut Tx) -> bool {
        if self.view().is_none() {
            return false;
        }
        let thread = subject.thread();
        let token = mentions::token(self.chats_mut().chat(thread));
        self.chats_mut().chat(thread).picker.follow(token);
        let found = self.chats().and_then(|chats| {
            let chat = chats.get(thread)?;
            mentions::matches(self, chats, subject.board, chat)
        });
        let picker = &mut self.chats_mut().chat(thread).picker;
        let Some(found) = found else {
            if key == ComposerKey::Escape {
                if subject.who.is_review() {
                    self.leave_review_chat(tx);
                } else {
                    self.leave_panel(subject.board, tx);
                }
                return true;
            }
            return false;
        };
        match key {
            ComposerKey::Up => picker.step(false, found.choices.len()),
            ComposerKey::Down => picker.step(true, found.choices.len()),
            ComposerKey::Escape => picker.close(),
            ComposerKey::Tab | ComposerKey::Submit => {
                if let Some((_, choice)) = found.choices.get(picker.highlight) {
                    mentions::choose(self, thread, found.range.len(), &choice.text, tx);
                }
            }
        }
        true
    }

    /// Escape leaves the Shipping Yard for the board, and closes a docked panel.
    pub fn leave_panel(&mut self, board: BoardId, tx: &mut Tx) {
        if super::subject::panel(self, board).shipping_yard {
            let edit = PanelEdit::ShippingYard(false);
            self.apply(UiCommand::Panel { board, edit }, tx);
        } else {
            self.run(Command::ClosePanel, tx);
        }
    }

    /// Inserts a Hex dictation transcript into a chat composer and focuses it.
    pub fn insert_chat_dictation(&mut self, thread: &ThreadId, text: &str, tx: &mut Tx) {
        dictation::insert_transcript(&mut self.chats_mut().chat(thread).draft, text);
        tx.focus_when_shown_in(region(thread), FIELD, false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_form_and_an_open_inbox_fit_in_the_panel() {
        for panel in [300.0, 480.0, 640.0, 900.0, 1400.0] {
            let docked = tray_height(panel, true) + form_height(panel) + CHROME;
            assert!(docked <= panel, "{docked} in {panel}");
        }
        assert!((tray_height(800.0, false) - 360.0).abs() < 0.01);
        assert!(tray_height(100.0, true).abs() < f32::EPSILON);
    }
}
