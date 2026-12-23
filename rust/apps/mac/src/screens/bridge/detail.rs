//! The picked item: where it comes from, how long it has waited, and the form that answers it.

use clawban_domain::bridge::{Item, ItemKind, Tier};
use clawban_domain::ids::CardId;
use clawban_kit::theme::Theme;
use clawban_kit::tokens::{MEDIUM, TypeRole, radius};
use clawban_kit::ui::{BoardIcon, Button, EmptyState, board_icon, icons};
use rune::{El, ScrollSpec, Tx, col, el, row};

use super::queue::{item_key, waited};
use super::{card, forms, requests};
use crate::screens::canvases::state::Place;
use crate::shell::command::Command;
use crate::shell::state::AppState;
use crate::shell::views::ring;

const GO: &str = "Go to where this lives. Back (⌘[) or ⇧⌘B returns to the Bridge.";

pub fn pane(app: &AppState, theme: &Theme, item: Option<&Item>, width: f32) -> El {
    let Some(item) = item else {
        return EmptyState::new(&icons::TRAY, "Select an item").build(theme);
    };
    let inner = (width - 48.0).clamp(0.0, 672.0);
    col()
        // A new item starts at its top.
        .key(format!("bridge-detail-{}", item_key(&item.id())))
        .role("region")
        .label("What waits on you")
        .w_full()
        .h_full()
        .items_center()
        .scroll(ScrollSpec::default())
        .child(
            col()
                .w_full()
                .max_w(720.0)
                .gap(12.0)
                .px(24.0)
                .py(18.0)
                .child(breadcrumb(app, theme, item))
                .child(body(app, theme, item, inner)),
        )
}

pub fn body(app: &AppState, theme: &Theme, item: &Item, width: f32) -> El {
    match &item.kind {
        ItemKind::AgentRequest(waiting) => requests::view(app, theme, item, waiting),
        ItemKind::MissionQuestion {
            mission_id,
            ask,
            waiting,
            ..
        } => forms::question(app, theme, item, (*mission_id, ask.id), *waiting),
        ItemKind::MissionContinue { mission_id, .. } => forms::go_on(app, theme, item, *mission_id),
        ItemKind::Inbox(inbox) => {
            let place = Place::Bridge(inbox.id.clone());
            forms::inbox(app, theme, item, (inbox, place), width)
        }
        ItemKind::Card { card_id, need, .. } => card::view(app, theme, item, *card_id, need),
    }
}

fn board_button(app: &AppState, theme: &Theme, item: &Item) -> El {
    let view = app.view();
    let board = item.board_id;
    let symbol = view.as_ref().and_then(|view| view.board(board));
    let icon = symbol.map(|board| {
        let icon = match &board.icon {
            Some(clawban_domain::board::BoardIcon::Emoji(emoji)) => BoardIcon::Emoji(emoji),
            _ => BoardIcon::Symbol(&board.symbol),
        };
        board_icon(theme, icon, theme.t.scaled(12.0), theme.p.text_dim)
    });
    let style = theme.t.font_weight(TypeRole::Meta, MEDIUM);
    ring(theme, row())
        .key(format!("bridge-board-{}", item_key(&item.id())))
        .role("button")
        .label(item.board_name.clone())
        .help("Show the board")
        .focusable(true)
        .press_on_return()
        .on_press(move |app: &mut AppState, tx: &mut Tx| app.run(Command::OpenBoard(board), tx))
        .center_y()
        .gap(5.0)
        .radius(radius::SM)
        .children(icon)
        .child(
            theme
                .styled(item.board_name.clone(), style, theme.p.text_dim)
                .truncate(),
        )
}

/// Goes where an item lives, for the kinds that have no such button of their own.
fn open_button(theme: &Theme, item: &Item) -> Option<El> {
    let label = match item.kind {
        ItemKind::AgentRequest(_) => "Open Chat",
        ItemKind::Inbox(_) => "Open inbox",
        _ => return None,
    };
    let key = format!("bridge-open-{}", item_key(&item.id()));
    let item = item.clone();
    let button = Button::secondary(label)
        .leading(&icons::ARROW_RIGHT)
        .help(GO)
        .key(key)
        .on_press(move |app: &mut AppState, tx| app.open_item(&item, tx));
    Some(button.build(theme))
}

fn breadcrumb(app: &AppState, theme: &Theme, item: &Item) -> El {
    let p = &theme.p;
    let (word, ink, base) = match item.tier {
        Tier::Blocking => ("Blocking", p.amber_text, p.amber),
        Tier::Review => ("Review", p.text_dim, p.ink()),
    };
    let tier = el()
        .px(6.0)
        .py(2.0)
        .radius(radius::SM)
        .fill(base.faded(if p.dark { 0.12 } else { 0.10 }))
        .child(theme.text(word, TypeRole::Micro, ink));
    let waited = waited(app, item)
        .map(|waited| theme.text(format!("waiting {waited}"), TypeRole::Mono, p.text_faint));
    row()
        .w_full()
        .center_y()
        .gap(8.0)
        .child(board_button(app, theme, item))
        .child(tier)
        .children(waited)
        .child(el().grow(1.0))
        .children(open_button(theme, item))
}

/// The line over an item in a narrow window.
pub fn origin(app: &AppState, theme: &Theme, item: &Item, names_board: bool) -> El {
    let waited = waited(app, item).map(|waited| {
        theme
            .text(waited, TypeRole::Mono, theme.p.text_faint)
            .help("How long it has waited")
    });
    row()
        .w_full()
        .center_y()
        .gap(6.0)
        .children(names_board.then(|| board_button(app, theme, item)))
        .children(waited)
        .child(el().grow(1.0))
        .children(open_button(theme, item))
}

/// Opens a card's chat, or the card when its agent has none here.
pub fn open_card(app: &AppState, card: CardId) -> Command {
    let view = app.view();
    let agent = view
        .as_ref()
        .and_then(|view| view.card(card)?.agent.as_ref());
    if agent.is_some_and(|agent| agent.can_chat()) {
        Command::OpenAgent(card)
    } else {
        Command::OpenCard(card)
    }
}
