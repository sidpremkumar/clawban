//! The cards behind a count of the next bar: working, open or done ones, of the board or of one mission.

use std::rc::Rc;

use clawban_domain::board::BoardContext;
use clawban_domain::board::card_refs::{self, CardRefs, Filter};
use clawban_domain::card::Card;
use clawban_domain::card::needs_you::NeedsYou;
use clawban_domain::ids::{CardId, MissionId};
use clawban_domain::pr::PrState;
use clawban_kit::effects::spinner;
use clawban_kit::theme::{Theme, ThemeColor};
use clawban_kit::tokens::TypeRole;
use clawban_kit::ui::icons::{self, glyph};
use clawban_kit::ui::{Button, Chip, status_dot};
use rune::{El, PointerPress, Tx, col, el, row};

use super::columns::accent;
use super::listing::{Heading, Listing, Tab, line, tabs};
use super::menus;
use super::state::Popover;
use crate::shell::command::Command;
use crate::shell::open;
use crate::shell::state::AppState;
use crate::shell::views::ring;

const FILTERS: [Filter; 3] = [Filter::Working, Filter::Open, Filter::Done];

fn name(filter: Filter) -> &'static str {
    match filter {
        Filter::Working => "Working",
        Filter::Open => "Open",
        Filter::Done => "Done",
    }
}

fn nothing(filter: Filter, in_mission: bool) -> &'static str {
    match (filter, in_mission) {
        (Filter::Working, _) => "No agents working right now.",
        (Filter::Open, false) => "No open cards on this board.",
        (Filter::Open, true) => "No open cards in this mission.",
        (Filter::Done, false) => "No done cards yet.",
        (Filter::Done, true) => "No done cards in this mission yet.",
    }
}

pub fn view(
    app: &AppState,
    theme: &Theme,
    (anchor, filter, mission): (&'static str, Filter, Option<MissionId>),
    picked: usize,
) -> Option<El> {
    let view = app.view()?;
    let board = app.board(&view)?;
    let seen = app.seen_here();
    let facts = view.facts(board, seen);
    let on = board.with(&facts);
    let cards: Vec<_> = view.cards_on(board.id).collect();
    let refs = CardRefs {
        board,
        cards: &cards,
        starting: seen.starting,
        mission,
    };
    let counts = refs.counts();
    let groups = refs.groups(filter);
    let has_headers = filter != Filter::Working;
    let (mut body, mut rows, mut ids) = (Vec::new(), Vec::new(), Vec::new());
    for (nth, group) in groups.iter().enumerate() {
        if has_headers {
            let color = group
                .column
                .map(|c| accent(c, &app.settings().appearance, theme));
            let name = group.column.map_or("Other", |c| c.name.as_str());
            body.push(header(theme, name, color, group.cards.len(), nth == 0));
        }
        for card in &group.cards {
            let key: Rc<str> = format!("ref-{}", card.id).into();
            let is_starting = seen.starting.contains(&card.id);
            let said = card_refs::status_line(card, on, is_starting, !has_headers, seen.now);
            let shell = line(theme, &key, ids.len() == picked);
            body.push(entry(app, theme, shell, card, on, said, is_starting));
            rows.push(key);
            ids.push(card.id);
        }
    }
    let headers = if has_headers { groups.len() } else { 0 };
    let missions = view.missions_on(board.id).iter();
    let title = missions
        .into_iter()
        .find(|m| Some(m.id) == mission)
        .map(|m| m.title.clone());
    let heading = Heading {
        icon: if title.is_some() {
            &icons::FLAG
        } else {
            icons::named("rectangle.split.3x1")
        },
        title: title.unwrap_or_else(|| "Board cards".to_owned()),
        said: counts.summary(),
        button: None,
    };
    let p = &theme.p;
    let tabs = tabs(
        theme,
        FILTERS.map(|tab| Tab {
            tab,
            name: name(tab),
            count: match tab {
                Filter::Working => counts.working,
                Filter::Open => counts.open,
                Filter::Done => counts.done,
            },
            tint: match tab {
                Filter::Working => p.working(),
                Filter::Open => p.blue,
                Filter::Done => p.green,
            },
        }),
        filter,
        pick_filter,
    );
    let copied = ids.clone();
    let listing = Listing {
        anchor: anchor.to_owned(),
        width: theme.t.scaled(480.0),
        heading,
        tabs,
        height: theme.t.scaled(list_height(headers, rows.len())),
        body,
        rows: rows.into(),
        empty: nothing(filter, mission.is_some()),
        note: Some("Click a card to show it on the board".to_owned()),
        keys: "↑↓ select · ↩ show · ⌘C copy link",
    };
    Some(listing.build(
        theme,
        picked,
        move |app, index, tx| show(app, ids[index], tx),
        move |app, index, tx| {
            let view = app.view();
            if let Some(card) = view.as_ref().and_then(|v| v.card(copied[index])) {
                tx.copy(card_refs::copied_reference(card));
            }
        },
    ))
}

/// As tall as its content, up to 420 points; then it scrolls.
#[expect(clippy::cast_precision_loss, reason = "a few hundred rows")]
fn list_height(headers: usize, rows: usize) -> f32 {
    (headers as f32 * 26.0 + rows as f32 * 40.0 + 16.0).min(420.0)
}

fn pick_filter(app: &mut AppState, to: Filter, _: &mut Tx) {
    if let Some(screen) = app.board_screen_mut()
        && let Some(Popover::Refs { filter, .. }) = &mut screen.popover
    {
        *filter = to;
        screen.picked = 0;
    }
}

fn show(app: &mut AppState, card: CardId, tx: &mut Tx) {
    app.close_popover();
    app.show_card(card, tx);
}

fn header(
    theme: &Theme,
    name: &str,
    color: Option<ThemeColor>,
    count: usize,
    is_first: bool,
) -> El {
    let p = &theme.p;
    row()
        .w_full()
        .shrink_by(0.0)
        .center_y()
        .gap(6.0)
        .px(8.0)
        .pt(if is_first { 2.0 } else { 9.0 })
        .pb(3.0)
        .children(color.map(|color| status_dot(color, 8.0)))
        .child(
            theme
                .strong(name, TypeRole::Meta, p.text_dim)
                .role("heading"),
        )
        .child(theme.text(count.to_string(), TypeRole::Mono, p.text_faint))
}

fn entry(
    app: &AppState,
    theme: &Theme,
    shell: El,
    card: &Card,
    on: BoardContext<'_>,
    said: Option<String>,
    is_starting: bool,
) -> El {
    let p = &theme.p;
    let id = card.id;
    let agent = card.agent.as_ref();
    let is_working = is_starting || agent.is_some_and(|a| a.status.is_active());
    let need = NeedsYou::of(card, on, app.now());
    let failed = need.as_ref().map(|n| n.failed);
    let ink = match failed {
        Some(true) => p.red_text,
        Some(false) => p.amber_text,
        None if is_working => p.working(),
        None => p.text_faint,
    };
    let mark = match failed {
        _ if is_working => spinner(p.working().color(), 10.0, 1.5),
        Some(true) => glyph(theme, &icons::XMARK_OCTAGON_FILL, TypeRole::Meta, p.red),
        Some(false) => glyph(theme, &icons::ALERT_CIRCLE_FILL, TypeRole::Meta, p.amber),
        None => {
            let column = on.board.columns.iter().find(|c| c.id == card.column_id);
            let color = column.map(|c| accent(c, &app.settings().appearance, theme));
            status_dot(color.map_or(p.text_faint, |c| c.with_alpha(0.75)), 6.0)
        }
    };
    let words = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(1.0)
        .child(theme.strong(&card.title, TypeRole::Body, p.text).truncate())
        .children(
            said.as_ref()
                .map(|said| theme.text(said, TypeRole::Meta, ink).truncate()),
        );
    let label = match &said {
        Some(said) => format!("{}, {said}", card.title),
        None => card.title.clone(),
    };
    shell
        .label(label)
        .py(5.0)
        .help(format!("Show \"{}\" on the board", card.title))
        .on_press(move |app: &mut AppState, tx: &mut Tx| show(app, id, tx))
        .on_secondary_press(move |app: &mut AppState, at: PointerPress, tx: &mut Tx| {
            menus::open_reference(app, id, at, tx);
        })
        .child(el().size(14.0, 14.0).center().shrink_by(0.0).child(mark))
        .child(words)
        .children(chips(theme, card))
        .children(agent_buttons(theme, card))
}

/// A small button that is a chip.
fn chip(theme: &Theme, key: String, help: String, face: Chip) -> El {
    ring(theme, row())
        .key(key)
        .role("button")
        .label(help.clone())
        .help(help)
        .shrink_by(0.0)
        .radius(4.0)
        .focusable(true)
        .press_on_return()
        .child(face.build(theme).a11y_hidden())
}

fn chips(theme: &Theme, card: &Card) -> Vec<El> {
    let p = &theme.p;
    let id = card.id;
    let issue = card.linear_issue().map(|issue| {
        let name = &issue.identifier;
        let help = format!("Open {name} in Linear");
        chip(
            theme,
            format!("ref-issue-{id}"),
            help,
            Chip::new(name).mono(),
        )
        .on_press(move |app: &mut AppState, tx: &mut Tx| app.open_issue(id, tx))
    });
    let prs = card_refs::shown_prs(card);
    let more = prs.len().saturating_sub(2);
    let shown = prs.into_iter().take(2).map(|pr| {
        let mut face = Chip::new(format!("#{}", pr.number)).mono();
        match pr.state {
            Some(PrState::Merged) => face = face.tint(p.purple),
            Some(PrState::Open) => face = face.tint(p.green),
            _ => {}
        }
        let help = format!("Open PR #{}", pr.number);
        let url = pr.url.clone();
        chip(theme, format!("ref-pr-{id}-{}", pr.number), help, face).on_press(
            move |app: &mut AppState, tx: &mut Tx| app.open_pull_request_by_settings(&url, tx),
        )
    });
    let more = (more > 0).then(|| Chip::new(format!("+{more}")).build(theme));
    issue.into_iter().chain(shown).chain(more).collect()
}

fn agent_buttons(theme: &Theme, card: &Card) -> Vec<El> {
    let id = card.id;
    let Some(agent) = &card.agent else {
        return Vec::new();
    };
    let chat = agent.can_chat().then(|| {
        Button::icon(&icons::BUBBLE, "Open agent chat")
            .key(format!("ref-chat-{id}"))
            .on_press(move |app: &mut AppState, tx| {
                app.close_popover();
                app.run(Command::OpenAgent(id), tx);
            })
            .build(theme)
    });
    let outside = open::can_open(agent).then(|| {
        Button::icon(&icons::OPEN_OUT, open::label(agent.effective_runtime()))
            .key(format!("ref-open-{id}"))
            .on_press(move |app: &mut AppState, tx| {
                app.close_popover();
                app.run(Command::OpenAgentApp(id), tx);
            })
            .build(theme)
    });
    chat.into_iter().chain(outside).collect()
}
