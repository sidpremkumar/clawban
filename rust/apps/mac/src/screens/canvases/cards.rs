//! Pages in a card: a canvas under the message that drew it, a page an agent drew in the chat, and an inbox item's.

use std::path::Path;
use std::sync::Arc;

use clawban_domain::board::canvas::Canvas;
use clawban_domain::chat::transcript::Page;
use clawban_domain::ids::{BoardId, CanvasId, ThreadId, TranscriptItemId};
use clawban_domain::inbox::InboxItem;
use clawban_engine::command::{PanelEdit, UiCommand};
use clawban_engine::query::Loadable;
use clawban_integrations::t3::transcript::stored_page;
use clawban_kit::theme::Theme;
use clawban_kit::tokens::{SEMIBOLD, TypeRole, radius};
use clawban_kit::ui::icons::{self, glyph};
use clawban_kit::ui::{Button, LoadingState, rule};
use clawban_store::settings::ui_state::PanelTab;
use rune::{El, Icon, Tx, col, el, row};

use super::page;
use super::state::{Doc, Place, What};
use crate::screens::captain::subject;
use crate::screens::missions::workbench;
use crate::shell::state::AppState;
use crate::shell::views::ring;

/// A canvas in a chat, as it is and made taller. It scrolls inside.
const CANVAS: (f32, f32) = (340.0, 640.0);
/// A page in a chat shows whole up to this.
const PAGE: f32 = 420.0;
/// And an inbox item's.
const ITEM: f32 = 340.0;
/// No page gets taller, whatever it says it is.
const TALLEST: f32 = 6000.0;

/// How tall a page is that says it is `natural` high, and whether there is more of it to show.
fn cut(natural: f32, least: f32, cap: f32, is_tall: bool) -> (f32, bool) {
    let natural = natural.clamp(least, TALLEST);
    let height = if is_tall { natural } else { natural.min(cap) };
    (height, natural > cap)
}

fn is_tall(app: &AppState, place: &Place) -> bool {
    app.canvases().is_some_and(|own| own.tall.contains(place))
}

fn flip(place: &Place) -> impl Fn(&mut AppState, &mut Tx) + 'static {
    let place = place.clone();
    move |app, _| {
        let tall = &mut app.canvases_mut().tall;
        if !tall.remove(&place) {
            tall.insert(place.clone());
        }
    }
}

fn card(theme: &Theme) -> El {
    let p = &theme.p;
    col()
        .w_full()
        .radius(radius::LG)
        .fill(p.column.color())
        .border(1.0, p.hairline_strong.color())
        .clip_corners([radius::LG - 1.0; 4])
}

/// The line over a page: what it is, and what can be done with it.
fn heading(theme: &Theme, icon: &'static Icon, title: &str, acts: Vec<El>) -> El {
    let p = &theme.p;
    let style = theme.t.font_weight(TypeRole::Meta, SEMIBOLD);
    row()
        .w_full()
        .center_y()
        .gap(6.0)
        .px(10.0)
        .py(6.0)
        .child(glyph(theme, icon, TypeRole::Micro, p.indigo))
        .child(
            theme
                .styled(title, style, p.text)
                .truncate()
                .min_w(0.0)
                .shrink(),
        )
        .child(el().grow(1.0))
        .children(acts)
}

fn taller(place: &Place, key: &str, is_tall: bool, more: &str) -> Button {
    let (icon, words) = if is_tall {
        (&icons::CHEVRON_UP, "Shrink")
    } else {
        (&icons::CHEVRON_DOWN, more)
    };
    Button::icon(icon, words)
        .key(format!("taller-{key}"))
        .on_press(flip(place))
}

/// The canvas a tool call drew. It is the live page, not a picture of it.
pub fn canvas(
    app: &AppState,
    theme: &Theme,
    board: BoardId,
    (thread, item): (&ThreadId, &TranscriptItemId),
    id: &CanvasId,
) -> El {
    let view = app.view();
    let board_on_show = view.as_ref().and_then(|view| view.board(board));
    let canvas = board_on_show.and_then(|b| b.canvases.iter().find(|c| c.id == *id));
    let Some(canvas) = canvas else {
        return deleted(theme);
    };
    let in_workbench = view.as_ref().zip(board_on_show).and_then(|(view, on)| {
        let mission = subject::mission(view, on, &subject::panel(app, board))?;
        workbench::is_on_show(app, mission.id).then_some(mission)
    });
    if let Some(mission) = in_workbench {
        let is_beside = mission.canvas_id.as_ref() == Some(id);
        return pill(theme, board, item, canvas, is_beside);
    }
    let place = Place::Chat(thread.clone(), item.clone());
    let is_tall = is_tall(app, &place);
    let height = if is_tall { CANVAS.1 } else { CANVAS.0 };
    let open = Button::secondary("Open")
        .key(format!("open-canvas-{item}"))
        .help("Open in the Canvas tab")
        .on_press(open(board, id));
    let taller = taller(&place, item.as_str(), is_tall, "Taller");
    let acts = vec![taller.build(theme), open.build(theme)];
    card(theme)
        .key(format!("canvas-card-{item}"))
        .role("group")
        .label(format!("Canvas: {}", canvas.title))
        .child(heading(theme, &icons::STACK, &canvas.title, acts))
        .child(rule(theme))
        .child(
            el().w_full()
                .h(height)
                .child(page::canvas(app, theme, &place, board, canvas)),
        )
}

/// Opens the canvas in the panel beside the board, also from the Shipping Yard.
fn open(board: BoardId, id: &CanvasId) -> impl Fn(&mut AppState, &mut Tx) + 'static {
    let id = id.clone();
    move |app, tx| {
        for edit in [
            PanelEdit::Canvas(Some(id.clone())),
            PanelEdit::ShippingYard(false),
            PanelEdit::OpenOn(PanelTab::Canvas),
        ] {
            app.apply(UiCommand::Panel { board, edit }, tx);
        }
    }
}

/// One line for a canvas in the workbench, where the mission's own is on show beside the chat already.
fn pill(
    theme: &Theme,
    board: BoardId,
    item: &TranscriptItemId,
    canvas: &Canvas,
    is_beside: bool,
) -> El {
    let p = &theme.p;
    let words = format!("Updated blueprint: {}", canvas.title);
    let face = row()
        .key(format!("canvas-pill-{item}"))
        .label(format!("{words}, version {}", canvas.version))
        .w_full()
        .center_y()
        .gap(6.0)
        .px(9.0)
        .py(5.0)
        .radius(radius::MD)
        .fill(p.card.color())
        .border(1.0, p.hairline.color())
        .child(glyph(theme, &icons::STACK, TypeRole::Micro, p.indigo))
        .child(
            theme
                .text(words, TypeRole::Meta, p.text_dim)
                .truncate()
                .min_w(0.0)
                .shrink(),
        )
        .child(theme.text(format!("v{}", canvas.version), TypeRole::Mono, p.text_faint))
        .child(el().grow(1.0));
    if is_beside {
        return face.role("note");
    }
    let style = theme.t.font_weight(TypeRole::Meta, SEMIBOLD);
    ring(theme, face)
        .role("button")
        .help("Open in the Canvas tab")
        .child(theme.styled("View", style, p.accent))
        .focusable(true)
        .press_on_return()
        .on_press(open(board, &canvas.id))
}

/// Where a canvas was drawn that is gone since.
fn deleted(theme: &Theme) -> El {
    let p = &theme.p;
    row()
        .role("note")
        .w_full()
        .center_y()
        .gap(6.0)
        .px(9.0)
        .py(5.0)
        .radius(radius::MD)
        .border(1.0, p.hairline.color())
        .help("A mate tidied this canvas away; the board's current canvases are in the Canvas tab.")
        .child(glyph(theme, &icons::STACK, TypeRole::Micro, p.text_faint))
        .child(theme.text("Canvas deleted since", TypeRole::Meta, p.text_faint))
}

/// A page an agent drew in the chat.
pub fn page(
    app: &AppState,
    theme: &Theme,
    (thread, item): (&ThreadId, &TranscriptItemId),
    page: &Page,
) -> El {
    let p = &theme.p;
    let place = Place::Chat(thread.clone(), item.clone());
    let own = app.canvases();
    let measured = own.and_then(|own| own.heights.get(&place)).copied();
    #[expect(
        clippy::cast_precision_loss,
        reason = "a page is thousands of points at most"
    )]
    let natural = measured.unwrap_or(page.height as f32);
    let is_tall = is_tall(app, &place);
    let (height, has_more) = cut(natural, 120.0, PAGE, is_tall);
    let head = (!page.title.is_empty() || has_more).then(|| {
        let more = has_more.then(|| taller(&place, item.as_str(), is_tall, "Show all"));
        let acts = more.map(|more| more.build(theme)).into_iter().collect();
        let title = heading(theme, &icons::DOCUMENT, &page.title, acts);
        col().w_full().child(title).child(rule(theme))
    });
    let id = page.attachment_id.clone();
    let file = (thread.clone(), id.clone());
    let read = own.and_then(|own| own.pages.get(&file));
    let reader = el()
        .key(format!("reads-page-{id}"))
        .a11y_hidden()
        .on_mount(move |app: &mut AppState, tx| app.read_page(&file, tx));
    let body = match read {
        Some(Loadable::Ready(html)) => {
            let label = match page.title.as_str() {
                "" => "Page".to_owned(),
                title => format!("Page: {title}"),
            };
            let doc = Doc {
                what: What::Page(page.title.clone()),
                html: Arc::clone(html),
            };
            el().w_full()
                .h(height)
                .child(page::host(app, theme, &place, doc, label))
        }
        Some(Loadable::Failed(why)) => {
            el().role("note")
                .padding(12.0)
                .child(theme.text(why, TypeRole::Meta, p.text_dim))
        }
        Some(Loadable::Loading) | None => el()
            .w_full()
            .h(height)
            .child(LoadingState::Spinner("Loading page…".to_owned()).build(theme)),
    };
    card(theme)
        .key(format!("page-card-{item}"))
        .child(reader)
        .children(head)
        .child(body)
}

/// The page the minion drew for an inbox item. `place` tells the inbox from the Bridge, which can lie over it.
pub fn item(app: &AppState, theme: &Theme, place: Place, item: &InboxItem) -> Option<El> {
    let html = item.html.as_ref().filter(|html| !html.is_empty())?;
    let p = &theme.p;
    let measured = app.canvases().and_then(|own| own.heights.get(&place));
    let is_tall = is_tall(app, &place);
    let (height, has_more) = cut(measured.copied().unwrap_or(120.0), 60.0, ITEM, is_tall);
    let doc = Doc {
        what: What::Item,
        html: html.as_str().into(),
    };
    let label = format!("Page: {}", item.display_summary());
    let words = if is_tall { "Show less" } else { "Show all" };
    let more = has_more.then(|| {
        ring(theme, row())
            .key(format!("page-more-{}", item.id))
            .role("button")
            .label(words)
            .w_full()
            .justify_center()
            .py(4.0)
            .child(theme.text(words, TypeRole::Micro, p.text_dim))
            .focusable(true)
            .press_on_return()
            .on_press(flip(&place))
    });
    let card = card(theme)
        .border(1.0, p.hairline.color())
        .child(
            el().w_full()
                .h(height)
                .child(page::host(app, theme, &place, doc, label)),
        )
        .children(more);
    Some(card)
}

/// What stands where a page's file is gone.
const GONE: &str = "This page is no longer available.";

/// The page T3 keeps under `id` in `folder`.
fn read(folder: &Path, id: &str) -> Option<String> {
    std::fs::read_to_string(stored_page(folder, id)?).ok()
}

impl AppState {
    /// Reads a page an agent drew. One that wasn't there is looked for again each time it comes on show.
    fn read_page(&mut self, file: &(ThreadId, String), tx: &mut Tx) {
        let pages = &mut self.canvases_mut().pages;
        if matches!(
            pages.get(file),
            Some(Loadable::Ready(_) | Loadable::Loading)
        ) {
            return;
        }
        pages.insert(file.clone(), Loadable::Loading);
        let lookups = self.engine().map(|e| Arc::clone(&e.ports().lookups));
        let file = file.clone();
        let asked = file.1.clone();
        self.in_background(
            move || read(&lookups?.t3_transcripts()?.attachments, &asked),
            move |app, html, _| {
                let page = html.map_or_else(
                    || Loadable::Failed(GONE.to_owned()),
                    |html| Loadable::Ready(html.into()),
                );
                // Its chat may have been let go of meanwhile.
                if let Some(read) = app.canvases_mut().pages.get_mut(&file) {
                    *read = page;
                }
            },
            tx,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_is_cut_until_it_is_shown_whole_and_never_endless() {
        assert_eq!(cut(300.0, 120.0, PAGE, false), (300.0, false));
        assert_eq!(cut(900.0, 120.0, PAGE, false), (PAGE, true));
        assert_eq!(cut(900.0, 120.0, PAGE, true), (900.0, true));
        assert_eq!(cut(1e9, 120.0, PAGE, true), (TALLEST, true));
        assert_eq!(cut(3.0, 60.0, ITEM, false), (60.0, false));
    }

    #[test]
    fn a_page_is_read_from_its_folder_and_nowhere_else() {
        let folder = tempfile::tempdir().unwrap();
        let kept = folder.path().join("kept");
        std::fs::create_dir(&kept).unwrap();
        let path = stored_page(&kept, "page-1").unwrap();
        std::fs::write(path, "<p>Hi</p>").unwrap();
        std::fs::write(folder.path().join("page-2.html"), "secret").unwrap();
        assert_eq!(read(&kept, "page-1").as_deref(), Some("<p>Hi</p>"));
        assert_eq!(read(&kept, "page-3"), None);
        assert_eq!(read(&kept, "../page-2"), None);
    }
}
