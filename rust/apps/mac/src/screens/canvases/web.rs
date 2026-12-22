//! What a page is shown in: a web view, or what stands in for one without a window.

use clawban_kit::webview::{Asked, WebView};
use rune::{El, NativeView, el};

pub enum Web {
    Real(WebView),
    /// Nothing can load a page without a window. This only takes the page's place, and remembers what it was answered.
    StandIn(StandIn),
}

#[derive(Default)]
pub struct StandIn {
    view: NativeView,
    /// Lies beneath Rune's drawing as a real page does. That leaves a hole in a picture, so it isn't the default.
    pub is_beneath: bool,
    pub answers: Vec<(u32, Asked)>,
}

impl Web {
    pub const fn real(&self) -> Option<&WebView> {
        match self {
            Self::Real(web) => Some(web),
            Self::StandIn(_) => None,
        }
    }

    /// Where the page is drawn. A real one is beneath Rune's drawing.
    pub fn element(&self) -> El {
        match self {
            Self::Real(web) => web.element_under(),
            Self::StandIn(own) if own.is_beneath => el().native_view_under(&own.view),
            Self::StandIn(own) => el().native_view(&own.view),
        }
    }

    /// Answers the page's query of this number.
    pub fn reply(&mut self, number: u32, answer: &Asked) {
        match self {
            Self::Real(web) => web.reply_json(number, answer),
            Self::StandIn(own) => own.answers.push((number, answer.clone())),
        }
    }
}
