//! The transcript and what stands under it: messages on their way, T3's queue, and what the agent is doing now.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;

use clawban_domain::agent_runtime::RuntimeKind;
use clawban_engine::outbound::ThreadAct;
use clawban_integrations::t3::db::queue::{Push, QueuedRun};
use clawban_integrations::t3::transcript::RunState;
use clawban_kit::chat::{
    self, ChatBlock, ChatCx, ChatItem, ChatState, ItemKind, MessageText, Speaker, chat_block,
};
use clawban_kit::effects::{pulse_dot, shimmer, spinner};
use clawban_kit::theme::{Theme, ThemeColor};
use clawban_kit::tokens::{TypeRole, radius};
use clawban_kit::ui::icons::{self, glyph};
use clawban_kit::ui::{Button, ErrorState};
use rune::{El, Icon, LiveRegion, ScrollSpec, Tx, col, el, memo, row};

use super::chat::{Chat, Fate, Post, Scrolled, Status};
use super::chats::{Chats, TRANSCRIPT};
use super::link_copy;
use super::subject::Subject;
use super::window::Sample;
use crate::shell::state::AppState;
use crate::shell::views;

/// What drawing a chat needs, beside the chat.
pub struct Draw<'a> {
    pub theme: &'a Rc<Theme>,
    pub chats: &'a Chats,
    pub subject: &'a Subject,
    pub width: f32,
}

/// Everything a row reads that isn't in the row, so an unchanged one isn't built again.
fn surroundings(draw: &Draw<'_>) -> u64 {
    let mut hash = DefaultHasher::new();
    let theme = draw.theme;
    theme.p.id.hash(&mut hash);
    theme.p.dark.hash(&mut hash);
    theme.t.scaled(100.0).to_bits().hash(&mut hash);
    draw.width.to_bits().hash(&mut hash);
    draw.chats.pictures.version.hash(&mut hash);
    hash.finish()
}

pub fn view(draw: &Draw<'_>, chat: &Chat) -> El {
    let theme = draw.theme;
    let thread = draw.subject.thread().clone();
    let key = format!("transcript-{thread}");
    let body = match &chat.status {
        Status::Loading => loading(theme, draw.width),
        Status::Failed(why) => return failed(draw, why),
        Status::Missing => said(theme, missing(draw.subject.runtime)),
        Status::Ready if is_empty(chat) => said(theme, "No messages yet."),
        Status::Ready => rows(draw, chat),
    };
    let scroller = col()
        .key(TRANSCRIPT)
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .px(14.0)
        .py(12.0)
        .gap(12.0)
        .scroll(ScrollSpec::stick_bottom())
        .scroll_anchor()
        .on_scroll_offset_state(move |app: &mut AppState, pos, tx| {
            let chat = app.chats_mut().chat(&thread);
            match chat.scrolled(Sample::of(pos)) {
                Scrolled::Same => tx.live_only(),
                Scrolled::Turned => {}
                Scrolled::ShowsMore(first) => tx.keep_on_screen(format!("chat-{first}")),
            }
        })
        .child(body)
        .children(waiting(draw, chat));
    let latest = (chat.unpinned && chat.status == Status::Ready).then(|| jump(theme, draw.subject));
    el().key(key)
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(col().w_full().h_full().child(scroller))
        .children(latest)
}

fn is_empty(chat: &Chat) -> bool {
    chat.thread.items().is_empty() && chat.posts.is_empty() && chat.facts.queue.queued.is_empty()
}

const fn missing(runtime: RuntimeKind) -> &'static str {
    match runtime {
        RuntimeKind::T3 => "T3 can't find this thread any more.",
        RuntimeKind::Rex => "Rex can't find this pane any more.",
    }
}

fn said(theme: &Theme, text: &str) -> El {
    row().w_full().pt(30.0).justify_center().child(
        theme
            .text(text, TypeRole::Body, theme.p.text_dim)
            .role("status"),
    )
}

/// The shape of a chat to come.
fn loading(theme: &Theme, width: f32) -> El {
    let bubble = |wide: f32| {
        let wide = wide.min((width - 28.0).max(0.0));
        let face = el().w(wide).h(44.0).fill(theme.p.ink().faded(0.06));
        shimmer(theme, wide, radius::LG, face).a11y_hidden()
    };
    col()
        .w_full()
        .gap(12.0)
        .role("status")
        .label("Loading the chat")
        .busy(true)
        .live_region(LiveRegion::Polite)
        .child(row().w_full().child(bubble(220.0)))
        .child(row().w_full().justify_end().child(bubble(280.0)))
        .child(row().w_full().child(bubble(160.0)))
}

fn failed(draw: &Draw<'_>, why: &str) -> El {
    let subject = draw.subject.clone();
    let retry = Button::secondary("Try Again")
        .key("chat-retry")
        .on_press(move |app: &mut AppState, tx| app.retry_chat(&subject, tx));
    let state = ErrorState::new("Couldn't load this chat")
        .reason(why)
        .retry(retry);
    el().w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(state.build(draw.theme))
}

fn chat_cx<'a>(draw: &'a Draw<'_>, state: &'a ChatState) -> ChatCx<'a, AppState> {
    ChatCx {
        theme: draw.theme,
        state,
        actions: &draw.chats.actions,
        lookup: &draw.chats.pictures,
        width: draw.width - 28.0,
    }
}

fn rows(draw: &Draw<'_>, chat: &Chat) -> El {
    let hidden = chat.hidden();
    let earlier = (hidden > 0).then(|| {
        let thread = draw.subject.thread().clone();
        let label = format!("Show earlier messages ({hidden} hidden)");
        let button = Button::secondary(label)
            .leading(&icons::CHEVRON_UP)
            .key("show-earlier")
            .on_press(move |app: &mut AppState, tx| {
                if let Some(first) = app.chats_mut().chat(&thread).show_earlier() {
                    tx.keep_on_screen(format!("chat-{first}"));
                }
            });
        row()
            .w_full()
            .justify_center()
            .child(button.build(draw.theme))
    });
    let around = surroundings(draw);
    let state = &draw.chats.state;
    let copied = copied(state);
    let blocks = chat.rows().rows().iter().map(|line| {
        // Only what of the state is about this row.
        let version = (line.version, around, folds(state, &copied, &line.block));
        let build = || {
            #[cfg(test)]
            draw.chats.built.set(draw.chats.built.get() + 1);
            let block = chat_block(&chat_cx(draw, state), &line.block);
            link_copy::on(block, &line.block, draw.subject.thread())
        };
        memo(format!("chat-{}", line.block.id()), version, build)
    });
    let blocks: Vec<El> = blocks.collect();
    col()
        .role("log")
        .label("Chat")
        .w_full()
        .gap(12.0)
        .children(earlier)
        .children(blocks)
}

/// What the kit puts before an id for each thing that unfolds: a step, a long message, an agent's work, a note.
const FOLDS: [&str; 4] = ["", "all-", "work-", "note-"];

/// What is unfolded in a row and whether something in it was just copied, in few bytes.
fn folds(state: &ChatState, copied: &str, block: &ChatBlock) -> u64 {
    let mut hash = DefaultHasher::new();
    let mut note = |id: &str| {
        for fold in FOLDS {
            state.is_unfolded(&format!("{fold}{id}")).hash(&mut hash);
        }
        if copied.contains(id) {
            copied.hash(&mut hash);
        }
    };
    note(block.id());
    if let ChatBlock::Activity { items, .. } = block {
        items.iter().for_each(|item| note(&item.id));
    }
    hash.finish()
}

/// The kit keeps what was copied to itself; only that it changed matters here.
fn copied(state: &ChatState) -> String {
    let text = format!("{state:?}");
    text.split_once("copied")
        .map(|(_, rest)| rest.to_owned())
        .unwrap_or_default()
}

/// T3's queue, then what was sent that T3 doesn't show yet.
fn waiting(draw: &Draw<'_>, chat: &Chat) -> Vec<El> {
    let queue = chat.facts.queue.queued.iter();
    let queued = queue.map(|run| queued(draw, chat, run));
    queued
        .chain(chat.posts.iter().map(|post| posted(draw, post)))
        .collect()
}

fn bubble(draw: &Draw<'_>, id: &str, text: &str, pictures: &[String]) -> El {
    let text = MessageText::new(Speaker::User, text, &Default::default());
    let images = pictures.iter().map(|path| chat::ChatImage {
        media: super::thread::picture(path, path),
        sent_as_path: true,
    });
    let kind = ItemKind::Message {
        speaker: Speaker::User,
        text: Rc::new(text),
        images: images.collect(),
    };
    let item = ChatBlock::Item(ChatItem::new(id, kind));
    chat_block(&chat_cx(draw, &draw.chats.state), &item)
}

fn posted(draw: &Draw<'_>, post: &Post) -> El {
    let theme = draw.theme;
    let words = if post.text.is_empty() {
        "(files)"
    } else {
        &post.text
    };
    let pictures: Vec<_> = post
        .files
        .iter()
        .filter(|file| file.is_image)
        .map(|file| file.path.display().to_string())
        .collect();
    let bubble = bubble(draw, &format!("post-{}", post.id), words, &pictures);
    let below = match &post.fate {
        Fate::Sending => Some(theme.text("Sending…", TypeRole::Micro, theme.p.text_faint)),
        Fate::Sent => None,
        Fate::NotSent(notice) => {
            let (thread, id) = (draw.subject.thread().clone(), post.id);
            let again = Button::icon(&icons::ARROW_UTURN_LEFT, "Put it back in the message box")
                .key(format!("take-back-{id}"))
                .on_press(move |app: &mut AppState, tx| {
                    app.chats_mut().chat(&thread).take_back(id);
                    tx.focus(super::chats::FIELD, false);
                });
            let line = theme.text("not sent (dry run)", TypeRole::Micro, theme.p.amber_text);
            Some(
                row()
                    .center_y()
                    .gap(6.0)
                    .max_w(draw.width - 28.0)
                    .child(line.shrink_by(0.0))
                    .child(notice.badge(theme).min_w(0.0).shrink())
                    .child(again.build(theme)),
            )
        }
    };
    col()
        .key(format!("posted-{}", post.id))
        .w_full()
        .items_end()
        .gap(3.0)
        .child(bubble.opacity(if post.fate == Fate::Sent { 1.0 } else { 0.8 }))
        .children(below)
}

fn queued(draw: &Draw<'_>, chat: &Chat, run: &QueuedRun) -> El {
    let is_active = chat.facts.queue.active.is_some();
    let theme = draw.theme;
    let who = draw.subject.who.name();
    let text = run.text.as_deref().unwrap_or_default();
    let words = if text.trim().is_empty() {
        "(message)"
    } else {
        text
    };
    let label = if run.is_clawban_event() {
        "Queued from Clawban".to_owned()
    } else if chat.is_waiting() {
        format!("Queued, waits until you've answered the {who}")
    } else if is_active {
        "Queued, sends when this turn ends".to_owned()
    } else {
        "Queued".to_owned()
    };
    let is_busy = chat.pushing.contains(&run.id);
    let act = |title: &'static str, icon, help: String, act: ThreadAct| {
        let subject = draw.subject.clone();
        let ink = theme.p.text_dim;
        let face = views::ring(theme, row())
            .key(format!("{title}-{}", run.id))
            .role("button")
            .label(title)
            .help(help)
            .center_y()
            .gap(3.0)
            .shrink_by(0.0)
            .radius(radius::SM)
            .child(glyph(theme, icon, TypeRole::Micro, ink).a11y_hidden())
            .child(theme.text(title, TypeRole::Micro, ink));
        if is_busy {
            return face.disabled(true).opacity(0.5);
        }
        face.focusable(true)
            .press_on_return()
            .on_press(move |app: &mut AppState, tx: &mut Tx| {
                app.act_on_queued(&subject, act.clone(), tx);
            })
    };
    let push = |how| ThreadAct::Push {
        run: run.id.clone(),
        how,
    };
    let mut acts = Vec::new();
    if !run.automatic {
        if is_active {
            let help = format!(
                "Send it into the {who}'s current turn now, without stopping it (T3's Send now)"
            );
            acts.push(act(
                "Steer",
                &icons::ARROW_TURN_DOWN_RIGHT,
                help,
                push(Push::Steer),
            ));
        }
        let help = if is_active {
            format!(
                "Stop the {who}'s current turn and start this message right away, ahead of the rest of the queue"
            )
        } else {
            "Start this message now".to_owned()
        };
        acts.push(act("Send now", &icons::BOLT, help, push(Push::Interrupt)));
    }
    let help = format!("Take this message back before the {who} gets to it");
    acts.push(act(
        "Remove",
        &icons::XMARK_CIRCLE,
        help,
        ThreadAct::CancelQueued(run.id.clone()),
    ));
    let line = row()
        .center_y()
        .gap(4.0)
        .child(glyph(
            theme,
            &icons::CLOCK,
            TypeRole::Micro,
            theme.p.text_faint,
        ))
        .child(theme.text(label, TypeRole::Micro, theme.p.text_faint));
    col()
        .key(format!("queued-{}", run.id))
        .w_full()
        .items_end()
        .gap(3.0)
        .child(bubble(draw, &format!("queued-{}", run.id), words, &[]).opacity(0.8))
        .child(
            row()
                .max_w(draw.width - 28.0)
                .flex_wrap()
                .justify_end()
                .center_y()
                .gap(10.0)
                .child(line)
                .children(acts),
        )
}

fn jump(theme: &Theme, subject: &Subject) -> El {
    let thread = subject.thread().clone();
    Button::icon(&icons::ARROW_DOWN, "Jump to latest")
        .key("jump-to-latest")
        .selected(true)
        .on_press(move |app: &mut AppState, tx| {
            app.chats_mut().chat(&thread).follow_end();
            tx.scroll_to_bottom_instant(TRANSCRIPT);
        })
        .build(theme)
        .pin(None, None, Some(10.0), Some(10.0))
}

/// What the agent is doing, in one line under the transcript. `None` when there is nothing to say.
pub fn run_bar(draw: &Draw<'_>, chat: &Chat) -> Option<El> {
    let (theme, p) = (draw.theme, &draw.theme.p);
    let who = draw.subject.who.name();
    let line = |mark: El, text: String, ink: ThemeColor, tint: ThemeColor| {
        row()
            .key("run-state")
            .role("status")
            .label(text.clone())
            .live_region(LiveRegion::Polite)
            .w_full()
            .center_y()
            .gap(6.0)
            .px(12.0)
            .py(5.0)
            .fill(tint.faded(0.06))
            .child(mark.a11y_hidden())
            .child(
                theme
                    .text(text, TypeRole::Meta, ink)
                    .max_lines(2)
                    .wrap()
                    .min_w(0.0)
                    .shrink()
                    .a11y_hidden(),
            )
            .child(el().grow(1.0))
    };
    let mark = |icon: &'static Icon, ink| glyph(theme, icon, TypeRole::Meta, ink);
    let busy = || spinner(p.blue.color(), theme.t.scaled(9.0), 1.5);
    if chat.is_sending() {
        return Some(line(busy(), "Sending…".to_owned(), p.blue, p.blue));
    }
    Some(
        match &chat.facts.run {
            RunState::Running => {
                let queued = chat.facts.queue.queued.len();
                let text = if queued > 0 {
                    format!("Working… · {queued} queued")
                } else {
                    "Working…".to_owned()
                };
                line(busy(), text, p.blue, p.blue)
            }
            RunState::WaitingForInput => {
                let answer = answer(draw, chat);
                let text = "Waiting for your answer".to_owned();
                line(pulse_dot(p.amber, 6.0), text, p.amber_text, p.amber)
                    .child(answer.build(theme))
            }
            RunState::Failed(why) => {
                let why = why.as_ref().map(|why| format!(": {why}"));
                let text = format!("Run failed{}", why.unwrap_or_default());
                line(
                    mark(&icons::XMARK_OCTAGON_FILL, p.red_text),
                    text,
                    p.red_text,
                    p.red,
                )
            }
            RunState::Interrupted => {
                let text = "Interrupted".to_owned();
                line(
                    mark(&icons::STOP_CIRCLE, p.text_dim),
                    text,
                    p.text_dim,
                    p.ink(),
                )
            }
            RunState::Done | RunState::Idle => return None,
        }
        .help(format!("The {who}'s last turn")),
    )
}

/// Brings the form back that was set aside, or opens the thread where it can be answered.
fn answer(draw: &Draw<'_>, chat: &Chat) -> Button {
    let subject = draw.subject.clone();
    let label = match (chat.facts.request.is_some(), subject.runtime) {
        (true, _) => "Answer",
        (false, RuntimeKind::T3) => "Answer in T3",
        (false, RuntimeKind::Rex) => "Open in Rex",
    };
    let has_form = chat.facts.request.is_some();
    Button::primary(label)
        .tint(draw.theme.p.amber)
        .key("answer")
        .on_press(move |app: &mut AppState, tx| {
            if has_form {
                app.chats_mut().chat(subject.thread()).aside = None;
            } else {
                app.open_in_runtime(&subject, tx);
            }
        })
}
