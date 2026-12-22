//! A page in the window: its web view, what the app tells it, and what it may ask the app.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

use clawban_domain::board::canvas::Canvas;
use clawban_domain::board::canvas_data::CanvasBoardData;
use clawban_domain::board::link::DeepLink;
use clawban_domain::ids::BoardId;
use clawban_domain::time::Timestamp;
use clawban_engine::events::Change;
use clawban_engine::query::Loadable;
use clawban_integrations::linear::dates::Day;
use clawban_kit::effects::spinner;
use clawban_kit::theme::Theme;
use clawban_kit::ui::{Button, ErrorState, LoadingState, icons};
use clawban_kit::webview::{
    Asked, PageEvent, PageMessage, Pick, WebView, Wheel, canvas_html, picker,
};
use rune::{El, Tx, el};

use super::state::{Canvases, Doc, Open, Place, Status, What};
use super::{query, render};
use crate::shell::state::AppState;

/// Runs every live query of the page again.
const REFRESH: &str = "window.__clawbanRefresh && window.__clawbanRefresh()";

/// A canvas, however far it is with loading.
pub fn canvas(app: &AppState, theme: &Theme, place: &Place, board: BoardId, canvas: &Canvas) -> El {
    let page = app
        .engine()
        .map(|engine| engine.canvas_page(board, &canvas.id));
    match page.unwrap_or(Loadable::Loading) {
        Loadable::Loading => LoadingState::Spinner("Loading canvas…".to_owned()).build(theme),
        Loadable::Failed(why) => {
            let id = canvas.id.clone();
            failed(theme, &why, move |app, _| {
                if let Some(engine) = app.engine() {
                    engine.retry_canvas_page(&id);
                }
            })
        }
        Loadable::Ready(html) => {
            let what = What::canvas(board, canvas);
            let label = format!("Canvas: {}", canvas.title);
            host(app, theme, place, Doc { what, html }, label)
        }
    }
}

fn failed(theme: &Theme, why: &str, again: impl Fn(&mut AppState, &mut Tx) + 'static) -> El {
    let retry = Button::secondary("Try Again")
        .key("canvas-retry")
        .on_press(again);
    ErrorState::new("Couldn't load this canvas")
        .reason(why)
        .retry(retry)
        .build(theme)
}

/// Runs the page's queries again. A line goes round while they are out.
pub fn refresh(app: &AppState, theme: &Theme, canvas: &Canvas) -> El {
    let p = &theme.p;
    let is_out = app.canvases().is_some_and(|own| own.is_asking(&Place::Tab));
    let help = if is_out {
        "Loading Grafana data…"
    } else {
        "Refresh the Grafana data on this canvas"
    };
    let face = if is_out {
        let size = theme.t.scaled(11.0);
        el().padding(6.0)
            .role("status")
            .label(help)
            .help(help)
            .child(spinner(p.text_dim.color(), size, 1.5))
    } else {
        let id = canvas.id.clone();
        Button::icon(&icons::ARROW_CLOCKWISE, help)
            .key("canvas-refresh")
            .help(help)
            .on_press(move |app: &mut AppState, _| {
                let own = app.canvases_mut();
                own.forget_answers(&id);
                if let Some(web) = own.open.get(&Place::Tab).and_then(|open| open.web.as_ref()) {
                    web.evaluate(REFRESH);
                }
            })
            .build(theme)
    };
    el().radius(theme.t.scaled(14.0))
        .fill(p.card_hover.color())
        .border(0.75, p.hairline_strong.color())
        .child(face)
        .pin(None, Some(8.0), Some(8.0), None)
}

/// Whether a popover may lie over the page. It is Rune's drawing, and the page under it would still take the clicks and
/// the wheel. A sheet and a menu of the system already keep them from it.
fn is_covered(app: &AppState) -> bool {
    app.missions().is_some_and(|own| own.peek.is_some())
        || app.board_screen().is_some_and(|own| own.popover.is_some())
        || app.sidebar.integrations_open
}

/// Another one is another page to load, rather than the same one drawn again.
fn load_key(app: &AppState, theme: &Theme, place: &Place, doc: &Doc) -> u64 {
    let mut hash = DefaultHasher::new();
    place.hash(&mut hash);
    match &doc.what {
        What::Canvas {
            board, id, version, ..
        } => (board, id, version).hash(&mut hash),
        What::Page(title) => title.hash(&mut hash),
        What::Item => doc.html.hash(&mut hash),
    }
    if !matches!(doc.what, What::Page(_)) {
        (&theme.p.id, theme.p.dark).hash(&mut hash);
    }
    let tries = app.canvases().and_then(|own| own.tries.get(place));
    tries.hash(&mut hash);
    hash.finish()
}

/// The page, as big as what it stands in. This is the only place a web view is put in the window.
pub fn host(app: &AppState, theme: &Theme, place: &Place, doc: Doc, label: String) -> El {
    let key = load_key(app, theme, place, &doc);
    let zoom = theme.t.scaled(1.0);
    let face = el()
        .key(format!("page-{key:x}"))
        .role("region")
        .label(label)
        .w_full()
        .h_full();
    let open = app.canvases().and_then(|own| own.open.get(place));
    let open = open.filter(|open| open.key == key);
    let shown = match open.map(|open| (&open.status, &open.web)) {
        Some((Status::Failed(why), _)) => {
            let at = place.clone();
            let again = move |app: &mut AppState, _: &mut Tx| {
                *app.canvases_mut().tries.entry(at.clone()).or_default() += 1;
            };
            Some(failed(theme, why, again))
        }
        Some((_, web)) => {
            let web = web.as_ref().map(WebView::element_under);
            #[cfg(test)]
            let web =
                web.or_else(|| Some(el().native_view_under(app.canvases()?.stand_in.as_ref()?)));
            web.map(|web| {
                let page = web.w_full().h_full();
                if is_covered(app) { page.inert() } else { page }
            })
        }
        None => None,
    };
    let (at, left) = (place.clone(), place.clone());
    let zoomed = place.clone();
    let zoomer = el()
        .key(format!("zoom-{zoom}"))
        .a11y_hidden()
        .on_mount(move |app: &mut AppState, _| app.zoom_page(&zoomed, zoom));
    face.on_mount(move |app: &mut AppState, _| app.open_page(&at, key, &doc))
        .on_unmount(move |app: &mut AppState, _| app.close_page(&left, key))
        .children(shown)
        .child(zoomer)
}

/// What an untrusted page may open: a web address, or a link of Clawban's own.
fn may_open(link: &str) -> bool {
    let scheme = link.split_once(':').map(|(scheme, _)| scheme);
    let is_web = scheme.is_some_and(|scheme| {
        scheme.eq_ignore_ascii_case("https") || scheme.eq_ignore_ascii_case("http")
    });
    is_web || DeepLink::parse(link).is_some()
}

impl AppState {
    /// Loads a page that came on show, in the web view its place has.
    fn open_page(&mut self, place: &Place, key: u64, doc: &Doc) {
        let (theme, handle) = (self.theme(), self.handle.clone());
        render::note_palette(&theme.p);
        let own = self.canvases_mut();
        own.last_load += 1;
        let load = own.last_load;
        let before = own.open.remove(place).and_then(|open| open.web);
        let mut status = Status::Loading;
        let web = match (handle, before) {
            // Nothing can load a page without a window.
            (None, _) => {
                status = Status::Ready;
                None
            }
            (Some(handle), before) => match before.map_or_else(WebView::new, Ok) {
                Ok(web) => {
                    let at = place.clone();
                    web.on_message(&handle, move |app: &mut Self, event, tx| {
                        app.hear_page(&at, load, event, tx);
                    });
                    load_in(&web, doc, &theme);
                    Some(web)
                }
                Err(why) => {
                    status = Status::Failed(why.to_string());
                    None
                }
            },
        };
        let open = Open {
            key,
            load,
            what: doc.what.clone(),
            web,
            status,
            asking: 0,
            board: None,
            #[cfg(test)]
            answers: Vec::new(),
        };
        self.canvases_mut().open.insert(place.clone(), open);
        self.give_board(place);
    }

    /// The page left the window. Its place may have another by now.
    fn close_page(&mut self, place: &Place, key: u64) {
        let own = self.canvases_mut();
        if own.open.get(place).is_some_and(|open| open.key == key) {
            own.open.remove(place);
        }
    }

    fn zoom_page(&mut self, place: &Place, zoom: f32) {
        let open = self.canvases().and_then(|own| own.open.get(place));
        if let Some(open) = open
            && let Some(web) = &open.web
        {
            web.set_zoom(zoom);
            if open.status == Status::Ready {
                self.measure_page(place);
            }
        }
    }

    /// ⌘ went down or up: with it held, a page outlines the part a click would quote.
    pub fn tell_pages_of_command(&mut self, is_down: bool) {
        let own = self.canvases_mut();
        own.command = is_down;
        for web in own.open.values().filter_map(|open| open.web.as_ref()) {
            web.set_command_key(is_down);
        }
    }

    /// Asks a page in a chat or in the inbox how tall it is, to show it whole.
    fn measure_page(&self, place: &Place) {
        let open = self.canvases().and_then(|own| own.open.get(place));
        let Some((open, handle)) = open.zip(self.handle.clone()) else {
            return;
        };
        let Some(web) = &open.web else { return };
        if matches!(open.what, What::Canvas { .. }) {
            return;
        }
        let (at, load, zoom) = (place.clone(), open.load, self.theme().t.scaled(1.0));
        web.content_height(move |height| {
            handle.update(move |app: &mut Self, _| {
                if app.open_at(&at, load).is_some() {
                    let height = (height * zoom).ceil();
                    app.canvases_mut().heights.insert(at, height);
                }
            });
        });
    }

    /// The page at `place`, if it is still the one of this load.
    fn open_at(&mut self, place: &Place, load: u64) -> Option<&mut Open> {
        let open = self.canvases_mut().open.get_mut(place)?;
        (open.load == load).then_some(open)
    }

    /// Something happened in a page.
    pub(super) fn hear_page(&mut self, place: &Place, load: u64, event: PageEvent, tx: &mut Tx) {
        let is_command_down = self.canvases_mut().command;
        let Some(open) = self.open_at(place, load) else {
            return;
        };
        match event {
            PageEvent::Loaded => {
                open.status = Status::Ready;
                if let Some(web) = &open.web {
                    web.set_command_key(is_command_down);
                }
                self.measure_page(place);
            }
            PageEvent::LoadFailed(why) => open.status = Status::Failed(why),
            PageEvent::Message(PageMessage::Open { link })
            | PageEvent::NavigationRefused {
                url: link,
                clicked: true,
            } => {
                if may_open(&link) {
                    self.open_chat_link(&link, tx);
                }
            }
            PageEvent::Message(PageMessage::Query { id, name, range }) => {
                self.answer_page(place, load, (id, name, range), tx);
            }
            PageEvent::Picked(pick) => self.quote_pick(place, &pick, tx),
            // A page doesn't get to go anywhere by itself, and what isn't a message has no answer.
            PageEvent::NavigationRefused { clicked: false, .. }
            | PageEvent::WindowRefused { .. }
            | PageEvent::MessageRefused(_) => {}
        }
    }

    fn answer_page(
        &mut self,
        place: &Place,
        load: u64,
        (number, name, range): (u32, String, String),
        tx: &mut Tx,
    ) {
        let now = self.now();
        let Some(open) = self.open_at(place, load) else {
            return;
        };
        // Only a canvas was given anything to ask with.
        let What::Canvas {
            id,
            version,
            queries,
            ..
        } = &open.what
        else {
            return;
        };
        let queries = Arc::clone(queries);
        let question = (id.clone(), *version, name.clone(), range.clone());
        if let Some(answer) = self.canvases_mut().answered(&question, now).cloned() {
            self.reply_to_page(place, load, number, &Ok(answer));
            return;
        }
        let Some(lookups) = self.engine().map(|e| Arc::clone(&e.ports().lookups)) else {
            return;
        };
        if let Some(open) = self.open_at(place, load) {
            open.asking += 1;
        }
        let at = place.clone();
        self.in_background(
            move || query::run(&queries, (&name, &range), &*lookups),
            move |app, answer: Asked, _| {
                if let Some(open) = app.open_at(&at, load) {
                    open.asking -= 1;
                }
                if let Ok(answer) = &answer {
                    let now = app.now();
                    let own = app.canvases_mut();
                    own.keep_answer(question, answer.clone(), now);
                }
                app.reply_to_page(&at, load, number, &answer);
            },
            tx,
        );
    }

    fn reply_to_page(&mut self, place: &Place, load: u64, number: u32, answer: &Asked) {
        let Some(open) = self.open_at(place, load) else {
            return;
        };
        if let Some(web) = &open.web {
            web.reply_json(number, answer);
        }
        #[cfg(test)]
        open.answers.push((number, answer.clone()));
    }

    /// The user ⌘-clicked a part of the page: it goes in the message of the chat the page is in, or of the board's.
    fn quote_pick(&mut self, place: &Place, pick: &Pick, tx: &mut Tx) {
        let open = self.canvases().and_then(|own| own.open.get(place));
        let source = match open.map(|open| &open.what) {
            Some(What::Canvas { title, version, .. }) => picker::canvas_source(title, *version),
            Some(What::Page(title)) => picker::page_source(title),
            Some(What::Item) | None => return,
        };
        let quote = picker::quote(pick, &source);
        match place {
            Place::Chat(thread, _) => self.write_quote(thread, &quote, tx),
            _ => self.quote_in_chat(&quote, tx),
        }
    }

    /// The board as a page reads it. The time it says it was made is `now`.
    fn page_board(&self, board: BoardId, now: Timestamp) -> Option<CanvasBoardData> {
        let view = self.view()?;
        let on = view.board(board)?;
        let zone = &*self.engine()?.ports().zone;
        let cards = view.all_cards().on(board);
        let day_of = |at| Day::of(at, zone).to_string();
        Some(CanvasBoardData::new(
            on,
            cards,
            self.known_pulls(),
            day_of,
            now,
        ))
    }

    /// Hands a canvas the live board, if it isn't the one it has.
    fn give_board(&mut self, place: &Place) {
        let open = self.canvases().and_then(|own| own.open.get(place));
        let Some(What::Canvas { board, .. }) = open.map(|open| &open.what) else {
            return;
        };
        let board = *board;
        let same = self.page_board(board, Timestamp::from_unix(0));
        if same.is_none() || open.is_some_and(|open| open.board == same) {
            return;
        }
        let fresh = self.page_board(board, self.now());
        let own: &mut Canvases = self.canvases_mut();
        if let Some(open) = own.open.get_mut(place) {
            open.board = same;
            if let (Some(web), Some(fresh)) = (&open.web, fresh) {
                web.push_board_json(fresh.json());
            }
        }
    }

    /// Hands the canvases on show what changed on their board.
    pub fn canvases_changed(&mut self, change: &Change, _: &mut Tx) {
        render::note_palette(&self.theme().p);
        let is_about_boards = matches!(
            change,
            Change::BoardsChanged
                | Change::BoardChanged(_)
                | Change::CardsChanged(_)
                | Change::CardChanged(_)
                | Change::PullsChanged(_)
        );
        if !is_about_boards {
            return;
        }
        let places: Vec<_> = self.canvases_mut().open.keys().cloned().collect();
        for place in places {
            self.give_board(&place);
        }
    }
}

/// Loads the page the way its kind is shown.
fn load_in(web: &WebView, doc: &Doc, theme: &Theme) {
    web.set_zoom(theme.t.scaled(1.0));
    // An agent's own page may count on black text on white.
    web.set_opaque(matches!(doc.what, What::Page(_)));
    match &doc.what {
        What::Canvas { .. } => {
            web.set_wheel(Wheel::AtEnd);
            web.load_canvas(&doc.html, &theme.p);
        }
        // These are as tall as they are or cut off, and never scroll themselves.
        What::Page(_) => {
            web.set_wheel(Wheel::Pass);
            web.pick_with(Some(&theme.p));
            web.load_html(&canvas_html::plain_document(&doc.html), None);
        }
        What::Item => {
            web.set_wheel(Wheel::Pass);
            web.pick_with(None);
            web.load_html(&canvas_html::inbox_document(&doc.html, &theme.p), None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_opens_web_addresses_and_clawbans_own_links_only() {
        for link in [
            "https://example.com/a",
            "HTTP://example.com",
            "clawban://card/5F0C9A2E-11D4-4D2B-9A54-0F4C6A6B7C8D",
        ] {
            assert!(may_open(link), "{link}");
        }
        for link in [
            "file:///etc/passwd",
            "javascript:alert(1)",
            "x-apple.systempreferences:",
            "clawban://nothing",
            "/a/path",
            "",
        ] {
            assert!(!may_open(link), "{link}");
        }
    }
}
