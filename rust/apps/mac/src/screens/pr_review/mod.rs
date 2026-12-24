//! PR review: the queue on the left, the pull request in the middle, and the chat about it on the right.

mod act;
mod bar;
mod board_form;
mod chat;
mod chat_view;
mod conversation;
pub mod demo;
mod detail;
mod diff;
mod files;
pub mod github;
#[cfg(test)]
mod goldens;
mod listing;
mod parts;
mod queue;
mod reviewers;
mod rules;
mod scenes;
mod sheets;
mod state;
#[cfg(test)]
mod tests;
mod threads;
mod words;

use clawban_domain::pr::ids::PrId;
use clawban_engine::command::UiCommand;
use clawban_engine::events::Change;
use clawban_kit::theme::Theme;
use clawban_kit::ui::{Button, EmptyState, ErrorState, LoadingState, icons};
use rune::{Cursor, Cx, Drag, El, Mods, Tx, col, el, row};

use super::Screen;
use super::prs::advice;
use crate::shell::route::Route;
use crate::shell::state::AppState;
use parts::Page;
use sheets::Sheet;
use state::{Reviews, Shown};

const ROOT: &str = "review-screen";

/// Held while pressing something, to name it in the chat.
const COMMAND: Mods = Mods::CMD;

/// The chat's width until it is dragged, and how narrow it and the pull request get.
const CHAT: f32 = 400.0;
const CHAT_LEAST: f32 = 320.0;
const PULL_LEAST: f32 = 360.0;

pub const SCREEN: Screen = Screen {
    init: |states| states.insert(Reviews::default()),
    on_change: |app, change, tx| match change {
        Change::BoardChanged(_) => {
            // It may have stopped being for reviews.
            app.forget_review_boards();
            app.reviews_changed(tx);
        }
        Change::BoardsChanged => app.forget_review_boards(),
        _ => {}
    },
    poll: AppState::poll_reviews,
    has_draft: |app| {
        let kept = app.reviews().zip(app.view());
        kept.is_some_and(|(reviews, view)| reviews.has_draft(&view))
    },
    has_modal: |app| {
        let sheets = app.reviews().map(|reviews| &reviews.sheets);
        sheets.is_some_and(|sheets| sheets.contains_key(&app.selected))
    },
    scenes: scenes::ALL,
    ..Screen::new(Route::PrReview, ("pr_review", "PR review"), view)
};

fn view(app: &AppState, cx: &mut Cx<AppState>) -> El {
    let theme = app.theme();
    let root = row()
        .key(ROOT)
        .w_full()
        .h_full()
        .fill(theme.p.canvas.color());
    let Some(shown) = app.review_board() else {
        return root;
    };
    // Another board has its own queue, so the screen opens again for it.
    let opens = el()
        .key(format!("review-opens-{}", shown.board))
        .absolute(0.0, 0.0)
        .on_mount(|app: &mut AppState, tx: &mut Tx| {
            app.open_reviews(tx);
            // Its own sheet can still be open from before.
            let sheet = app.reviews().and_then(|r| r.sheets.get(&app.selected));
            app.start_at(sheet.map_or(queue::LIST, sheets::Sheet::field), tx);
        });
    let pr = app.review_pull(&shown);
    let room = cx
        .layout_size(ROOT)
        .map_or_else(|| cx.window_width(), |[width, _]| width);
    let has_chat =
        !shown.config.chat_hidden && (pr.is_some() || rules::shown_buddy(&shown.config).is_some());
    let chat = has_chat.then(|| app.review_chat_width(room));
    let left = room - queue::WIDTH - 1.0 - chat.unwrap_or(0.0);
    let middle = match &pr {
        Some(pr) => pull(app, &theme, &shown, pr, left.max(PULL_LEAST)),
        None => nothing(app, &theme, &shown),
    };
    root.child(opens)
        .child(queue::view(app, &theme, &shown, pr.as_ref()))
        .child(el().w(1.0).h_full().fill(theme.p.hairline.color()))
        .child(el().grow(1.0).min_w(0.0).h_full().child(middle))
        .children(chat.map(|_| edge(&theme, room)))
        .children(chat.map(|width| chat_view::view(app, cx, &theme, &shown, pr.as_ref(), width)))
        .children(sheets::view(app, &theme, &shown, cx.window_height()))
}

fn pull(app: &AppState, theme: &Theme, shown: &Shown, pr: &PrId, width: f32) -> El {
    // Each has its own scroll position: another one opens at its top.
    let out = col()
        .key(format!("review-pull-{pr}"))
        .role("region")
        .label(format!("Pull request {pr}"))
        .w_full()
        .h_full();
    let Some(pull) = app.pull(pr) else {
        return out.child(detail::loading(theme));
    };
    let Some(read) = &pull.detail else {
        return match &pull.error {
            Some(why) if !pull.is_reading => out.center().child(detail::failed(app, theme, why)),
            _ => out.child(detail::loading(theme)),
        };
    };
    let page = Page {
        app,
        theme,
        shown,
        pr,
        pull,
        detail: read,
        now: app.now(),
        width,
    };
    out.child(detail::view(&page))
}

/// The queue has nothing, or wasn't read yet.
fn nothing(app: &AppState, theme: &Theme, shown: &Shown) -> El {
    let queue = app
        .reviews()
        .and_then(|reviews| reviews.queues.get(&shown.board));
    let out = el().w_full().h_full().center();
    if queue.is_none_or(|queue| !queue.is_read) {
        let words = "Reading your pull requests…".to_owned();
        return out.child(LoadingState::Spinner(words).build(theme));
    }
    if let Some(why) = queue.and_then(|queue| queue.error.as_ref()) {
        let again = Button::secondary("Try Again")
            .key("review-queue-retry")
            .on_press(|app: &mut AppState, tx| app.read_queue(true, tx));
        let failed = ErrorState::new("Couldn't read your pull requests")
            .reason(advice(app, why))
            .retry(again);
        return out.child(failed.build(theme));
    }
    let add = Button::primary("Add a PR…")
        .key("review-empty-add")
        .on_press(|app: &mut AppState, tx| app.open_review_sheet(Sheet::add(), tx));
    let search = Button::secondary("Search Settings…")
        .key("review-empty-settings")
        .on_press(AppState::open_review_settings);
    let empty = EmptyState::new(&icons::PULL_REQUEST, "No pull requests to review")
        .body("Add one by its link, or change what this board searches for.")
        .build(theme);
    let buttons = row()
        .gap(8.0)
        .child(add.build(theme))
        .child(search.build(theme));
    out.child(col().items_center().gap(12.0).child(empty).child(buttons))
}

/// The chat's left edge, which can be dragged. Two presses put it back.
fn edge(theme: &Theme, room: f32) -> El {
    el().key("review-chat-edge")
        .w(5.0)
        .shrink_by(0.0)
        .h_full()
        .cursor(Cursor::ResizeColumn)
        .a11y_hidden()
        .on_drag(move |app: &mut AppState, drag: &mut Drag, tx| {
            app.drag_review_chat(drag, room, tx);
        })
        .on_double_press(|app: &mut AppState, tx: &mut Tx| {
            app.apply(UiCommand::ReviewChatWidth(f64::from(CHAT)), tx);
        })
        .child(
            el().absolute(0.0, 0.0)
                .w(1.0)
                .h_full()
                .fill(theme.p.hairline.color()),
        )
}

fn chat_width(wanted: f32, room: f32) -> f32 {
    let most = (room - queue::WIDTH - PULL_LEAST).max(CHAT_LEAST);
    wanted.clamp(CHAT_LEAST, most)
}

impl AppState {
    fn review_chat_width(&self, room: f32) -> f32 {
        let dragged = self.reviews().and_then(|reviews| reviews.dragging);
        let saved = self
            .ui()
            .panels
            .review_chat
            .map(crate::shell::views::points);
        chat_width(dragged.or(saved).unwrap_or(CHAT), room)
    }

    fn drag_review_chat(&mut self, drag: &mut Drag, room: f32, tx: &mut Tx) {
        if drag.phase == rune::Phase::Down {
            drag.data = self.review_chat_width(room);
        }
        let width = chat_width(drag.data - drag.dx, room);
        if drag.phase == rune::Phase::Up {
            let was_dragged = self.reviews_mut().dragging.take().is_some();
            if was_dragged && !drag.escaped {
                self.apply(UiCommand::ReviewChatWidth(f64::from(width)), tx);
            }
        } else if drag.dx != 0.0 {
            self.reviews_mut().dragging = Some(width);
        }
    }
}
