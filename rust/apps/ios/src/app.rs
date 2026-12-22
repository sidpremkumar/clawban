//! The app's state, and what its screens do to it.

use std::rc::Rc;

use clawban_kit::board::{BoardState, CardMove};
use clawban_kit::chat::ChatState;
use clawban_kit::tokens::Zoom;
use rune::machine::{Attempt, Seq};
use rune::{AppSpec, NativeView, TextEdit, Tx};
use rune_kit::headless::{SheetConfig, SheetDetent, SheetState};

use crate::screens::{self, board};
use crate::state::canvas::{self, CanvasEffect, CanvasEvent, CanvasState};
use crate::state::mock::CANVAS_HTML;
use crate::state::nav::{Nav, Place, Thread};
use crate::state::store::{Chat, Store};
use crate::{shots, theme};

pub const SIZE: (f32, f32) = (393.0, 852.0);

/// Puts a page into a slot of the screen and reports back with the attempt. The error is why it couldn't start.
pub type CanvasHost = Rc<dyn Fn(&NativeView, &str, Attempt) -> Result<(), String>>;

/// The canvas, and the web view it is shown in.
pub struct Canvas {
    pub state: CanvasState,
    pub slot: NativeView,
    seq: Seq,
    /// `None` where there is no shell to make a web view, as in tests.
    host: Option<CanvasHost>,
}

/// What the board's cards were measured for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fit {
    pub width: f32,
    pub zoom: Zoom,
}

/// What is typed, by where.
#[derive(Default)]
pub struct Drafts {
    pub captain: TextEdit,
    pub card: TextEdit,
    pub canvas: TextEdit,
    pub search: TextEdit,
}

pub struct App {
    pub store: Store,
    pub nav: Nav,
    pub drafts: Drafts,
    pub chat: ChatState,
    /// The stages and decisions over a mission's chat are unfolded.
    pub plan_open: bool,
    pub board: BoardState,
    pub fit: Fit,
    pub switcher: SheetState,
    pub settings: SheetState,
    pub canvas: Canvas,
    /// For pictures of phones with other safe areas: these, and not the window's.
    pub insets: Option<[f32; 4]>,
}

impl App {
    pub fn new(host: Option<CanvasHost>) -> Self {
        let sheet = |detent| SheetState::with_config(SheetConfig::default().detents(&[detent]));
        let mut app = Self {
            store: Store::mock(),
            nav: Nav::default(),
            drafts: Drafts::default(),
            chat: ChatState::default(),
            plan_open: false,
            board: BoardState::default(),
            fit: Fit {
                width: SIZE.0,
                zoom: Zoom::ACTUAL,
            },
            switcher: sheet(SheetDetent::Large),
            settings: sheet(SheetDetent::Medium),
            canvas: Canvas {
                state: CanvasState::default(),
                slot: NativeView::new(),
                seq: Seq::new(),
                host,
            },
            insets: None,
        };
        app.refresh_board();
        app
    }

    /// Gives the kit's board the cards as they are now.
    fn refresh_board(&mut self) {
        let theme = theme::at_zoom(self.fit.zoom);
        let columns = board::columns(self.store.board(), &theme, self.fit.width);
        self.board.set_columns(columns);
    }

    /// The board has this much room, and the text this size.
    pub fn fit_board(&mut self, fit: Fit, tx: &mut Tx) {
        if self.fit == fit {
            return tx.live_only();
        }
        self.fit = fit;
        self.refresh_board();
        tx.instant();
    }

    pub fn card_moved(&mut self, mv: &CardMove) {
        self.store.move_card(mv);
        self.refresh_board();
    }

    pub fn switch_board(&mut self, id: &str) {
        self.store.switch_board(id);
        // The open thread may be a mission of the board before.
        self.nav.thread = Thread::Board;
        self.plan_open = false;
        self.refresh_board();
    }

    /// A sheet that is already coming up stays as it is, so what these return doesn't matter.
    pub fn open_switcher(&mut self) {
        self.drafts.search = TextEdit::default();
        let _ = self.switcher.open();
    }

    pub fn open_settings(&mut self) {
        let _ = self.settings.open();
    }

    /// Goes to a board that was picked in the switcher.
    pub fn pick_board(&mut self, id: &str) {
        self.switch_board(id);
        let _ = self.switcher.close();
    }

    pub fn open_card(&mut self, id: &str) {
        self.nav.open_card(id);
        self.drafts.card = TextEdit::default();
        self.board.leave_screen();
    }

    pub fn open_thread(&mut self, thread: Thread) {
        self.plan_open = false;
        self.nav.open_thread(thread);
    }

    pub fn go(&mut self, place: Place) {
        self.board.leave_screen();
        self.nav.go(place);
    }

    pub fn answer(&mut self, card: &str, choice: &str, tx: &mut Tx) {
        self.store.answer(card, choice, tx.clock());
        self.acted(tx);
    }

    pub fn decide(&mut self, mission: &str, choice: &str, tx: &mut Tx) {
        self.store.decide(mission, choice);
        self.acted(tx);
    }

    pub fn approve(&mut self, card: &str, tx: &mut Tx) {
        self.store.approve(card);
        self.acted(tx);
    }

    fn acted(&mut self, tx: &mut Tx) {
        self.refresh_board();
        self.arm(tx);
        // On Captain the pressed card changes where it stands; only an open card or thread got a message.
        if self.nav.card.is_some() || self.nav.thread != Thread::Board {
            self.show_newest(tx);
        }
    }

    /// Sends what is typed on the captain's screen.
    pub fn send_to_captain(&mut self, tx: &mut Tx) {
        let chat = self.nav.chat(&self.store.board().id);
        self.send(chat, |drafts| &mut drafts.captain, tx);
    }

    /// Sends what is typed under the open card to its agent.
    pub fn send_to_agent(&mut self, tx: &mut Tx) {
        if let Some(card) = self.nav.card.clone() {
            self.send(Chat::Card(card), |drafts| &mut drafts.card, tx);
        }
    }

    /// Sends what is typed under the canvas to the board's captain.
    pub fn send_about_canvas(&mut self, tx: &mut Tx) {
        let chat = Chat::Board(self.store.board().id.clone());
        self.send(chat, |drafts| &mut drafts.canvas, tx);
    }

    fn send(&mut self, chat: Chat, draft: fn(&mut Drafts) -> &mut TextEdit, tx: &mut Tx) {
        let edit = draft(&mut self.drafts);
        if !self.store.send(chat, &edit.text, tx.clock()) {
            return;
        }
        // The keyboard stays up for the next one.
        let focused = edit.focused;
        *edit = TextEdit::default();
        edit.focused = focused;
        self.arm(tx);
        self.show_newest(tx);
    }

    fn arm(&self, tx: &mut Tx) {
        if let Some(due) = self.store.next_due() {
            tx.wake_at(due);
        }
    }

    /// Scrolls the chat that is on screen to its end.
    fn show_newest(&self, tx: &mut Tx) {
        if self.nav.card.is_some() {
            tx.scroll_to_bottom(screens::card::SCROLL);
        } else if self.nav.place == Place::Captain {
            tx.scroll_to_bottom(screens::captain::scroll_key(&self.nav.thread));
        }
    }

    pub fn canvas_event(&mut self, event: CanvasEvent) {
        for effect in canvas::step(&mut self.canvas.state, &mut self.canvas.seq, event) {
            let CanvasEffect::Load(attempt) = effect;
            let started = match &self.canvas.host {
                Some(host) => host(&self.canvas.slot, CANVAS_HTML, attempt),
                None => Ok(()),
            };
            if let Err(reason) = started {
                self.canvas_event(CanvasEvent::Failed(attempt, reason));
            }
        }
    }
}

fn poll(app: &mut App, now: f64, tx: &mut Tx) -> bool {
    let replied = app.store.poll(now);
    if replied {
        app.show_newest(tx);
    }
    let copied = app.chat.poll(now);
    let carried = app.board.poll(now);
    app.arm(tx);
    app.chat.arm(tx);
    app.board.arm(tx);
    replied || copied || carried
}

/// The app to run on a phone, with the canvas in a view of `host`'s. In a debug build it can open at a `shot` of a
/// `board`; `shots` has their names.
pub fn launch(host: CanvasHost, shot: Option<&str>, board: Option<&str>) -> rune::App<App> {
    let mut app = App::new(Some(host));
    shots::open(&mut app, shot, board);
    build(app, "Menlo")
}

/// The app. `mono` is its monospaced font.
pub fn build(app: App, mono: &'static str) -> rune::App<App> {
    let mut spec = AppSpec::without_init("Clawban", SIZE, screens::root);
    spec.poll = Some(poll);
    spec.scenes = shots::SCENES;
    spec.families = ("Inter", mono);
    spec.with_state(app)
}
