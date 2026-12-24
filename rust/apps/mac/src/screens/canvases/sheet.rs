//! What is asked over the panel: whether a canvas may go.

use clawban_domain::ids::{BoardId, CanvasId};
use clawban_engine::command::CanvasCommand;
use clawban_kit::theme::{Theme, ThemeColor};
use clawban_kit::tokens::{TypeRole, radius};
use clawban_kit::ui::Button;
use rune::{El, Tx, col, el, row};

use crate::shell::state::AppState;
use crate::shell::views;

const WIDTH: f32 = 440.0;

fn close(app: &mut AppState) {
    app.canvases_mut().deleting = None;
}

/// Whether there is something to lie over the panel.
pub fn is_open(app: &AppState) -> bool {
    let deleting = app.canvases().and_then(|own| own.deleting.as_ref());
    deleting
        .zip(app.view())
        .is_some_and(|((board, canvas), view)| {
            let board = view.board(*board);
            board.is_some_and(|board| board.canvases.iter().any(|each| each.id == *canvas))
        })
}

/// What lies over the panel, or nothing.
pub fn view(app: &AppState, theme: &Theme) -> Option<El> {
    let (board, canvas) = app.canvases()?.deleting.as_ref()?;
    let panel = delete(app, theme, *board, canvas)?;
    Some(views::over(panel).px(16.0))
}

fn delete(app: &AppState, theme: &Theme, id: BoardId, canvas: &CanvasId) -> Option<El> {
    let view = app.view()?;
    let mut canvases = view.board(id)?.canvases.iter();
    let canvas = canvases.find(|each| each.id == *canvas)?;
    let p = &theme.p;
    let words = format!("Delete \"{}\"?", canvas.title);
    let yes = Button::primary("Delete canvas")
        .tint(p.red)
        .key("canvas-delete-yes")
        .on_press(AppState::delete_canvas);
    let no = Button::secondary("Keep canvas")
        .key("canvas-delete-no")
        .on_press(|app: &mut AppState, _: &mut Tx| close(app));
    let heading = theme
        .text(&words, TypeRole::Title, p.text)
        .role("heading")
        .wrap();
    let about =
        "The page and its versions go away for good. The board's cards and chats stay as they are.";
    let buttons = row()
        .w_full()
        .pt(6.0)
        .gap(8.0)
        .child(el().grow(1.0))
        .child(no.build(theme))
        .child(yes.build(theme));
    let panel = col()
        .key("canvas-sheet")
        .role("alertdialog")
        .label(words)
        .w_full()
        .max_w(WIDTH)
        .radius(radius::LG)
        .fill(p.card.color())
        .border(1.0, p.hairline_strong.color())
        .shadow(12.0, 40.0, ThemeColor::rgba(0.0, 0.0, 0.0, 0.4).color())
        .modal(false, close)
        .padding(16.0)
        .gap(10.0)
        .child(heading)
        .child(theme.text(about, TypeRole::Body, p.text).wrap())
        .child(buttons);
    Some(panel)
}

impl AppState {
    pub fn delete_canvas(&mut self, tx: &mut Tx) {
        if let Some((board, canvas)) = self.canvases_mut().deleting.take() {
            self.apply_in_background(CanvasCommand::Delete { board, canvas }, tx);
        }
    }
}
