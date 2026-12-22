//! What is asked over the panel: the address of a Studio page to link, and whether a canvas may go.

use clawban_domain::board::canvas::LinkedCanvas;
use clawban_domain::ids::{BoardId, CanvasId};
use clawban_engine::command::CanvasCommand;
use clawban_kit::theme::{Theme, ThemeColor};
use clawban_kit::tokens::{TypeRole, radius};
use clawban_kit::ui::{Button, Field, SheetChrome, icons};
use rune::{El, ScrollSpec, TextEdit, Tx, col, el, row};

use super::state::Sheet;
use crate::shell::state::AppState;
use crate::shell::views;

const WIDTH: f32 = 500.0;
const ASK_WIDTH: f32 = 440.0;

fn close(app: &mut AppState) {
    app.canvases_mut().sheet = None;
}

fn panel(theme: &Theme, role: &'static str, label: String, width: f32) -> El {
    let p = &theme.p;
    col()
        .key("canvas-sheet")
        .role(role)
        .label(label)
        .w_full()
        .max_w(width)
        .radius(radius::LG)
        .fill(p.card.color())
        .border(1.0, p.hairline_strong.color())
        .shadow(12.0, 40.0, ThemeColor::rgba(0.0, 0.0, 0.0, 0.4).color())
        .modal(false, close)
}

/// What lies over the panel, or nothing.
pub fn view(app: &AppState, theme: &Theme) -> Option<El> {
    let own = app.canvases()?;
    let panel = match own.sheet.as_ref()? {
        Sheet::Link(board) => link(app, theme, *board, (&own.address, &own.title))?,
        Sheet::Delete { board, canvas } => delete(app, theme, *board, canvas)?,
    };
    Some(views::over(panel).px(16.0))
}

fn link(
    app: &AppState,
    theme: &Theme,
    id: BoardId,
    (address, title): (&TextEdit, &TextEdit),
) -> Option<El> {
    let view = app.view()?;
    let board = view.board(id)?;
    let p = &theme.p;
    let is_known = LinkedCanvas::parse_id(&address.text).is_some();
    let is_wrong = !address.text.trim().is_empty() && !is_known;
    let where_to = Field::new("Address of the canvas", address)
        .key("canvas-address")
        .placeholder("https://studio.vitalize.build/c/…")
        .role(TypeRole::Mono)
        .invalid(is_wrong)
        .autofocus()
        .on_edit(|app: &mut AppState| &mut app.canvases_mut().address)
        .on_submit(AppState::link_canvas);
    let name = Field::new("Title of the canvas", title)
        .key("canvas-title")
        .placeholder("Title (optional)")
        .on_edit(|app: &mut AppState| &mut app.canvases_mut().title)
        .on_submit(AppState::link_canvas);
    let wrong = is_wrong.then(|| {
        theme
            .text(
                "That isn't a Studio canvas link or id.",
                TypeRole::Meta,
                p.red_text,
            )
            .role("alert")
    });
    let linked = (!board.linked_canvases.is_empty()).then(|| {
        let rows = board.linked_canvases.iter();
        col()
            .role("group")
            .label("Linked")
            .w_full()
            .gap(6.0)
            .child(theme.text("Linked", TypeRole::Meta, p.text_faint))
            .children(rows.map(|page| linked_row(theme, id, page)))
    });
    let body = col()
        .key("canvas-link")
        .w_full()
        .max_h(theme.t.scaled(260.0))
        .scroll(ScrollSpec::default())
        .padding(16.0)
        .gap(10.0)
        .child(where_to.build(theme))
        .child(name.build(theme))
        .children(wrong)
        .children(linked);
    let yes = Button::primary("Link")
        .key("canvas-link-yes")
        .disabled(!is_known)
        .on_press(AppState::link_canvas);
    let no = Button::secondary("Close")
        .key("canvas-link-no")
        .on_press(|app: &mut AppState, _: &mut Tx| close(app));
    let sheet = SheetChrome::new("Link Canvas", yes)
        .icon(&icons::STACK)
        .subtitle(
            "Paste a Vitalize canvas to use as this board's status page. It shows in the bar above the columns, and the \
             board's agents can read and update it.",
        )
        .cancel(no)
        .build(theme, body);
    let sheet = sheet.clip_corners([radius::LG - 1.0; 4]);
    Some(panel(theme, "dialog", "Link Canvas".to_owned(), WIDTH).child(sheet))
}

fn linked_row(theme: &Theme, board: BoardId, page: &LinkedCanvas) -> El {
    let p = &theme.p;
    let canvas = page.id.clone();
    let unlink = Button::icon(&icons::MINUS, format!("Unlink {}", page.title))
        .key(format!("unlink-{}", page.id))
        .help("Unlink")
        .on_press(move |app: &mut AppState, tx| {
            let canvas = canvas.clone();
            app.apply(CanvasCommand::Unlink { board, canvas }, tx);
        });
    row()
        .w_full()
        .center_y()
        .gap(8.0)
        .child(
            theme
                .text(&page.title, TypeRole::Body, p.text)
                .truncate()
                .min_w(0.0)
                .shrink(),
        )
        .child(
            theme
                .text(page.id.as_str(), TypeRole::Mono, p.text_faint)
                .truncate()
                .min_w(0.0)
                .shrink(),
        )
        .child(el().grow(1.0))
        .child(unlink.build(theme))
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
    let panel = panel(theme, "alertdialog", words, ASK_WIDTH)
        .padding(16.0)
        .gap(10.0)
        .child(heading)
        .child(theme.text(about, TypeRole::Body, p.text).wrap())
        .child(buttons);
    Some(panel)
}

impl AppState {
    fn link_canvas(&mut self, tx: &mut Tx) {
        let own = self.canvases_mut();
        let Some(Sheet::Link(board)) = own.sheet else {
            return;
        };
        let Some(canvas) = LinkedCanvas::parse_id(&own.address.text) else {
            return;
        };
        let command = CanvasCommand::Link {
            board,
            canvas,
            title: Some(own.title.text.clone()),
        };
        if self.apply(command, tx).is_some() {
            close(self);
        }
    }

    fn delete_canvas(&mut self, tx: &mut Tx) {
        let sheet = self.canvases_mut().sheet.take();
        if let Some(Sheet::Delete { board, canvas }) = sheet {
            self.apply(CanvasCommand::Delete { board, canvas }, tx);
        }
    }
}
