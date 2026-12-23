//! The forms that answer a mission's decision, let a paused mission go on, and answer what the minion raised.

use std::rc::Rc;

use clawban_domain::board::link::DeepLink;
use clawban_domain::board::mission_facts::stage_tag;
use clawban_domain::bridge::{Item, ItemId, ItemKind};
use clawban_domain::ids::{MissionId, QuestionId};
use clawban_domain::inbox::{InboxItem, InboxKind};
use clawban_domain::mission::decisions::MissionQuestion;
use clawban_domain::mission::strings::tags;
use clawban_kit::chat::{
    ChatActions, ChatBlock, ChatCx, ChatItem, ItemKind as ChatKind, MessageText, NoLookup, Speaker,
    chat_block,
};
use clawban_kit::markdown::LinkIndex;
use clawban_kit::theme::{Theme, ThemeColor};
use clawban_kit::tokens::{BOLD, MEDIUM, SEMIBOLD, TypeRole, radius};
use clawban_kit::ui::icons::glyph;
use clawban_kit::ui::{Button, Field, icons, mono_badge};
use rune::{El, Tx, col, el, row};

use super::act::Reply;
use super::queue::item_key;
use super::state::Bridge;
use crate::screens::canvases::cards;
use crate::screens::canvases::state::Place;
use crate::screens::captain::subject;
use crate::shell::command::Command;
use crate::shell::route::Route;
use crate::shell::sending::Sending;
use crate::shell::state::AppState;
use crate::shell::views::ring;

/// A question's background is folded once it is longer than this.
const LONG_CONTEXT: usize = 150;
/// A longer option is split into what it says first and the rest.
const LONG_OPTION: usize = 56;

/// The key of an item's text field.
pub fn field_key(id: &ItemId) -> String {
    format!("field-{}", item_key(id))
}

/// The key of the button an item without a field is for.
pub fn main_key(id: &ItemId) -> String {
    format!("main-{}", item_key(id))
}

/// A panel's frame.
pub fn panel(fill: rune::Color, border: rune::Color) -> El {
    col()
        .w_full()
        .gap(9.0)
        .padding(12.0)
        .radius(radius::LG)
        .fill(fill)
        .border(1.0, border)
}

/// "🏁 Offline mode asks", and the way to its chat.
fn mission_line(theme: &Theme, item: &Item, mission: MissionId, title: &str, says: &str) -> El {
    let p = &theme.p;
    let style = theme.t.font_weight(TypeRole::Meta, SEMIBOLD);
    row()
        .w_full()
        .center_y()
        .gap(6.0)
        .child(glyph(
            theme,
            &icons::FLAG_FILL,
            TypeRole::Micro,
            p.amber_text,
        ))
        .child(theme.styled(title, style, p.text).truncate().shrink())
        .child(theme.text(says, TypeRole::Meta, p.text_dim).shrink_by(0.0))
        .child(el().grow(1.0))
        .child(
            quiet_button(
                theme,
                format!("mission-{}", item_key(&item.id())),
                "Open mission",
            )
            .help("Switch to the mission's own chat, to talk it through with its mate")
            .on_press(move |app: &mut AppState, tx: &mut Tx| {
                app.run(Command::OpenLink(DeepLink::Mission(mission)), tx);
            }),
        )
}

/// A button that is only words.
pub fn quiet_button(theme: &Theme, key: String, label: &str) -> El {
    ring(theme, row())
        .key(key)
        .role("button")
        .label(label)
        .focusable(true)
        .press_on_return()
        .center_y()
        .gap(5.0)
        .shrink_by(0.0)
        .radius(radius::SM)
        .child(theme.text(label, TypeRole::Meta, theme.p.text_dim))
}

/// A field with "Send" after it.
fn reply_field(
    app: &AppState,
    theme: &Theme,
    item: &Item,
    (label, placeholder): (&str, &str),
) -> El {
    let id = item.id();
    let blank = rune::TextEdit::default();
    let typed = app.answer_to(&id).map_or(&blank, |answer| &answer.typed);
    let is_blank = typed.text.trim().is_empty();
    let is_sending = match &item.kind {
        ItemKind::Inbox(inbox) => is_sending(app, item, inbox),
        _ => false,
    };
    let (edits, sends, presses) = (id.clone(), item.clone(), item.clone());
    let field = Field::new(label, typed)
        .placeholder(placeholder)
        .key(field_key(&id))
        .on_edit(move |app: &mut AppState| &mut app.typed_mut(&edits).typed)
        .on_submit(move |app: &mut AppState, tx| app.send_typed(&sends, tx))
        .on_escape(|app: &mut AppState, tx| app.focus_queue(tx))
        .build(theme);
    let send = Button::primary("Send")
        .key(format!("send-{}", item_key(&id)))
        .disabled(is_blank || is_sending)
        .on_press(move |app: &mut AppState, tx| app.send_typed(&presses, tx));
    row()
        .w_full()
        .center_y()
        .gap(6.0)
        .child(el().grow(1.0).min_w(0.0).child(field))
        .child(send.build(theme))
}

/// Shows more or less of an item's text.
fn fold(theme: &Theme, item: &Item, is_open: bool, label: &str) -> El {
    let id = item.id();
    let arrow = if is_open {
        &icons::CHEVRON_DOWN
    } else {
        &icons::CHEVRON_RIGHT
    };
    let p = &theme.p;
    ring(theme, row())
        .key(format!("fold-{}", item_key(&id)))
        .role("button")
        .label(label)
        .expanded(is_open)
        .focusable(true)
        .press_on_return()
        .self_start()
        .center_y()
        .gap(5.0)
        .radius(radius::SM)
        .on_press(move |app: &mut AppState, _: &mut Tx| {
            let answer = app.typed_mut(&id);
            answer.shows_all = !answer.shows_all;
        })
        .child(glyph(theme, arrow, TypeRole::Micro, p.text_dim))
        .child(theme.text(label, TypeRole::Meta, p.text_dim))
}

/// A mission's waiting decision: its options, and a field for other words.
pub fn question(
    app: &AppState,
    theme: &Theme,
    item: &Item,
    (mission_id, question): (MissionId, QuestionId),
    waiting: usize,
) -> El {
    let p = &theme.p;
    let view = app.view();
    let found = view.as_ref().and_then(|view| {
        let (_, mission) = view.mission(mission_id)?;
        let asked = mission.questions.iter().find(|q| q.id == question)?;
        Some((mission, asked))
    });
    let Some((mission, asked)) = found else {
        return el();
    };
    let tag = format!("DECISION D{}", mission.next_decision_number());
    let tag = match &asked.blocks {
        Some(blocks) => format!("{tag} · blocks {blocks}"),
        None => tag,
    };
    let style = theme.t.font_weight(TypeRole::Micro, BOLD);
    let queue =
        (waiting > 1).then(|| theme.text(format!("1 of {waiting}"), TypeRole::Mono, p.text_faint));
    let options = asked.options.iter().enumerate();
    let options = options.map(|(at, raw)| option(theme, item, (mission_id, question), at, raw));
    let options = (!asked.options.is_empty()).then(|| col().w_full().gap(6.0).children(options));
    // The mission's own tab already says whose question it is.
    let is_on_its_tab = app.main_route() != Some(Route::Bridge)
        && subject::panel(app, item.board_id).mission == Some(mission_id);
    let from =
        (!is_on_its_tab).then(|| mission_line(theme, item, mission_id, &mission.title, "asks"));
    panel(
        p.amber.faded(if p.dark { 0.08 } else { 0.06 }),
        p.amber.faded(0.42),
    )
    .children(from)
    .child(
        row()
            .w_full()
            .child(theme.styled(tag, style, p.amber_text).wrap().shrink())
            .child(el().grow(1.0))
            .children(queue),
    )
    .child(
        theme
            .text(&asked.question, TypeRole::Title, p.text)
            .role("heading")
            .wrap()
            .selectable(true),
    )
    .children(context(app, theme, item, asked))
    .children(options)
    .child(reply_field(
        app,
        theme,
        item,
        ("Your answer", "Or reply in your own words…"),
    ))
}

fn context(app: &AppState, theme: &Theme, item: &Item, asked: &MissionQuestion) -> Option<El> {
    let p = &theme.p;
    let context = asked.context.as_ref().filter(|c| !c.is_empty())?;
    let words = |ink| theme.text(context, TypeRole::Meta, ink).wrap();
    if context.chars().count() <= LONG_CONTEXT {
        return Some(words(p.text_dim).selectable(true));
    }
    let is_open = app
        .answer_to(&item.id())
        .is_some_and(|answer| answer.shows_all);
    let (label, text) = if is_open {
        let bar = el().w(2.0).fill(p.amber.faded(0.7)).a11y_hidden();
        let text = row()
            .w_full()
            .gap(9.0)
            .py(7.0)
            .px(4.0)
            .radius(radius::MD)
            .fill(p.column.faded(0.75))
            .child(bar)
            .child(words(p.text_dim).selectable(true).shrink().min_w(0.0));
        ("Hide background", text)
    } else {
        let text = words(p.text_faint).max_lines(2).truncate();
        ("Why this matters & concrete example", text)
    };
    let fold = fold(theme, item, is_open, label);
    Some(col().w_full().gap(4.0).child(fold).child(text))
}

/// What an option says, taken apart.
#[derive(Debug, PartialEq, Eq)]
pub struct ParsedOption {
    pub title: String,
    pub detail: Option<String>,
    pub is_recommended: bool,
}

/// Takes "(Recommended)" off the end, and splits a long option after its first words.
pub fn parse_option(raw: &str) -> ParsedOption {
    let mut text = raw.trim();
    let mut is_recommended = false;
    let bare = text.strip_suffix('.').unwrap_or(text);
    for marker in ["(recommended)", "[recommended]"] {
        let cut = bare.len().checked_sub(marker.len());
        if let Some(cut) = cut.filter(|cut| bare.is_char_boundary(*cut))
            && bare[cut..].eq_ignore_ascii_case(marker)
        {
            is_recommended = true;
            text = bare[..cut].trim();
            break;
        }
    }
    if text.chars().count() > LONG_OPTION {
        for separator in [" — ", " – ", ": "] {
            if let Some((head, tail)) = text.split_once(separator) {
                let (head, tail) = (head.trim(), tail.trim());
                if (6..=68).contains(&head.chars().count()) && !tail.is_empty() {
                    return ParsedOption {
                        title: head.to_owned(),
                        detail: Some(tail.to_owned()),
                        is_recommended,
                    };
                }
            }
        }
    }
    ParsedOption {
        title: text.to_owned(),
        detail: None,
        is_recommended,
    }
}

fn option(
    theme: &Theme,
    item: &Item,
    (mission, question): (MissionId, QuestionId),
    at: usize,
    raw: &str,
) -> El {
    let p = &theme.p;
    let parsed = parse_option(raw);
    let spoken = match &parsed.detail {
        Some(detail) => format!("{}, {detail}", parsed.title),
        None => parsed.title.clone(),
    };
    let spoken = if parsed.is_recommended {
        format!("{spoken}, recommended")
    } else {
        spoken
    };
    let (raw, board) = (raw.to_owned(), item.board_id);
    let number = el()
        .size(19.0, 19.0)
        .shrink_by(0.0)
        .center()
        .radius(radius::SM)
        .fill(p.card_hover.color())
        .border(1.0, p.hairline_strong.color())
        .child(theme.text((at + 1).to_string(), TypeRole::Mono, p.text_dim));
    let badge = parsed.is_recommended.then(|| {
        el().px(5.0)
            .py(1.0)
            .shrink_by(0.0)
            .radius(radius::SM)
            .fill(p.green.faded(0.14))
            .child(theme.text("Recommended", TypeRole::Micro, p.green))
    });
    let title = theme.strong(parsed.title, TypeRole::Body, p.text).wrap();
    ring(theme, row())
        .key(format!("option-{at}-{}", item_key(&item.id())))
        .role("button")
        .label(spoken)
        .focusable(true)
        .press_on_return()
        .on_press(move |app: &mut AppState, tx: &mut Tx| {
            app.answer_question((board, mission, question), raw.clone(), tx);
        })
        .w_full()
        .items_start()
        .gap(8.0)
        .px(10.0)
        .py(8.0)
        .radius(radius::LG)
        .fill(p.card.color())
        .border(1.0, p.hairline_strong.color())
        .hover_fill(p.selection_fill.color())
        .hover_border(p.selection_border.color())
        .child(number)
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(
                    row()
                        .gap(6.0)
                        .center_y()
                        .child(title.shrink().min_w(0.0))
                        .children(badge),
                )
                .children(
                    parsed
                        .detail
                        .map(|detail| theme.text(detail, TypeRole::Meta, p.text_dim).wrap()),
                ),
        )
}

/// A paused mission's next wave.
pub fn go_on(app: &AppState, theme: &Theme, item: &Item, mission_id: MissionId) -> El {
    let p = &theme.p;
    let view = app.view();
    let state = view
        .as_ref()
        .and_then(|view| view.mission_state(mission_id, app.seen()));
    let Some((state, wave)) = state.and_then(|state| {
        let wave = state.waits_on_continue.clone()?;
        Some((state, wave))
    }) else {
        return el();
    };
    let before = tags(&wave.prerequisites);
    let is_many = wave.prerequisites.len() > 1;
    let done = if wave.is_unblocked {
        "merged"
    } else {
        "up for review"
    };
    let who = if before.is_empty() {
        "The previous wave"
    } else {
        &before
    };
    let are = if is_many { "are" } else { "is" };
    let label = wave.label();
    let stages = wave.stages.iter().map(|at| {
        let title = state.stages.get(*at).map_or("", |s| &s.stage.title);
        let words = format!("{}: {title}", stage_tag(*at));
        row()
            .gap(5.0)
            .children(
                wave.is_shared()
                    .then(|| mono_badge(theme, format!("W{}", wave.number), None)),
            )
            .child(
                theme
                    .text(words, TypeRole::Body, p.text_dim)
                    .wrap()
                    .shrink(),
            )
    });
    let waits = (!wave.is_unblocked && !before.is_empty()).then(|| {
        let once = if is_many {
            "those PRs merge".to_owned()
        } else {
            format!("{before}'s PR is merged")
        };
        let words = format!(
            "{label} depends on {before}, so dependent agents start once {once}. Merging stays your call."
        );
        theme.text(words, TypeRole::Meta, p.text_dim).wrap()
    });
    let to = if wave.is_shared() {
        format!("Wave {}", wave.number)
    } else {
        tags(&wave.stages)
    };
    let board = item.board_id;
    let button = Button::primary(format!("Continue to {to}"))
        .key(main_key(&item.id()))
        .on_press(move |app: &mut AppState, tx| app.go_on(board, mission_id, tx));
    panel(p.card.color(), p.hairline_strong.color())
        .child(mission_line(
            theme,
            item,
            mission_id,
            &state.mission.title,
            "is paused",
        ))
        .child(
            theme
                .text(
                    format!("{who} {are} {done}. Continue to {label}?"),
                    TypeRole::Title,
                    p.text,
                )
                .role("heading")
                .wrap(),
        )
        .child(col().gap(3.0).children(stages))
        .children(waits)
        .child(row().child(button.build(theme)))
}

fn inbox_icon(kind: InboxKind) -> &'static rune::Icon {
    match kind {
        InboxKind::Decision => &icons::BRANCH,
        InboxKind::Action => &icons::HAND_RAISED,
        InboxKind::Fyi => &icons::INFO,
    }
}

/// Something the minion raised: its page, its options, a reply, and what else can be done with it. `place` is where its
/// page goes.
pub fn inbox(
    app: &AppState,
    theme: &Theme,
    item: &Item,
    (inbox, place): (&InboxItem, Place),
    width: f32,
) -> El {
    let page = cards::item(app, theme, place, inbox);
    let p = &theme.p;
    let id = item.id();
    let view = app.view();
    let card = inbox
        .linked_card_id()
        .and_then(|card| view.as_ref()?.card(card));
    let detail = inbox.detail.trim();
    let has_message =
        !detail.is_empty() && detail != inbox.summary && detail != inbox.display_summary();
    let is_open = has_message && app.answer_to(&id).is_some_and(|answer| answer.shows_all);
    let fold = has_message.then(|| {
        let label = if is_open {
            "Hide message"
        } else {
            "Full message"
        };
        fold(theme, item, is_open, label)
    });
    let chip = card.map(|card| card_chip(theme, item, card));
    let ink = if inbox.kind.needs_user() {
        p.amber_text
    } else {
        p.text_dim
    };
    let style = theme.t.font_weight(TypeRole::Body, MEDIUM);
    let age = app.now().since(inbox.created_at).compact();
    let heading = row()
        .w_full()
        .items_start()
        .gap(6.0)
        .child(
            glyph(theme, inbox_icon(inbox.kind), TypeRole::Meta, ink)
                .shrink_by(0.0)
                .help(inbox.kind.label()),
        )
        .child(
            theme
                .styled(inbox.display_summary(), style, p.text)
                .role("heading")
                .wrap()
                .grow(1.0)
                .min_w(0.0),
        )
        .child(theme.text(age, TypeRole::Mono, p.text_faint).shrink_by(0.0));
    let links = (chip.is_some() || fold.is_some())
        .then(|| row().center_y().gap(8.0).children(chip).children(fold));
    let options = inbox.options.iter().enumerate().map(|(at, option)| {
        let is_pick = inbox.pick == Some(at);
        let label = if is_pick {
            format!("{} ← pick", option.label)
        } else {
            option.label.clone()
        };
        let button = Button::secondary(label)
            .key(format!("option-{at}-{}", item_key(&id)))
            .help(option.detail.as_ref().unwrap_or(&option.label));
        let button = if is_pick {
            button.tint(p.accent)
        } else {
            button
        };
        acts(
            app,
            button,
            item,
            inbox,
            Reply::Answer(option.label.clone()),
        )
        .build(theme)
    });
    let options =
        (!inbox.options.is_empty()).then(|| row().w_full().flex_wrap().gap(6.0).children(options));
    let act = |label: &str, key: &str, reply| {
        let button = Button::secondary(label).key(format!("{key}-{}", item_key(&id)));
        acts(app, button, item, inbox, reply).build(theme)
    };
    let chat = card
        .filter(|card| card.agent.as_ref().is_some_and(|a| a.can_chat()))
        .map(|card| {
            let id = card.id;
            Button::secondary("Open agent chat")
                .leading(&icons::BUBBLE)
                .key(format!("chat-{}", item_key(&item.id())))
                .help("Show the card's agent chat here")
                .on_press(move |app: &mut AppState, tx| app.run(Command::OpenAgent(id), tx))
                .build(theme)
        });
    panel(p.card.color(), p.hairline.color())
        .gap(8.0)
        .child(heading)
        .children(links)
        .children(page)
        .children(is_open.then(|| message(app, theme, inbox, width - 42.0)))
        .children(options)
        .child(reply_field(
            app,
            theme,
            item,
            ("Reply to the minion", "Reply to the minion"),
        ))
        .child(
            row()
                .w_full()
                .flex_wrap()
                .gap(6.0)
                .child(act("Dismiss", "dismiss", Reply::Dismiss))
                .child(act("Discuss with captain", "discuss", Reply::Discuss))
                .children(chat),
        )
}

/// Whether what the user did with it is on its way to the minion or the captain.
fn is_sending(app: &AppState, item: &Item, inbox: &InboxItem) -> bool {
    app.is_sending(&Sending::Inbox(item.board_id, inbox.id.clone()))
}

fn acts(app: &AppState, button: Button, item: &Item, inbox: &InboxItem, reply: Reply) -> Button {
    let button = button.disabled(is_sending(app, item, inbox));
    let (board, inbox) = (item.board_id, inbox.clone());
    button.on_press(move |app: &mut AppState, tx| app.reply_to(board, &inbox, reply.clone(), tx))
}

fn card_chip(theme: &Theme, item: &Item, card: &clawban_domain::card::Card) -> El {
    let cyan: ThemeColor = theme.p.cyan;
    let id = card.id;
    ring(theme, row())
        .key(format!("card-{}", item_key(&item.id())))
        .role("button")
        .label(card.label())
        .help("Show the card")
        .focusable(true)
        .press_on_return()
        .on_press(move |app: &mut AppState, tx: &mut Tx| app.run(Command::OpenCard(id), tx))
        .center_y()
        .gap(4.0)
        .px(6.0)
        .py(2.0)
        .shrink()
        .min_w(0.0)
        .radius(radius::SM)
        .fill(cyan.faded(0.12))
        .border(0.5, cyan.faded(0.30))
        .child(glyph(theme, &icons::STACK, TypeRole::Micro, cyan))
        .child(theme.text(card.label(), TypeRole::Mono, cyan).truncate())
}

/// The minion's whole message, as a chat shows it.
fn message(app: &AppState, theme: &Theme, inbox: &InboxItem, width: f32) -> El {
    let p = &theme.p;
    let Some(bridge) = app.bridge() else {
        return el();
    };
    let text = Rc::new(MessageText::new(
        Speaker::Agent,
        &inbox.detail,
        &LinkIndex::default(),
    ));
    let block = ChatBlock::Item(ChatItem::new(
        inbox.id.to_string(),
        ChatKind::Message {
            speaker: Speaker::Agent,
            text,
            images: Vec::new(),
        },
    ));
    let actions = ChatActions::new(
        |app: &mut AppState| {
            let Some(bridge) = app.screens.get_mut::<Bridge>() else {
                unreachable!("the screen's `init` put it there");
            };
            &mut bridge.chat
        },
        |app: &mut AppState, link: &str, tx| app.open_named_link(link, tx),
    );
    let cx = ChatCx {
        theme,
        state: &bridge.chat,
        actions: &actions,
        lookup: &NoLookup,
        width,
    };
    el().w_full()
        .padding(8.0)
        .radius(radius::MD)
        .fill(p.canvas.color())
        .border(1.0, p.hairline.color())
        .child(chat_block(&cx, &block))
}
