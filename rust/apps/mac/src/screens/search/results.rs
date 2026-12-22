//! The list of what was found.

use clawban_domain::card::Card;
use clawban_domain::card::agent::{AgentStatus, CardAgent};
use clawban_domain::ids::BoardId;
use clawban_domain::pr::PrState;
use clawban_engine::query::View;
use clawban_kit::theme::{Theme, ThemeColor};
use clawban_kit::tokens::{MEDIUM, REGULAR, TypeRole, radius};
use clawban_kit::ui::icons::glyph;
use clawban_kit::ui::{BoardIcon, EmptyState, board_icon, icons, mono_badge};
use rune::{El, Icon, ScrollSpec, Tx, col, el, row};

use super::find::Found;
use super::{FIELD, STEP};
use crate::shell::state::AppState;
use crate::shell::views::ring;

const LIST: &str = "search-list";

pub fn list(
    app: &AppState,
    theme: &Theme,
    found: &[Found],
    picked: Option<&Found>,
    limit: usize,
) -> El {
    let Some(view) = app.view() else {
        return el();
    };
    if found.is_empty() {
        let has_agents = view.cards_with_agents().next().is_some();
        let says = if has_agents {
            "No matching agents."
        } else {
            "No cards have an agent yet."
        };
        return EmptyState::new(&icons::SEARCH, says).build(theme);
    }
    let is_agent = |f: &&Found| matches!(f, Found::Agent(_));
    let agents: Vec<_> = found.iter().filter(is_agent).collect();
    let cards: Vec<_> = found
        .iter()
        .filter(|f| matches!(f, Found::Card(_)))
        .collect();
    let boards: Vec<_> = found
        .iter()
        .filter(|f| matches!(f, Found::Board(_)))
        .collect();
    let hidden = agents.len().saturating_sub(limit);
    let mut rows = col().w_full().gap(2.0);
    let shows_headings = !(cards.is_empty() && boards.is_empty());
    let sections = [("Agents", agents), ("Cards", cards), ("Boards", boards)];
    for (title, hits) in sections {
        if hits.is_empty() {
            continue;
        }
        if shows_headings {
            rows = rows.child(heading(theme, title));
        }
        for hit in hits.iter().take(limit) {
            rows = rows.children(result(app, theme, &view, **hit, picked == Some(hit)));
        }
        if title == "Agents" && hidden > 0 {
            rows = rows.child(more(theme, hidden));
        }
    }
    col()
        .key(LIST)
        .role("listbox")
        .label("Results")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .child(rows)
}

fn heading(theme: &Theme, title: &str) -> El {
    theme
        .text(title.to_uppercase(), TypeRole::Micro, theme.p.text_faint)
        .role("heading")
        .label(title)
        .px(8.0)
        .pt(8.0)
        .pb(3.0)
}

fn more(theme: &Theme, hidden: usize) -> El {
    let label = format!("Show {} more ({hidden} hidden)", hidden.min(STEP));
    ring(theme, row())
        .key("search-more")
        .role("button")
        .label(label.clone())
        .focusable(true)
        .press_on_return()
        .on_press(|app: &mut AppState, _: &mut Tx| app.search_mut().limit += STEP)
        .w_full()
        .center()
        .gap(5.0)
        .py(6.0)
        .radius(radius::MD)
        .hover_fill(theme.p.card_hover.faded(0.65))
        .child(glyph(
            theme,
            &icons::CHEVRON_DOWN,
            TypeRole::Micro,
            theme.p.text_dim,
        ))
        .child(theme.text(label, TypeRole::Meta, theme.p.text_dim))
}

/// How an agent is doing, in one mark.
fn mark(theme: &Theme, agent: &CardAgent, awaits_user: bool) -> (&'static Icon, ThemeColor) {
    let p = &theme.p;
    if agent.needs_input() {
        return (&icons::BUBBLE_QUESTION_FILL, p.amber);
    }
    if awaits_user {
        return (&icons::ARROW_REPLY, p.amber);
    }
    match agent.status {
        AgentStatus::Failed => (&icons::XMARK_OCTAGON_FILL, p.red),
        _ if agent.is_working() => (&icons::CIRCLE_DASHED, p.accent),
        _ if agent.has_merged_pr() => (&icons::MERGE, p.purple),
        _ if agent.open_pr_count() > 0 => (&icons::PULL_REQUEST, p.green),
        AgentStatus::Completed | AgentStatus::Idle => (&icons::CHECK_CIRCLE, p.green),
        _ => (&icons::CIRCLE, p.text_dim),
    }
}

fn result(app: &AppState, theme: &Theme, view: &View, hit: Found, is_picked: bool) -> Option<El> {
    let p = &theme.p;
    let board_name = |id: BoardId| view.board(id).map_or("", |b| b.name.as_str()).to_owned();
    let (icon, title, detail, badges) = match hit {
        Found::Agent(id) => {
            let card = view.card(id)?;
            let agent = card.agent.as_ref()?;
            let board = view.board(card.board_id)?;
            let facts = view.facts(board, app.seen());
            let awaits = board.with(&facts).awaits_user(card, app.now());
            let (icon, tint) = mark(theme, agent, awaits);
            let detail = format!("{} · {}", board.name, agent.display_state(awaits));
            let icon = glyph(theme, icon, TypeRole::Body, tint);
            (icon, card.title.clone(), detail, badges(theme, card))
        }
        Found::Card(id) => {
            let card = view.card(id)?;
            let column = view.board(card.board_id).and_then(|board| {
                let mut columns = board.columns.iter();
                columns.find(|c| c.id == card.column_id)
            });
            let board = board_name(card.board_id);
            let detail = match column {
                Some(column) => format!("{board} · {}", column.name),
                None => board,
            };
            let icon = glyph(theme, &icons::DOCUMENT, TypeRole::Body, p.text_dim);
            (icon, card.title.clone(), detail, badges(theme, card))
        }
        Found::Board(id) => {
            let board = view.board(id)?;
            let count = view.cards_on(id).count();
            let detail = match count {
                1 => "1 card".to_owned(),
                count => format!("{count} cards"),
            };
            let icon = match &board.icon {
                Some(clawban_domain::board::BoardIcon::Emoji(emoji)) => BoardIcon::Emoji(emoji),
                _ => BoardIcon::Symbol(&board.symbol),
            };
            let icon = board_icon(theme, icon, theme.t.scaled(14.0), p.text_dim);
            (icon, board.name.clone(), detail, Vec::new())
        }
    };
    let help = match hit {
        Found::Agent(_) => {
            "Double-click or press Return to open its chat · ⌘Return shows it on the board"
        }
        Found::Card(_) => "Double-click or press Return to show it on the board",
        Found::Board(_) => "Double-click or press Return to open the board",
    };
    let weight = if is_picked { MEDIUM } else { REGULAR };
    let style = theme.t.font_weight(TypeRole::Body, weight);
    let row = ring(theme, row())
        .key(hit.key())
        .role("option")
        .label(format!("{title}, {detail}"))
        .help(help)
        .a11y_selected(is_picked)
        .w_full()
        .center_y()
        .gap(8.0)
        .px(8.0)
        .py(6.0)
        .radius(radius::MD)
        .on_press(move |app: &mut AppState, tx: &mut Tx| {
            app.pick_found(hit);
            // The field keeps the keyboard, so Return opens what was clicked.
            tx.focus(FIELD, false);
        })
        .on_double_press(move |app: &mut AppState, tx: &mut Tx| {
            app.pick_found(hit);
            app.open_found(tx);
        })
        .child(el().w(18.0).shrink_by(0.0).center().child(icon))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(theme.styled(title, style, p.text).truncate())
                .child(theme.text(detail, TypeRole::Meta, p.text_faint).truncate()),
        )
        .children(badges);
    Some(if is_picked {
        row.fill(p.selection_fill.color())
            .border(1.0, p.selection_border.color())
    } else {
        row.border(1.0, rune::Color::TRANSPARENT)
            .hover_fill(p.card_hover.faded(0.65))
    })
}

/// The issue, and the first three pull requests.
fn badges(theme: &Theme, card: &Card) -> Vec<El> {
    let p = &theme.p;
    let issue = card.linear_issue().map(|i| i.identifier.clone());
    let mut all: Vec<El> = issue
        .map(|id| mono_badge(theme, id, None))
        .into_iter()
        .collect();
    let prs = card.agent.as_ref().map_or(&[][..], |a| &a.pull_requests);
    all.extend(prs.iter().take(3).map(|pr| {
        let tint = match pr.state {
            Some(PrState::Merged) => Some(p.purple),
            Some(PrState::Open) => Some(p.green),
            _ => None,
        };
        mono_badge(theme, format!("#{}", pr.number), tint)
    }));
    if prs.len() > 3 {
        all.push(mono_badge(theme, format!("+{}", prs.len() - 3), None));
    }
    all
}
