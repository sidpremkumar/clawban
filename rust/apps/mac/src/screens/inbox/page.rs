//! What stands in the inbox, for the tab and for the tray over the captain's chat: the waiting agents, the minion's
//! items and the resolved ones.

use clawban_domain::board::Board;
use clawban_domain::bridge::{Item, ItemKind, Tier, WaitingAgent};
use clawban_domain::inbox::InboxItem;
use clawban_kit::theme::{Theme, ThemeColor};
use clawban_kit::tokens::{TypeRole, radius};
use clawban_kit::ui::icons::{self, glyph};
use clawban_kit::ui::{EmptyState, mono_badge};
use rune::{El, Icon, ScrollSpec, Tx, col, el, row};

use super::counts::{Items, RESOLVED_ON_PAGE};
use crate::screens::bridge::{forms, requests};
use crate::screens::canvases::state::Place;
use crate::shell::state::AppState;
use crate::shell::views::ring;

/// How wide the list gets.
const READABLE: f32 = 720.0;
/// Around the list.
const PADDING: f32 = 14.0;

/// What a board's inbox shows.
pub struct Shown<'a> {
    pub board: &'a Board,
    pub waiting: &'a [WaitingAgent],
    pub items: Items<'a>,
}

impl Shown<'_> {
    pub fn is_empty(&self) -> bool {
        self.waiting.is_empty() && self.items.open.is_empty() && self.items.in_review.is_empty()
    }

    fn item(&self, kind: ItemKind) -> Item {
        Item {
            board_id: self.board.id,
            board_name: self.board.name.clone(),
            tier: Tier::Blocking,
            since: None,
            kind,
        }
    }

    /// The agents that wait, each answered in place.
    pub fn agents(&self, app: &AppState, theme: &Theme) -> Vec<El> {
        let rows = self.waiting.iter().map(|waiting| {
            let item = self.item(ItemKind::AgentRequest(waiting.clone()));
            requests::view(app, theme, &item, waiting).key(format!("waiting-{}", waiting.card_id))
        });
        rows.collect()
    }

    /// Some of the minion's items, `width` wide.
    pub fn rows(&self, app: &AppState, theme: &Theme, items: &[&InboxItem], width: f32) -> Vec<El> {
        let rows = items.iter().map(|inbox| {
            let item = self.item(ItemKind::Inbox((*inbox).clone()));
            let place = Place::Inbox(inbox.id.clone());
            let row = forms::inbox(app, theme, &item, (inbox, place), width);
            let row = row.key(format!("item-{}", inbox.id));
            let is_quiet = inbox.is_held() || self.board.is_pending_captain_review(inbox);
            if is_quiet { row.opacity(0.6) } else { row }
        });
        rows.collect()
    }
}

/// The Inbox tab.
pub fn view(app: &AppState, theme: &Theme, shown: &Shown<'_>, width: f32) -> El {
    let p = &theme.p;
    let inner = (width - 2.0 * PADDING).min(READABLE);
    let items = &shown.items;
    let list = if shown.is_empty() {
        col().w_full().pt(40.0).gap(20.0).child(
            EmptyState::new(&icons::TRAY, "Inbox zero")
                .body(
                    "Nothing is waiting on you. Decisions and actions the minion brings, and agents blocked on an \
                     answer, show up here.",
                )
                .build(theme),
        )
    } else {
        let blocking = if items.is_blocking(0) {
            p.amber
        } else {
            p.text_dim
        };
        col()
            .w_full()
            .gap(18.0)
            .children(section(
                theme,
                (&icons::HAND_RAISED, "Agents waiting", p.amber),
                shown.agents(app, theme),
            ))
            .children(section(
                theme,
                (&icons::TRAY, "From the minion", blocking),
                shown.rows(app, theme, &items.open, inner),
            ))
            .children(section(
                theme,
                (&icons::CLOCK, "Awaiting captain review", p.text_dim),
                shown.rows(app, theme, &items.in_review, inner),
            ))
    };
    let resolved = resolved(app, theme, &items.resolved);
    col().w_full().grow(1.0).min_h(0.0).child(
        col()
            .key("inbox-list")
            .role("region")
            .label("Inbox")
            .w_full()
            .h_full()
            .items_center()
            .padding(PADDING)
            .scroll(ScrollSpec::default())
            .child(col().w(inner).gap(18.0).child(list).children(resolved)),
    )
}

fn section(
    theme: &Theme,
    (icon, title, tint): (&'static Icon, &str, ThemeColor),
    rows: Vec<El>,
) -> Option<El> {
    let count = rows.len();
    let heading = row()
        .center_y()
        .gap(6.0)
        .role("heading")
        .label(format!("{title}, {count}"))
        .child(glyph(theme, icon, TypeRole::Micro, tint))
        .child(
            theme
                .text(title.to_uppercase(), TypeRole::Micro, theme.p.text_dim)
                .a11y_hidden(),
        )
        .child(mono_badge(theme, count.to_string(), Some(tint)).a11y_hidden());
    let section = col().key(title.to_owned()).w_full().gap(8.0);
    (count > 0).then(|| section.child(heading).children(rows))
}

/// What was settled, folded until it is asked for.
fn resolved(app: &AppState, theme: &Theme, items: &[&InboxItem]) -> Option<El> {
    let p = &theme.p;
    let is_open = app.inbox().is_some_and(|inbox| inbox.shows_resolved);
    let items = &items[..items.len().min(RESOLVED_ON_PAGE)];
    let count = items.len();
    let heading = fold(
        theme,
        "inbox-resolved",
        format!("Resolved, {count}"),
        is_open,
    )
    .child(glyph(theme, &icons::CHECK_CIRCLE, TypeRole::Micro, p.green))
    .child(theme.text("RESOLVED", TypeRole::Micro, p.text_dim))
    .child(theme.text(count.to_string(), TypeRole::Mono, p.text_faint))
    .child(chevron(theme, is_open))
    .on_press(|app: &mut AppState, _: &mut Tx| {
        app.inbox_mut().shows_resolved ^= true;
    });
    let rows = items.iter().enumerate().map(|(at, item)| {
        let line = settled(theme, item).px(10.0).py(7.0);
        let rule = (at > 0).then(|| el().w_full().h(1.0).fill(p.hairline.color()));
        let row = col().key(format!("settled-{}", item.id)).w_full();
        row.children(rule).child(line)
    });
    let list = is_open.then(|| {
        col()
            .w_full()
            .radius(radius::LG)
            .fill(p.card.color())
            .border(1.0, p.hairline.color())
            .children(rows)
    });
    (count > 0).then(|| col().w_full().gap(6.0).child(heading).children(list))
}

/// A line that folds what is under it.
pub fn fold(theme: &Theme, key: &'static str, label: String, is_open: bool) -> El {
    ring(theme, row())
        .key(key)
        .role("button")
        .label(label)
        .expanded(is_open)
        .focusable(true)
        .press_on_return()
        .w_full()
        .center_y()
        .gap(6.0)
        .radius(radius::SM)
}

pub fn chevron(theme: &Theme, is_open: bool) -> El {
    let icon = if is_open {
        &icons::CHEVRON_DOWN
    } else {
        &icons::CHEVRON_RIGHT
    };
    glyph(theme, icon, TypeRole::Micro, theme.p.text_faint)
}

/// A settled item and what became of it.
pub fn settled(theme: &Theme, item: &InboxItem) -> El {
    let p = &theme.p;
    let answer = item.resolution.as_deref().unwrap_or_default();
    row()
        .w_full()
        .center_y()
        .gap(8.0)
        .child(glyph(theme, &icons::CHECKMARK, TypeRole::Micro, p.green))
        .child(
            theme
                .text(item.display_summary(), TypeRole::Meta, p.text_dim)
                .truncate()
                .grow(1.0)
                .min_w(0.0),
        )
        .child(
            theme
                .text(answer, TypeRole::Meta, p.text_faint)
                .truncate()
                .max_w(180.0),
        )
}
