//! What the board puts in the window's toolbar: its menu, its pull requests, a new session, the captain and the search.

use clawban_domain::board::Board;
use clawban_domain::pr::list::PrFilter;
use clawban_engine::command::{BoardCommand, PanelEdit, ReviewEdit, UiCommand};
use clawban_integrations::t3::transcript::RunState;
use clawban_kit::theme::Theme;
use clawban_kit::tokens::TypeRole;
use clawban_kit::ui::icons;
use clawban_kit::ui::{Button, Field, segmented};
use rune::{El, Icon, TextEdit, el, row};

use super::state::{Popover, board_or_new};
use super::{menus, prs};
use crate::screens::yard;
use crate::shell::command::Command;
use crate::shell::state::AppState;

/// Narrower than this, the buttons with an icon lose their words.
const ROOMY: f32 = 780.0;

pub fn view(app: &AppState, theme: &Theme, width: f32) -> Vec<El> {
    let is_roomy = width >= theme.t.scaled(ROOMY);
    let view = app.view();
    let found = view
        .as_ref()
        .and_then(|view| Some((view, app.board(view)?, app.board_screen()?)));
    let Some((view, board, screen)) = found else {
        return Vec::new();
    };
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
        let (open, failing, help) = prs::button_words(&prs::items(app, view, board.id));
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
    let new = labelled(is_roomy, &icons::PLUS, "New Session")
        .key("board-new")
        .help("New session: start a coding agent on its own card (⌘N)")
        .on_press(|app: &mut AppState, tx| app.run(Command::NewTask, tx));
    let more = Button::icon(&icons::CHEVRON_DOWN, "More ways to add a card")
        .key("board-new-more")
        .on_press(|app: &mut AppState, tx| menus::open_new(app, tx));
    let search = Field::new("Filter", &screen.search)
        .placeholder("Filter")
        .key("board-filter")
        .role(TypeRole::Body)
        .on_edit(edit)
        .on_escape(|app: &mut AppState, tx| {
            board_or_new(app).search = TextEdit::new("");
            tx.focus("board", false);
        });
    let new = row()
        .center_y()
        .gap(2.0)
        .child(new.build(theme))
        .child(more.build(theme));
    let search = el()
        .w(theme.t.scaled(170.0))
        .shrink_by(1.0)
        .min_w(theme.t.scaled(90.0))
        .child(search.build(theme));
    let items = [options.build(theme)]
        .into_iter()
        .chain(review)
        .chain(pulls);
    let items = items.chain([new, captain(app, theme, board, is_roomy)]);
    let items = items.chain(yard::toolbar_button(app, theme));
    items.chain([search]).collect()
}

fn labelled(is_roomy: bool, icon: &'static Icon, label: &str) -> Button {
    if is_roomy {
        Button::secondary(label).leading(icon)
    } else {
        Button::icon(icon, label)
    }
}

/// Shows or hides the captain's chat, and says how the captain is as far as its chat was read.
fn captain(app: &AppState, theme: &Theme, board: &Board, is_roomy: bool) -> El {
    let panels = &app.ui().boards.captain_panels;
    let is_open = panels.get(&board.id).is_some_and(|panel| panel.open);
    let thread = board
        .captain
        .as_ref()
        .map(|captain| &captain.thread.thread_id);
    let chat = thread
        .zip(app.chats())
        .and_then(|(id, chats)| chats.get(id));
    let run = chat.map(|chat| &chat.facts.run);
    let (needs_user, works) = (
        matches!(run, Some(RunState::WaitingForInput)),
        matches!(run, Some(RunState::Running)),
    );
    let (label, name) = match (needs_user, works) {
        (true, _) => ("Captain needs you", "Captain, needs you"),
        (_, true) => ("Captain", "Captain, working"),
        _ => ("Captain", "Captain"),
    };
    let mut button = labelled(is_roomy, &icons::SAILBOAT, label)
        .key("board-captain")
        .selected(is_open)
        .help("Captain: show or hide the chat with the agent that runs this board (⌥⌘M)")
        .on_press(move |app: &mut AppState, tx| {
            if let Some(board) = app.selected {
                app.card = None;
                let edit = PanelEdit::Open(!is_open);
                app.apply(UiCommand::Panel { board, edit }, tx);
            }
        });
    // On the filled button amber can't be read.
    if needs_user && !is_open {
        button = button.tint(theme.p.amber_text);
    }
    button.build(theme).label(name)
}

/// The search. The board's next frame narrows it to what is typed.
fn edit(app: &mut AppState) -> &mut TextEdit {
    &mut board_or_new(app).search
}
