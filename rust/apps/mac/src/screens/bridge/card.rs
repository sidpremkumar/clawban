//! A card to go and look at: how its agent is doing, what it said last and its pull requests.

use clawban_domain::bridge::ItemKind;
use clawban_domain::bridge::{Item, Tier};
use clawban_domain::card::needs_you::NeedsYou;
use clawban_domain::ids::CardId;
use clawban_domain::pr::list::deduplicated;
use clawban_domain::pr::{PrState, PullRequestRef};
use clawban_kit::board::PrState as Mark;
use clawban_kit::theme::Theme;
use clawban_kit::tokens::{TypeRole, radius};
use clawban_kit::ui::icons::glyph;
use clawban_kit::ui::{Button, Chip, icons, mono_badge};
use rune::{El, Tx, col, el, row};

use super::forms::{main_key, panel};
use super::queue::item_key;
use crate::shell::command::Command;
use crate::shell::state::AppState;
use crate::shell::views::ring;

pub fn view(app: &AppState, theme: &Theme, item: &Item, id: CardId, need: &NeedsYou) -> El {
    let p = &theme.p;
    let view = app.view();
    let Some((card, board)) = view.as_ref().and_then(|view| {
        let card = view.card(id)?;
        Some((card, view.board(card.board_id)?))
    }) else {
        return el();
    };
    let agent = card.agent.as_ref();
    let ink = if need.failed {
        p.red_text
    } else {
        p.amber_text
    };
    let badge = card
        .linear_issue()
        .map(|issue| mono_badge(theme, &issue.identifier, None));
    let column = board.columns.iter().find(|c| c.id == card.column_id);
    let state = agent.map(|agent| agent.display_state(!need.failed));
    let state = state.map(|state| theme.strong(state, TypeRole::Meta, ink));
    let paused = agent.and_then(|a| a.loop_state.as_ref());
    let paused = paused.filter(|l| l.shows_badge()).map(|l| {
        let tint = if l.is_paused() {
            p.red_text
        } else {
            p.amber_text
        };
        Chip::new(l.badge_label()).tint(tint).build(theme)
    });
    let title = theme
        .text(&card.title, TypeRole::Title, p.text)
        .role("heading")
        .wrap()
        .shrink()
        .min_w(0.0);
    let status = row()
        .center_y()
        .gap(6.0)
        .children(column.map(|c| theme.text(&c.name, TypeRole::Meta, p.text_dim)))
        .children(
            (column.is_some() && state.is_some())
                .then(|| theme.text("·", TypeRole::Meta, p.text_faint).a11y_hidden()),
        )
        .children(state)
        .children(paused);
    let said = agent.and_then(|a| a.last_message.as_deref()).map(str::trim);
    let said = said
        .filter(|text| !text.is_empty())
        .map(|text| last_message(theme, text));
    let pulls = deduplicated(agent.map(|a| a.pull_requests.clone()).unwrap_or_default());
    let pulls = (!pulls.is_empty()).then(|| {
        col()
            .w_full()
            .gap(5.0)
            .child(theme.text("PULL REQUESTS", TypeRole::Micro, p.text_faint))
            .child(
                row()
                    .w_full()
                    .flex_wrap()
                    .gap(6.0)
                    .children(pulls.iter().map(|pr| pull_request(theme, item, pr))),
            )
    });
    let failure = agent.and_then(|a| a.failure.as_deref()).map(str::trim);
    panel(p.card.color(), p.hairline_strong.color())
        .gap(12.0)
        .padding(14.0)
        .child(
            col()
                .w_full()
                .gap(6.0)
                .child(row().w_full().gap(8.0).children(badge).child(title))
                .child(status),
        )
        .child(callout(theme, item, need, failure))
        .children(said)
        .children(pulls)
        .child(buttons(
            theme,
            item,
            id,
            need,
            agent.is_some_and(|a| a.can_chat()),
        ))
}

fn callout(theme: &Theme, item: &Item, need: &NeedsYou, failure: Option<&str>) -> El {
    let p = &theme.p;
    let (tint, ink, mark) = if need.failed {
        (p.red, p.red_text, &icons::WARNING_FILL)
    } else {
        (p.amber, p.amber_text, &icons::CHECK_CIRCLE_FILL)
    };
    let why = failure.filter(|text| !text.is_empty());
    let why = why.or(need.detail.as_deref().filter(|text| !text.is_empty()));
    let about = match &item.kind {
        ItemKind::Card { detail, .. } => detail.as_str(),
        _ => "",
    };
    let about = Some(about).filter(|text| !text.is_empty() && Some(*text) != why);
    let (role, why_ink) = if need.failed {
        (TypeRole::Mono, p.red_text)
    } else {
        (TypeRole::Body, p.text)
    };
    col()
        .w_full()
        .gap(4.0)
        .padding(10.0)
        .radius(radius::MD)
        .fill(tint.faded(if p.dark { 0.09 } else { 0.07 }))
        .border(1.0, tint.faded(0.32))
        .child(
            row()
                .center_y()
                .gap(6.0)
                .child(glyph(theme, mark, TypeRole::Meta, ink))
                .child(theme.strong(&need.headline, TypeRole::Body, ink)),
        )
        .children(why.map(|text| theme.text(text, role, why_ink).wrap().selectable(true)))
        .children(about.map(|text| theme.text(text, TypeRole::Meta, p.text_dim).wrap()))
}

fn last_message(theme: &Theme, text: &str) -> El {
    let p = &theme.p;
    col()
        .w_full()
        .gap(5.0)
        .padding(10.0)
        .radius(radius::MD)
        .fill(p.canvas.color())
        .border(1.0, p.hairline.color())
        .child(theme.text("LAST AGENT MESSAGE", TypeRole::Micro, p.text_faint))
        .child(
            theme
                .text(text, TypeRole::Body, p.text_dim)
                .wrap()
                .selectable(true),
        )
}

/// How the kit draws the state the runtime knows.
const fn mark(state: Option<PrState>) -> Mark {
    match state {
        Some(PrState::Open) => Mark::Open,
        Some(PrState::Merged) => Mark::Merged,
        Some(PrState::Closed) => Mark::Closed,
        None => Mark::Unknown,
    }
}

fn pull_request(theme: &Theme, item: &Item, pr: &PullRequestRef) -> El {
    let p = &theme.p;
    let state = mark(pr.state);
    let number = format!("#{}", pr.number);
    let url = pr.url.clone();
    ring(theme, row())
        .key(format!("pr-{}-{url}", item_key(&item.id())))
        .role("link")
        .label(format!("Pull request {number}, {}", state.label()))
        .help(format!("Open PR {number}\n{url}"))
        .focusable(true)
        .press_on_return()
        .on_press(move |app: &mut AppState, tx: &mut Tx| {
            app.open_pull_request_by_settings(&url, tx);
        })
        .center_y()
        .gap(5.0)
        .px(8.0)
        .py(4.0)
        .radius(radius::SM)
        .fill(p.canvas.color())
        .border(1.0, p.hairline_strong.color())
        .hover_fill(p.card_hover.color())
        .child(glyph(
            theme,
            state.icon(),
            TypeRole::Micro,
            state.ink(theme),
        ))
        .child(theme.strong(number, TypeRole::Mono, p.text))
        .child(glyph(
            theme,
            &icons::ARROW_UP_RIGHT,
            TypeRole::Micro,
            p.text_faint,
        ))
}

/// One primary button: the chat where there is one, else the card.
fn buttons(theme: &Theme, item: &Item, id: CardId, need: &NeedsYou, has_chat: bool) -> El {
    let key = item_key(&item.id());
    let chat = has_chat.then(|| {
        Button::primary("Open Chat")
            .key(main_key(&item.id()))
            .on_press(move |app: &mut AppState, tx| app.run(Command::OpenAgent(id), tx))
            .build(theme)
    });
    let card = if has_chat {
        Button::secondary("Open Card").key(format!("open-card-{key}"))
    } else {
        Button::primary("Open Card").key(main_key(&item.id()))
    };
    let card = card.on_press(move |app: &mut AppState, tx| app.run(Command::OpenCard(id), tx));
    let dismiss = (item.tier == Tier::Review && !need.failed).then(|| {
        Button::secondary("Dismiss")
            .key(format!("dismiss-{key}"))
            .help("Hide “Your Turn” for this card until its agent runs again or needs input")
            .on_press(move |app: &mut AppState, tx| app.dismiss_turn(id, tx))
            .build(theme)
    });
    row()
        .w_full()
        .gap(8.0)
        .children(chat)
        .child(card.build(theme))
        .children(dismiss)
}
