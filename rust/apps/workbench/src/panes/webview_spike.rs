//! A WKWebView inside a Rune window.

use crate::pane::Pane;

pub const PANE: Pane = Pane::stub(
    "webview_spike",
    "Web view spike",
    &[("webview_spike", |w| w.open("webview_spike"))],
);
