//! Canvases in a Rune window: a `WKWebView` in a [`NativeView`] slot, the `window.clawban` bridge, and pictures of a
//! page drawn off-screen.
//!
//! Canvases are untrusted HTML written by agents. A page gets no network (its policy, in [`canvas_html`]), no storage
//! that outlives it, can't navigate or open a window, only its main frame can talk to the app, and only a real click has
//! a link opened.
//!
//! One of the three modules where `unsafe` is allowed; every block needs a `// SAFETY:` comment. The Objective-C side is
//! in `json`, `page` and `snapshot`; nothing here hands out a pointer or an AppKit type.
#![allow(unsafe_code)]

pub mod canvas_html;
mod click;
mod gate;
mod json;
mod message;
mod page;
pub mod picker;
mod snapshot;
#[cfg(test)]
mod tests;
mod wheel;

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use objc2::MainThreadMarker;
use rune::{AppHandle, El, NativeView, Tx, el};
use serde::Serialize;
use serde::de::DeserializeOwned;

pub use crate::theme::Palette;
use crate::theme::ThemeColor;
pub use message::{MessageError, PageEvent, PageMessage, Pick};
pub use snapshot::{Answers, Asked, Drawing, Picture, SnapshotError, SnapshotSize, draw};
pub use wheel::Wheel;

use page::{Backdrop, Page};

#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum WebViewError {
    #[error("a web view can only be made on the main thread")]
    OffMainThread,
    #[error("the web view has no place in the window")]
    NoSlot,
    #[error("the page's script failed: {0}")]
    Script(String),
    #[error("couldn't read or write JSON: {0}")]
    Json(String),
}

/// A web page in the window. Clones share the page; dropping the last one closes it.
#[derive(Clone)]
pub struct WebView {
    inner: Rc<Inner>,
}

type Handler = Rc<dyn Fn(PageEvent)>;

struct Inner {
    // Dropped before the slot it sits in.
    page: Page,
    slot: NativeView,
    handler: RefCell<Option<Handler>>,
    shown: RefCell<Shown>,
    loaded: Cell<bool>,
}

/// What the page was last given, for the pictures and for a page that is still loading.
#[derive(Default)]
struct Shown {
    document: String,
    background: Option<ThemeColor>,
    /// The live board, as JSON.
    board: Option<String>,
}

impl WebView {
    /// An empty web view. Call it from a handler, such as `El::on_mount`: it needs the main thread.
    pub fn new() -> Result<Self, WebViewError> {
        let main = MainThreadMarker::new().ok_or(WebViewError::OffMainThread)?;
        let slot = NativeView::new();
        let page = Page::new(main, 800.0, 600.0, Backdrop::Clear);
        page.attach(&slot)?;
        let inner = Rc::new(Inner {
            page,
            slot,
            handler: RefCell::default(),
            shown: RefCell::default(),
            loaded: Cell::new(false),
        });
        let weak = Rc::downgrade(&inner);
        inner.page.on_event(move |event| {
            if let Some(inner) = weak.upgrade() {
                inner.receive(event);
            }
        });
        Ok(Self { inner })
    }

    /// The element that shows the page. Give it a size. The page is drawn above everything Rune draws: popovers and
    /// toasts cut holes in it, and it is hidden while a modal is open.
    pub fn element(&self) -> El {
        el().native_view(&self.inner.slot)
    }

    /// Like [`element`](Self::element), with the page beneath Rune's drawing, so everything can cover it.
    pub fn element_under(&self) -> El {
        el().native_view_under(&self.inner.slot)
    }

    /// Sends everything that happens in the page to the app's state. `handler` runs on the UI thread, in the app's own
    /// turn and never inside a WebKit callback.
    pub fn on_message<S: 'static>(
        &self,
        app: &AppHandle<S>,
        handler: impl Fn(&mut S, PageEvent, &mut Tx) + Send + Sync + 'static,
    ) {
        let (app, handler) = (app.clone(), std::sync::Arc::new(handler));
        self.on_event(move |event| {
            let handler = handler.clone();
            app.update(move |state, tx| handler(state, event, tx));
        });
    }

    fn on_event(&self, handler: impl Fn(PageEvent) + 'static) {
        *self.inner.handler.borrow_mut() = Some(Rc::new(handler));
    }

    /// Shows a page as it is given. It is only as locked down as its own policy: for a canvas use
    /// [`load_canvas`](Self::load_canvas), or wrap it with one of the functions in [`canvas_html`].
    pub fn load_html(&self, html: &str, base: Option<&str>) {
        self.inner.loaded.set(false);
        {
            let mut shown = self.inner.shown.borrow_mut();
            shown.document = html.to_owned();
            shown.background = None;
        }
        self.inner.page.load(html, base);
    }

    /// Shows a canvas: locked down, in the theme's colours, with the runtime and ⌘-click.
    pub fn load_canvas(&self, html: &str, palette: &Palette) {
        self.pick_with(Some(palette));
        self.load_html(&canvas_html::document(html, palette), None);
        self.inner.shown.borrow_mut().background = Some(palette.column);
    }

    /// Lets ⌘-click pick a part of the pages loaded from now on, outlined in the palette's accent, or not. A canvas always
    /// has it.
    pub fn pick_with(&self, palette: Option<&Palette>) {
        let script = palette.map(|palette| picker::script(&palette.accent.css()));
        self.inner.page.set_scripts(script.as_deref());
    }

    pub fn set_wheel(&self, wheel: Wheel) {
        self.inner.page.set_wheel(wheel);
    }

    /// Whether the page lies on a browser's white, as one with only its own styles expects, or shows the window where it
    /// paints nothing.
    pub fn set_opaque(&self, opaque: bool) {
        self.inner.page.set_backdrop(if opaque {
            Backdrop::Opaque
        } else {
            Backdrop::Clear
        });
    }

    /// Draws the page this many times its own size.
    pub fn set_zoom(&self, zoom: f32) {
        self.inner.page.set_zoom(f64::from(zoom));
    }

    /// Passes on how tall the page is, in points at a zoom of 1. Ask once it is loaded.
    pub fn content_height(&self, done: impl FnOnce(f32) + 'static) {
        const HEIGHT: &str = "Math.max(document.documentElement.scrollHeight, document.body ? document.body.scrollHeight : 0)";
        self.evaluate_then::<f32>(HEIGHT, |height| {
            if let Ok(height) = height
                && height > 0.0
            {
                done(height);
            }
        });
    }

    /// Hands the page the live board. While it loads the newest board is kept and handed over once it's ready.
    pub fn push_board(&self, board: &impl Serialize) -> Result<(), WebViewError> {
        self.push_board_json(to_json(board)?);
        Ok(())
    }

    /// The same for a board that is JSON already.
    pub fn push_board_json(&self, json: String) {
        self.inner.shown.borrow_mut().board = Some(json);
        if self.inner.loaded.get() {
            self.inner.hand_over_board();
        }
    }

    /// Runs a script in the page. A failure is ignored; use [`evaluate_then`](Self::evaluate_then) to hear about it.
    pub fn evaluate(&self, js: &str) {
        self.inner.page.evaluate(js, |_| {});
    }

    /// Runs a script in the page and passes on what it returned, later, on the main thread.
    pub fn evaluate_then<T: DeserializeOwned + 'static>(
        &self,
        js: &str,
        done: impl FnOnce(Result<T, WebViewError>) + 'static,
    ) {
        self.inner.page.evaluate(js, |value| {
            done(value.and_then(|value| {
                serde_json::from_value(value).map_err(|error| WebViewError::Json(error.to_string()))
            }));
        });
    }

    /// Answers a [`PageMessage::Query`].
    pub fn reply(
        &self,
        id: u32,
        answer: Result<&impl Serialize, &str>,
    ) -> Result<(), WebViewError> {
        let (ok, json) = match answer {
            Ok(value) => (true, to_json(value)?),
            Err(reason) => (false, to_json(&reason)?),
        };
        self.evaluate(&reply_script(id, ok, &json));
        Ok(())
    }

    /// Answers a [`PageMessage::Query`] with JSON, or with why there is none.
    pub fn reply_json(&self, id: u32, answer: &Asked) {
        self.evaluate(&answer_script(id, answer));
    }

    /// Tells the page ⌘ went down or up while it didn't have the keyboard, so it can outline what a click would pick.
    pub fn set_command_key(&self, down: bool) {
        self.inner.page.evaluate_in_our_world(&format!(
            "window.__clawbanCommand && window.__clawbanCommand({down})"
        ));
    }

    /// Draws the page and its live board off-screen at `size`, without touching the one in the window, and passes on a
    /// PNG. It takes about a second: the page is loaded afresh and given time to settle.
    pub fn snapshot_png(
        &self,
        size: SnapshotSize,
        done: impl FnOnce(Result<Picture, SnapshotError>) + 'static,
    ) {
        let shown = self.inner.shown.borrow();
        let request = snapshot::Request {
            document: shown.document.clone(),
            board: shown.board.clone(),
            background: shown.background.unwrap_or(ThemeColor::rgb(1.0, 1.0, 1.0)),
            size,
        };
        // A picture of this page isn't connected to a data source; `draw` is.
        snapshot::take(
            self.inner.page.main(),
            request,
            Box::new(snapshot::refuse),
            done,
        );
    }
}

impl Inner {
    fn receive(&self, event: PageEvent) {
        if event == PageEvent::Loaded {
            self.loaded.set(true);
            self.hand_over_board();
        }
        let handler = self.handler.borrow().clone();
        if let Some(handler) = handler {
            handler(event);
        }
    }

    fn hand_over_board(&self) {
        if let Some(board) = &self.shown.borrow().board {
            self.page.evaluate(&board_script(board), |_| {});
        }
    }
}

/// JSON is a subset of JavaScript, so the board goes into the script as it is.
fn board_script(json: &str) -> String {
    format!("window.__clawbanBoard && window.__clawbanBoard({json})")
}

fn reply_script(id: u32, ok: bool, json: &str) -> String {
    format!("window.__clawbanReply && window.__clawbanReply({id}, {ok}, {json})")
}

fn answer_script(id: u32, answer: &Asked) -> String {
    match answer {
        Ok(json) => reply_script(id, true, json),
        Err(why) => reply_script(
            id,
            false,
            &serde_json::Value::from(why.as_str()).to_string(),
        ),
    }
}

fn to_json(value: &impl Serialize) -> Result<String, WebViewError> {
    serde_json::to_string(value).map_err(|error| WebViewError::Json(error.to_string()))
}
