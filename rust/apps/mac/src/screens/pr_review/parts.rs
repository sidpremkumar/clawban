//! What the parts of the screen are drawn with.

use std::rc::Rc;

use clawban_domain::pr::ids::PrId;
use clawban_domain::pr::status::ShownState;
use clawban_domain::pr::{PrReview, PrState};
use clawban_domain::time::Timestamp;
use clawban_integrations::github::body::{Block, blocks};
use clawban_integrations::github::review::{Person, PrDetail, PrSummary};
use clawban_kit::chat::{
    ChatActions, ChatBlock, ChatCx, ChatItem, ItemKind, MessageText, NoLookup, Speaker, chat_block,
};
use clawban_kit::theme::{Theme, ThemeColor};
use clawban_kit::tokens::{SEMIBOLD, TypeRole, radius};
use clawban_kit::ui::Button;
use clawban_kit::ui::icons::{self, glyph};
use rune::{El, Icon, TextEdit, Tx, col, el, row};

use super::state::{Pull, Shown};
use crate::shell::state::AppState;

/// The pull request on show, and what drawing it needs.
pub struct Page<'a> {
    pub app: &'a AppState,
    pub theme: &'a Theme,
    pub shown: &'a Shown,
    pub pr: &'a PrId,
    pub pull: &'a Pull,
    pub detail: &'a PrDetail,
    pub now: Timestamp,
    /// The room it has.
    pub width: f32,
}

pub const fn state_of(pr: &PrSummary) -> ShownState {
    match pr.state {
        PrState::Merged => ShownState::Merged,
        PrState::Closed => ShownState::Closed,
        PrState::Open if pr.is_draft => ShownState::Draft,
        PrState::Open => ShownState::Open,
    }
}

/// "Open", "Approved": a word in its colour.
pub fn pill(theme: &Theme, text: &str, icon: Option<&'static Icon>, tint: ThemeColor) -> El {
    row()
        .shrink_by(0.0)
        .center_y()
        .gap(3.0)
        .px(6.0)
        .py(2.0)
        .radius(radius::SM)
        .fill(tint.faded(if theme.p.dark { 0.14 } else { 0.12 }))
        .border(0.5, tint.faded(0.28))
        .children(icon.map(|icon| glyph(theme, icon, TypeRole::Micro, tint)))
        .child(
            theme
                .text(text, TypeRole::Micro, tint)
                .max_lines(1)
                .truncate()
                .max_w(140.0),
        )
}

pub fn verdict_pill(theme: &Theme, review: PrReview) -> Option<El> {
    let p = &theme.p;
    match review {
        PrReview::Approved => Some(pill(theme, "Approved", Some(&icons::CHECKMARK), p.green)),
        PrReview::ChangesRequested => Some(pill(
            theme,
            "Changes",
            Some(&icons::EXCLAMATION),
            p.red_text,
        )),
        PrReview::ReviewRequired | PrReview::None => None,
    }
}

/// Someone's first letter in a circle.
pub fn avatar(theme: &Theme, person: Option<&Person>, size: f32) -> El {
    let size = theme.t.scaled(size);
    let login = person.map_or("?", |person| person.login.as_str());
    let letter: String = login.chars().take(1).flat_map(char::to_uppercase).collect();
    let role = if size < 20.0 {
        TypeRole::Micro
    } else {
        TypeRole::Meta
    };
    el().size(size, size)
        .shrink_by(0.0)
        .center()
        .radius(size / 2.0)
        .fill(theme.p.card_border.color())
        .a11y_hidden()
        .child(theme.strong(letter, role, theme.p.text_dim))
}

pub fn login(person: Option<&Person>) -> &str {
    person.map_or("ghost", |person| person.login.as_str())
}

pub fn semibold(theme: &Theme, text: impl Into<String>, role: TypeRole, ink: ThemeColor) -> El {
    let text: String = text.into();
    theme.styled(text, theme.t.font_weight(role, SEMIBOLD), ink)
}

/// A field for more than one line, with a frame.
pub fn long_field(
    theme: &Theme,
    (key, label): (&str, &str),
    edit: &TextEdit,
    lines: (usize, usize),
    get: impl Fn(&mut AppState) -> &mut TextEdit + 'static,
    submit: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    let field = clawban_kit::ui::Field::new(label, edit)
        .key(key)
        .lines(lines.0, lines.1)
        .on_edit(get);
    // Return is a new line, and ⌘Return sends.
    el().w_full()
        .on_key_preview(
            move |app: &mut AppState, event: &rune::KeyEvent, tx: &mut Tx| {
                let is_send = is_send(event);
                if is_send {
                    submit(app, tx);
                }
                is_send
            },
        )
        .child(field.build(theme))
}

/// A form around a [`long_field`]: ⌘Return sends it from its buttons too. The field takes the key itself.
pub fn sends_form(form: El, submit: impl Fn(&mut AppState, &mut Tx) + 'static) -> El {
    form.on_key(
        move |app: &mut AppState, event: &rune::KeyEvent, tx: &mut Tx| {
            let is_send = is_send(event);
            if is_send {
                submit(app, tx);
            }
            is_send
        },
    )
}

fn is_send(event: &rune::KeyEvent) -> bool {
    event.key == rune::Key::Enter && event.mods.cmd
}

/// A comment or a description, with a link for each of its pictures.
pub fn markdown(page: &Page<'_>, id: &str, body: &str, html: &str, width: f32) -> El {
    let theme = page.theme;
    let Some(reviews) = page.app.reviews() else {
        return el();
    };
    let parts = blocks(body, html).into_iter().enumerate();
    let parts = parts.map(|(at, block)| {
        let id = format!("{id}-{at}");
        match block {
            Block::Text(text) => message(
                page.app,
                theme,
                (&id, Speaker::Agent),
                reviews.text(&text),
                width,
            ),
            Block::Image { url, alt } => {
                let name = if alt.is_empty() { "Image" } else { &alt };
                let open = Button::secondary(name)
                    .key(format!("picture-{id}"))
                    .leading(&icons::PHOTO)
                    .help("Open the picture in the browser")
                    .on_press(move |app: &mut AppState, tx| app.open_link_outside(&url, tx));
                row().child(open.build(theme))
            }
        }
    });
    col().w_full().gap(10.0).children(parts)
}

/// One message of a chat, or a text like one.
pub fn message(
    app: &AppState,
    theme: &Theme,
    (id, speaker): (&str, Speaker),
    text: Rc<MessageText>,
    width: f32,
) -> El {
    let Some(reviews) = app.reviews() else {
        return el();
    };
    let kind = ItemKind::Message {
        speaker,
        text,
        images: Vec::new(),
    };
    let block = ChatBlock::Item(ChatItem::new(id, kind));
    let actions = ChatActions::new(
        |app: &mut AppState| &mut app.reviews_mut().chat.kit,
        |app: &mut AppState, link: &str, tx: &mut Tx| app.follow_review_link(link, tx),
    );
    let cx = ChatCx {
        theme,
        state: &reviews.chat.kit,
        actions: &actions,
        lookup: &NoLookup,
        width,
    };
    chat_block(&cx, &block)
}

/// The frame of a card.
pub fn card(theme: &Theme) -> El {
    let p = &theme.p;
    col()
        .w_full()
        .shrink_by(0.0)
        .clip_rounded(radius::LG)
        .radius(radius::LG)
        .fill(p.card.color())
        .border(1.0, p.card_border.color())
}

/// The fill and the border of what is picked, or the hint that it can be.
pub fn lit(theme: &Theme, el: El, is_on: bool) -> El {
    let p = &theme.p;
    if is_on {
        el.fill(p.selection_fill.color())
            .border(1.0, p.selection_border.color())
    } else {
        el.border(1.0, ThemeColor::rgba(0.0, 0.0, 0.0, 0.0).color())
            .hover_fill(p.ink().faded(0.04))
    }
}
