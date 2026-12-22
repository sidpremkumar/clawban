//! What is done with the board as a whole, over the next bar: its menu, its pull requests, a new card, the search and the
//! captain.

use clawban_domain::pr::list::PrFilter;
use clawban_engine::command::{BoardCommand, PanelEdit, ReviewEdit, UiCommand};
use clawban_kit::theme::Theme;
use clawban_kit::tokens::TypeRole;
use clawban_kit::ui::icons;
use clawban_kit::ui::{Button, Field, segmented};
use rune::{El, TextEdit, Tx, el, row};

use super::state::{Popover, board_or_new};
use super::{menus, prs};
use crate::shell::command::Command;
use crate::shell::state::AppState;

pub fn view(app: &AppState, theme: &Theme) -> Option<El> {
    let (view, screen) = (app.view()?, app.board_screen()?);
    let board = app.board(&view)?;
    let options = Button::icon(&icons::ELLIPSIS, "Board Options")
        .key("board-options")
        .help("Board options: Done column, Linear, canvases and settings")
        .on_press(|app: &mut AppState, tx| menus::open_board(app, tx));
    let review = board.review.is_some().then(|| {
        segmented(
            theme,
            "View",
            &["Review", "Cards"],
            1,
            |app: &mut AppState, index, tx| {
                if index == 0
                    && let Some(board) = app.selected
                {
                    let edit = Box::new(ReviewEdit::ShowsKanban(false));
                    app.apply(BoardCommand::EditReview(board, edit), tx);
                }
            },
        )
        .help("Switch between reviewing pull requests and this board's cards")
    });
    let has_agents = view
        .board_summary(board.id, app.seen_here())
        .is_some_and(|s| s.has_agents);
    let has_workspace = board.t3.is_some() || board.rex.is_some();
    let pulls = (has_agents || has_workspace).then(|| {
        let (open, failing, help) = prs::button_words(&prs::items(app, &view, board.id));
        let mut button = Button::secondary(open.to_string())
            .leading(&icons::PULL_REQUEST)
            .key(prs::BUTTON)
            .help(help.clone())
            .selected(matches!(screen.popover, Some(Popover::Pulls(_))))
            .on_press(|app: &mut AppState, tx| {
                if let Some(screen) = app.board_screen_mut() {
                    screen.toggle(Popover::Pulls(PrFilter::Open));
                }
                app.refresh_pulls(tx);
            });
        if failing > 0 {
            button = button.tint(theme.p.red_text);
        }
        button.build(theme).label(format!("Pull requests: {help}"))
    });
    let new = Button::secondary("New Session")
        .leading(&icons::PLUS)
        .key("board-new")
        .help("New session: start a coding agent on its own card (⌘N)")
        .on_press(|app: &mut AppState, tx| app.run(Command::NewTask, tx));
    let more = Button::icon(&icons::CHEVRON_DOWN, "More ways to add a card")
        .key("board-new-more")
        .on_press(|app: &mut AppState, tx| menus::open_new(app, tx));
    let is_open = app
        .ui()
        .boards
        .captain_panels
        .get(&board.id)
        .is_some_and(|p| p.open);
    let captain = Button::secondary("Captain")
        .leading(&icons::BUBBLE)
        .key("board-captain")
        .selected(is_open)
        .help("Captain: show or hide the chat with the agent that runs this board (⌥⌘M)")
        .on_press(move |app: &mut AppState, tx| {
            panel(app, PanelEdit::Open(!is_open), tx);
        });
    let yard = board.captain.is_some().then(|| {
        Button::secondary("Shipping Yard")
            .key("board-yard")
            .help("Shipping Yard: the captain and the whole crew in the window (⌥⌘Y)")
            .on_press(|app: &mut AppState, tx| panel(app, PanelEdit::ShippingYard(true), tx))
            .build(theme)
    });
    let search = Field::new("Filter", &screen.search)
        .placeholder("Filter")
        .key("board-filter")
        .role(TypeRole::Body)
        .on_edit(edit)
        .on_escape(|app: &mut AppState, tx| {
            board_or_new(app).search = TextEdit::new("");
            tx.focus("board", false);
        });
    Some(
        row()
            .key("board-tools")
            .role("toolbar")
            .label("Board tools")
            .w_full()
            .shrink_by(0.0)
            .center_y()
            .gap(8.0)
            .px(12.0)
            .py(5.0)
            .fill(theme.p.toolbar.color())
            .child(options.build(theme))
            .children(review)
            .children(pulls)
            .child(
                row()
                    .center_y()
                    .gap(2.0)
                    .child(new.build(theme))
                    .child(more.build(theme)),
            )
            .child(captain.build(theme))
            .children(yard)
            .child(el().grow(1.0))
            .child(
                el().w(theme.t.scaled(170.0))
                    .shrink_by(0.0)
                    .child(search.build(theme)),
            ),
    )
}

fn panel(app: &mut AppState, edit: PanelEdit, tx: &mut Tx) {
    if let Some(board) = app.selected {
        app.card = None;
        app.apply(UiCommand::Panel { board, edit }, tx);
    }
}

/// The search. The board's next frame narrows it to what is typed.
fn edit(app: &mut AppState) -> &mut TextEdit {
    &mut board_or_new(app).search
}
