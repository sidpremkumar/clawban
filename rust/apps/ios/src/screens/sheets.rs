//! The sheets that come up from the bottom: the board switcher and Settings.

use clawban_kit::tokens::{TypeRole, radius};
use clawban_kit::ui::icons::{self, glyph};
use clawban_kit::ui::{Chip, EmptyState, Field};
use rune::{Cx, El, col, el, row};
use rune_kit::Sheet;
use rune_kit::headless::SheetDesktopPresentation;

use super::Ui;
use super::parts::{SIDE, TOUCH};
use crate::app::App;
use crate::state::model::{Board, BoardSection};
use crate::theme::{ACCENT_TEXT, WORKING_TEXT};

pub fn switcher(ui: &Ui<'_>, cx: &Cx<App>, layer: &mut Vec<El>) {
    let app = ui.app;
    if !app.switcher.is_open() {
        return;
    }
    let search = Field::new("Search boards", &app.drafts.search)
        .placeholder("Search boards")
        .fill(ui.theme.p.card)
        .padding(12.0, 8.0)
        .key("board-search")
        .on_edit(|app: &mut App| &mut app.drafts.search)
        .build(&ui.theme);
    let query = app.drafts.search.text.trim().to_lowercase();
    let sections = BoardSection::ALL.into_iter().filter_map(|section| {
        let boards = app.store.boards().iter();
        let found: Vec<_> = boards
            .filter(|b| b.section == section && b.name.to_lowercase().contains(&query))
            .collect();
        (!found.is_empty()).then(|| {
            col()
                .key(section.label())
                .w_full()
                .gap(8.0)
                .child(
                    ui.label(section.label(), ui.theme.p.text_faint)
                        .role("heading"),
                )
                .children(found.into_iter().map(|board| board_row(ui, board)))
        })
    });
    let sections: Vec<_> = sections.collect();
    let none = sections.is_empty().then(|| {
        EmptyState::new(&icons::SEARCH, "No boards found")
            .body("No board's name has that in it.")
            .build(&ui.theme)
    });
    let content = col()
        .w_full()
        .gap(16.0)
        .child(search)
        .children(sections)
        .children(none);
    Sheet::new("switcher", &app.switcher)
        .label("Switch board")
        .desktop_presentation(SheetDesktopPresentation::Sheet)
        .padding(SIDE)
        .bind(|app: &mut App| &mut app.switcher)
        .child(content)
        .build(&ui.theme.kit, cx, layer);
}

fn board_row(ui: &Ui<'_>, board: &Board) -> El {
    let p = &ui.theme.p;
    let current = board.id == ui.app.store.board().id;
    let (waiting, working) = (board.waiting_count(), board.working_count());
    let waits = (waiting > 0).then(|| format!("{waiting} waiting"));
    let works = (working > 0).then(|| format!("{working} working"));
    let label = [Some(board.name.clone()), waits.clone(), works.clone()];
    let label = label.into_iter().flatten().collect::<Vec<_>>().join(", ");
    let name = ui
        .theme
        .strong(&*board.name, TypeRole::Body, p.text)
        .key(format!("board-name-{}", board.id));
    let chips = [
        waits.map(|text| ui.chip(Chip::new(text).tint(p.amber))),
        works.map(|text| ui.chip(Chip::new(text).tint(WORKING_TEXT))),
    ];
    let chips = chips.into_iter().flatten();
    let says = if ui.narrow() {
        let under =
            (waiting + working > 0).then(|| row().w_full().flex_wrap().gap(8.0).children(chips));
        let both = col().grow(1.0).min_w(0.0).gap(6.0);
        vec![both.child(name.w_full().truncate()).children(under)]
    } else {
        let name = name.grow(1.0).min_w(0.0).truncate();
        std::iter::once(name).chain(chips).collect()
    };
    let face = row()
        .w_full()
        .min_h(TOUCH)
        .center_y()
        .gap(12.0)
        .padding(11.0)
        .radius(radius::LG)
        .fill(if current { p.card_hover } else { p.card }.color())
        .border(1.0, p.card_border.color())
        .child(
            el().size(32.0, 32.0)
                .shrink_by(0.0)
                .radius(radius::LG)
                .fill(board.color.color()),
        )
        .children(says)
        .children(
            current.then(|| glyph(&ui.theme, &icons::CHECKMARK, TypeRole::Body, ACCENT_TEXT)),
        );
    let id = board.id.clone();
    ui.tap(face, format!("board-{}", board.id), label, move |app, _| {
        app.pick_board(&id)
    })
    .checked(current)
}

pub fn settings(ui: &Ui<'_>, cx: &Cx<App>, layer: &mut Vec<El>) {
    let app = ui.app;
    if !app.settings.is_open() {
        return;
    }
    let content = EmptyState::new(&icons::GEAR, "Settings")
        .body("Sync, notifications and the Mac connection will live here.")
        .build(&ui.theme);
    Sheet::new("settings", &app.settings)
        .label("Settings")
        .desktop_presentation(SheetDesktopPresentation::Sheet)
        .padding(SIDE)
        .bind(|app: &mut App| &mut app.settings)
        .child(content)
        .build(&ui.theme.kit, cx, layer);
}
