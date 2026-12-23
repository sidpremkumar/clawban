//! The board's name, which switches boards, with Settings and the three places under it. The rail has those two where
//! there is one.

use clawban_kit::tokens::{TypeRole, radius};
use clawban_kit::ui::icons::{self, glyph};
use clawban_kit::ui::{Button, segmented};
use rune::{El, col, el, row};

use super::Ui;
use super::parts::{SIDE, TOUCH};
use crate::app::App;
use crate::state::nav::Place;

pub fn header(ui: &Ui<'_>) -> El {
    let (theme, p) = (&ui.theme, &ui.theme.p);
    let board = ui.app.store.board();
    let name = row()
        .min_h(TOUCH)
        .shrink()
        .min_w(0.0)
        .center_y()
        .gap(9.0)
        .child(
            el().size(24.0, 24.0)
                .shrink_by(0.0)
                .radius(radius::MD)
                .fill(board.color.color()),
        )
        .child(ui.headline(&board.name).shrink().min_w(0.0).truncate())
        .child(glyph(
            theme,
            &icons::CHEVRON_DOWN,
            TypeRole::Meta,
            p.text_dim,
        ));
    let label = format!("Switch board, current board {}", board.name);
    let name = ui.tap(name, "switch-board", label, |app, _| app.open_switcher());
    let gear = (!ui.rail).then(|| {
        Button::icon(&icons::GEAR, "Settings")
            .key("open-settings")
            .on_press(|app: &mut App, _| app.open_settings())
            .build(theme)
    });
    let places = (!ui.rail).then(|| places(ui));
    col()
        .w_full()
        .shrink_by(0.0)
        .gap(8.0)
        .px(SIDE)
        .pt(4.0)
        .pb(10.0)
        .fill(p.toolbar.color())
        .child(
            row()
                .w_full()
                .center_y()
                .gap(10.0)
                .child(name)
                .child(el().grow(1.0))
                .children(gear),
        )
        .children(places)
}

fn places(ui: &Ui<'_>) -> El {
    let waiting = match ui.app.store.inbox().len() {
        0 => "Inbox".to_owned(),
        count => format!("Inbox {count}"),
    };
    let here = Place::ALL.iter().position(|p| *p == ui.app.nav.place);
    segmented(
        &ui.theme,
        "View",
        &["Captain", &waiting, "Board"],
        here.unwrap_or_default(),
        |app: &mut App, picked, _| {
            if let Some(place) = Place::ALL.get(picked) {
                app.go(*place);
            }
        },
    )
    .w_full()
}
