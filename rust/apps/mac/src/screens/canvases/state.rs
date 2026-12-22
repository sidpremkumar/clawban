//! What the canvases on show need kept: their web views, what those were given, and what the user picked and typed.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use clawban_domain::board::canvas::{Canvas, CanvasQuery};
use clawban_domain::board::canvas_data::CanvasBoardData;
use clawban_domain::ids::{BoardId, CanvasId, InboxItemId, ThreadId, TranscriptItemId};
use clawban_domain::time::{Span, Timestamp};
use clawban_engine::query::Loadable;
#[cfg(test)]
use clawban_kit::webview::Asked;
use clawban_kit::webview::WebView;
use rune::TextEdit;

use crate::shell::state::AppState;

/// Where a page stands. Each place has one web view at most.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Place {
    /// The Canvas tab, or what the Shipping Yard shows in its stead.
    Tab,
    /// Under this item of a chat.
    Chat(ThreadId, TranscriptItemId),
    /// In an item of the inbox.
    Inbox(InboxItemId),
    /// In the same item, in the Bridge, which can be open over the inbox.
    Bridge(InboxItemId),
}

/// What a page is, beside its HTML.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum What {
    Canvas {
        board: BoardId,
        id: CanvasId,
        version: u32,
        title: String,
        queries: Arc<BTreeMap<String, CanvasQuery>>,
    },
    /// A page an agent drew in the chat, with this title. It has its own style and no board.
    Page(String),
    /// A page of an inbox item, in the app's colours.
    Item,
}

impl What {
    pub fn canvas(board: BoardId, canvas: &Canvas) -> Self {
        Self::Canvas {
            board,
            id: canvas.id.clone(),
            version: canvas.version,
            title: canvas.title.clone(),
            queries: Arc::new(canvas.queries.clone()),
        }
    }
}

/// A page to show.
#[derive(Clone, Debug)]
pub struct Doc {
    pub what: What,
    pub html: Arc<str>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    Loading,
    Ready,
    Failed(String),
}

/// A page on show.
pub struct Open {
    /// What its element is keyed by: another page has another.
    pub key: u64,
    /// Which load it is: what comes from an older one is ignored.
    pub load: u64,
    pub what: What,
    /// `None` without a window, as in tests.
    pub web: Option<WebView>,
    pub status: Status,
    /// How many of its queries are out.
    pub asking: usize,
    /// The board it was last given, without the time it was made.
    pub board: Option<CanvasBoardData>,
    /// What it was answered, for the tests.
    #[cfg(test)]
    pub answers: Vec<(u32, Asked)>,
}

/// An answer to a query is good for this long, so a page that refreshes itself stays cheap.
const FRESH: Span = Span::seconds(20);

type Question = (CanvasId, u32, String, String);

/// What is asked in a sheet over the panel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sheet {
    /// Links a Studio page, or gives one that is linked another title.
    Link(BoardId),
    Delete {
        board: BoardId,
        canvas: CanvasId,
    },
}

#[derive(Default)]
pub struct Canvases {
    pub open: HashMap<Place, Open>,
    pub last_load: u64,
    /// Whether ⌘ is held, for pages that load meanwhile.
    pub command: bool,
    /// How often the user tried to load a page again.
    pub tries: HashMap<Place, u32>,
    /// How tall each page is, in points. Kept while it is scrolled away.
    pub heights: HashMap<Place, f32>,
    /// The cards shown at their full height.
    pub tall: HashSet<Place>,
    answers: HashMap<Question, (Timestamp, String)>,
    /// The canvas picked in the Shipping Yard, and the main one it was picked over.
    picked: Option<(CanvasId, CanvasId)>,
    /// The files of the pages agents drew in chats.
    pub pages: HashMap<String, Loadable<Arc<str>>>,
    pub sheet: Option<Sheet>,
    /// Stands in the place of web views, which tests can't make.
    #[cfg(test)]
    pub stand_in: Option<rune::NativeView>,
    /// What is typed to link a page.
    pub address: TextEdit,
    pub title: TextEdit,
}

impl Canvases {
    /// Opens the sheet that links a page, with these in its fields.
    pub fn ask_to_link(&mut self, board: BoardId, address: &str, title: &str) {
        self.address = TextEdit::new(address);
        self.title = TextEdit::new(title);
        self.sheet = Some(Sheet::Link(board));
    }

    pub fn picked_over(&self, main: &CanvasId) -> Option<&CanvasId> {
        let (over, picked) = self.picked.as_ref()?;
        (over == main).then_some(picked)
    }

    pub fn pick_over(&mut self, main: CanvasId, canvas: CanvasId) {
        self.picked = Some((main, canvas));
    }

    /// What a page's query was answered a moment ago.
    pub fn answered(&self, question: &Question, now: Timestamp) -> Option<&String> {
        let (at, answer) = self.answers.get(question)?;
        (now.since(*at) < FRESH).then_some(answer)
    }

    pub fn keep_answer(&mut self, question: Question, answer: String, now: Timestamp) {
        self.answers.retain(|_, (at, _)| now.since(*at) < FRESH);
        self.answers.insert(question, (now, answer));
    }

    pub fn forget_answers(&mut self, canvas: &CanvasId) {
        self.answers.retain(|(id, ..), _| id != canvas);
    }

    /// Whether its queries are out.
    pub fn is_asking(&self, place: &Place) -> bool {
        self.open.get(place).is_some_and(|open| open.asking > 0)
    }
}

impl AppState {
    pub fn canvases(&self) -> Option<&Canvases> {
        self.screens.get()
    }

    pub fn canvases_mut(&mut self) -> &mut Canvases {
        let Some(canvases) = self.screens.get_mut() else {
            unreachable!("the screen's `init` put it there");
        };
        canvases
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_is_good_for_twenty_seconds() {
        let at = Timestamp::from_unix;
        let question = |range: &str| {
            (
                CanvasId::new("cv"),
                1,
                "errors".to_owned(),
                range.to_owned(),
            )
        };
        let mut own = Canvases::default();
        own.keep_answer(question("1h"), "[1]".to_owned(), at(100));
        assert!(own.answered(&question("1h"), at(119)).is_some());
        assert_eq!(own.answered(&question("1h"), at(120)), None);
        assert_eq!(own.answered(&question("6h"), at(100)), None);

        own.keep_answer(question("6h"), "[2]".to_owned(), at(200));
        assert_eq!(own.answers.len(), 1, "an old answer is kept");
        own.forget_answers(&CanvasId::new("cv"));
        assert_eq!(own.answered(&question("6h"), at(200)), None);
    }

    #[test]
    fn a_pick_lasts_until_another_canvas_is_the_main_one() {
        let id = CanvasId::new;
        let mut own = Canvases::default();
        own.pick_over(id("main"), id("other"));
        assert_eq!(own.picked_over(&id("main")), Some(&id("other")));
        assert_eq!(own.picked_over(&id("newer")), None);
    }
}
