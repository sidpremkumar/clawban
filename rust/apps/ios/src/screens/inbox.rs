//! Everything that waits for you on this board, each to be dealt with where it stands.

use clawban_kit::ui::{EmptyState, icons};
use rune::{El, ScrollSpec, col};

use super::parts::SIDE;
use super::{Ui, header, work};
use crate::state::store::InboxItem;

pub fn inbox(ui: &Ui<'_>) -> El {
    let items = ui.app.store.inbox();
    let title = ui.section("Needs you", items.len(), ui.theme.p.amber);
    let screen = col().key("inbox").child(header::header(ui));
    if items.is_empty() {
        let empty = EmptyState::new(&icons::CHECK_CIRCLE_FILL, "All clear")
            .body("Nothing is waiting on you on this board.")
            .build(&ui.theme);
        return screen
            .child(col().w_full().px(SIDE).pt(14.0).child(title))
            .child(empty.grow(1.0).min_h(0.0));
    }
    let rows = items.into_iter().map(|item| match item {
        InboxItem::Decision(mission, question) => {
            work::decision(ui, "inbox", mission, question, true)
        }
        InboxItem::Card(card) => work::waiting(ui, "inbox", card, true),
    });
    screen.child(
        col()
            .key("inbox-list")
            .role("list")
            .label("Needs you")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .scroll(ScrollSpec::default())
            .child(
                col()
                    .w_full()
                    .px(SIDE)
                    .py(14.0)
                    .gap(10.0)
                    .child(title)
                    .children(rows),
            ),
    )
}
