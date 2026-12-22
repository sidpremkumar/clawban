//! Every pull request on the board, by card, most urgent first.

use clawban_domain::board::Board;
use clawban_domain::card::Card;
use clawban_domain::ids::BoardId;
use clawban_domain::pr::link::repository;
use clawban_domain::pr::list::{Counts, PrFilter, PrItem, groups};
use clawban_domain::pr::status::{ShownState, is_failing, shown_state};
use clawban_engine::monitor::acts::Worktree;
use clawban_engine::query::View;
use clawban_kit::theme::Theme;
use clawban_kit::tokens::TypeRole;
use clawban_kit::ui::Button;
use clawban_kit::ui::counted;
use clawban_kit::ui::icons::{self, glyph};
use rune::{El, PointerPress, Tx, row};

use super::agents::Agents;
use super::listing::{Heading, Listing, Tab, line, tabs};
use super::state::Popover;
use crate::screens::prs::github::Trouble;
use crate::screens::prs::{advice, menu, parts};
use crate::shell::state::AppState;
use crate::shell::views::ring;

/// The panel's tabs, in its order.
const FILTERS: [PrFilter; 5] = [
    PrFilter::Open,
    PrFilter::NeedsReview,
    PrFilter::Failing,
    PrFilter::Merged,
    PrFilter::All,
];

pub const BUTTON: &str = "board-prs";

pub fn items(app: &AppState, view: &View, board: BoardId) -> Vec<PrItem> {
    let seen = app.seen_here();
    let Some(summary) = view.board_summary(board, seen) else {
        return Vec::new();
    };
    let prs = summary.pull_requests.into_iter();
    prs.map(|(card, pr)| PrItem {
        card,
        pr: pr.clone(),
        details: seen.pulls.iter().find(|d| d.url == pr.url).cloned(),
    })
    .collect()
}

/// The button's count, and what it says when pointed at.
pub fn button_words(items: &[PrItem]) -> (usize, usize, String) {
    let is = |item: &&PrItem| {
        let state = shown_state((&item.pr, item.details.as_ref()));
        matches!(state, ShownState::Open | ShownState::Draft)
    };
    let open = items.iter().filter(is).count();
    let failing = items
        .iter()
        .filter(|i| is_failing((&i.pr, i.details.as_ref())))
        .count();
    let mut help = match open {
        0 => "Pull requests on this board".to_owned(),
        some => counted(some, "open pull request"),
    };
    if failing > 0 {
        help.push_str(&format!(", {failing} failing"));
    }
    (open, failing, help)
}

pub fn view(app: &AppState, theme: &Theme, filter: PrFilter, picked: usize) -> Option<El> {
    let view = app.view()?;
    let board: &Board = app.board(&view)?;
    let items = items(app, &view, board.id);
    let counts = Counts::of(&items);
    let groups = groups(&items, filter);
    let (mut body, mut rows, mut urls) = (Vec::new(), Vec::new(), Vec::new());
    for (nth, group) in groups.iter().enumerate() {
        if let Some(card) = view.card(group.card) {
            body.push(header(app, theme, card, nth == 0));
        }
        for item in &group.items {
            let key = format!("pr-{}", item.pr.url);
            let shell = line(theme, key.clone(), urls.len(), picked);
            body.push(entry(theme, shell, item, urls.len()));
            rows.push(key);
            urls.push(item.pr.url.clone());
        }
    }
    let trouble = app.agents().and_then(Agents::github_trouble);
    let is_unusable = matches!(trouble, Some(Trouble::NoGh | Trouble::SignedOut));
    let refresh = Button::icon(&icons::ARROW_CLOCKWISE, "Refresh from GitHub")
        .key("prs-refresh")
        .disabled(is_unusable)
        .on_press(AppState::refresh_pulls);
    let copied = urls.clone();
    let listing = Listing {
        anchor: BUTTON.to_owned(),
        width: theme.t.scaled(520.0),
        heading: Heading {
            icon: &icons::PULL_REQUEST,
            title: "Pull requests".to_owned(),
            said: format!("{} open · {} total", counts.open, counts.all),
            button: Some(refresh.build(theme)),
        },
        tabs: tabs(
            theme,
            FILTERS.map(|tab| Tab {
                tab,
                name: tab.title(),
                count: counts.get(tab),
                tint: parts::tint(theme, tab),
            }),
            filter,
            pick_filter,
        ),
        height: theme.t.scaled(list_height(groups.len(), rows.len())),
        body,
        rows,
        empty: if items.is_empty() {
            "No pull requests on this board yet."
        } else {
            "Nothing here."
        },
        note: trouble.map(|why| advice(app, &why)),
        keys: "↑↓ select · ↩ open · ⌘C copy link",
    };
    Some(listing.build(
        theme,
        picked,
        move |app, index, tx| app.open_pull_request_by_settings(&urls[index], tx),
        move |_, index, tx| tx.copy(copied[index].clone()),
    ))
}

/// As tall as its content, up to 440 points; then it scrolls.
#[expect(clippy::cast_precision_loss, reason = "a few hundred rows")]
fn list_height(groups: usize, rows: usize) -> f32 {
    (groups as f32 * 30.0 + rows as f32 * 30.0 + 16.0).min(440.0)
}

fn pick_filter(app: &mut AppState, to: PrFilter, _: &mut Tx) {
    if let Some(screen) = app.board_screen_mut()
        && let Some(Popover::Pulls(filter)) = &mut screen.popover
    {
        *filter = to;
        screen.picked = 0;
    }
}

fn header(app: &AppState, theme: &Theme, card: &Card, is_first: bool) -> El {
    let p = &theme.p;
    let id = card.id;
    let name = ring(theme, row())
        .key(format!("prs-card-{id}"))
        .role("button")
        .label(format!("Select this card: {}", card.title))
        .help("Select this card")
        .min_w(0.0)
        .grow(1.0)
        .center_y()
        .gap(6.0)
        .px(8.0)
        .focusable(true)
        .press_on_return()
        .on_press(move |app: &mut AppState, tx: &mut Tx| {
            app.close_popover();
            app.show_card(id, tx);
        })
        .children(card.linear_issue().map(|issue| {
            theme
                .strong(&issue.identifier, TypeRole::Mono, p.text_faint)
                .shrink_by(0.0)
        }))
        .child(
            theme
                .strong(&card.title, TypeRole::Meta, p.text_dim)
                .truncate()
                .shrink()
                .min_w(0.0),
        )
        .child(glyph(
            theme,
            &icons::CHEVRON_RIGHT,
            TypeRole::Micro,
            p.text_faint,
        ));
    let settle = card.agent.as_ref().map(|agent| {
        let (is_settled, is_busy) = (agent.settled, agent.status.is_active());
        let (label, help) = if is_settled {
            ("Unsettle", "Bring the T3 thread back into the active list")
        } else {
            ("Settle", "Mark the T3 thread done (settle it)")
        };
        Button::secondary(label)
            .key(format!("prs-settle-{id}"))
            .help(help)
            .disabled((!is_settled && is_busy) || app.is_letting_go(id))
            .on_press(move |app: &mut AppState, tx| {
                app.settle_agent(id, !is_settled, Worktree::Keep, tx);
            })
            .build(theme)
    });
    row()
        .w_full()
        .shrink_by(0.0)
        .center_y()
        .gap(4.0)
        .pt(if is_first { 2.0 } else { 10.0 })
        .pb(3.0)
        .child(name)
        .children(settle)
}

fn entry(theme: &Theme, shell: El, item: &PrItem, index: usize) -> El {
    let p = &theme.p;
    let details = item.details.as_ref();
    let state = shown_state((&item.pr, details));
    let title = parts::known_title(details)
        .map(str::to_owned)
        .or_else(|| repository(&item.pr))
        .unwrap_or_else(|| item.pr.url.clone());
    let (number, url) = (item.pr.number, item.pr.url.clone());
    let ink = if state.is_live() { p.text } else { p.text_dim };
    let facts = details.map(|d| parts::facts(theme, d, state));
    let (copy, open, menu_url) = (url.clone(), url.clone(), url);
    let link = Button::icon(&icons::LINK, "Copy link")
        .key(format!("pr-copy-{copy}"))
        .on_press(move |_: &mut AppState, tx| tx.copy(copy.clone()));
    let button = Button::secondary("Open")
        .key(format!("pr-open-{open}"))
        .on_press(move |app: &mut AppState, tx| app.open_pull_request_by_settings(&open, tx));
    shell
        .label(format!("Pull request #{number}, {title}"))
        .py(4.0)
        .on_press(move |app: &mut AppState, _: &mut Tx| {
            if let Some(screen) = app.board_screen_mut() {
                screen.picked = index;
            }
        })
        .on_secondary_press(move |app: &mut AppState, at: PointerPress, tx: &mut Tx| {
            menu::open(app, number, &menu_url, at, tx);
        })
        .child(parts::state_mark(theme, state))
        .child(
            theme
                .strong(format!("#{number}"), TypeRole::Mono, p.text_dim)
                .shrink_by(0.0),
        )
        .child(
            theme
                .text(title, TypeRole::Body, ink)
                .truncate()
                .grow(1.0)
                .min_w(0.0),
        )
        .children(facts.into_iter().flatten())
        .child(link.build(theme))
        .child(button.build(theme))
}
