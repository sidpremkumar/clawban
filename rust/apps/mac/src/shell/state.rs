//! The window's state. Handlers change it through the methods here and in `dispatch.rs`; views only read it.

use std::cell::Cell;
use std::collections::HashSet;
use std::rc::Rc;
use std::sync::Arc;

use clawban_domain::board::Board;
use clawban_domain::board::link::DeepLink;
use clawban_domain::bridge::Item;
use clawban_domain::ids::{BoardId, CardId};
use clawban_domain::time::Timestamp;
use clawban_engine::command::Command as EngineCommand;
use clawban_engine::command::Outcome;
use clawban_engine::engine::Engine;
use clawban_engine::events::{Change, Event};
use clawban_engine::ports::Work;
use clawban_engine::query::{Seen, View, shows_shipping_yard};
use clawban_engine::services::Care;
use clawban_integrations::http::status::ServiceStatus;
use clawban_integrations::theme_sync::T3Theme;
use clawban_kit::theme::{
    self, Appearance, AppearanceMode, CLASSIC_ID, Palette, Theme, ThemeDefinition,
};
use clawban_kit::tokens::{Tokens, Zoom};
use clawban_kit::ui::{Toast, ToastCenter, ToastTone};
use clawban_store::settings::ui_state::{PanelTab, UiState};
use clawban_store::settings::{self, SYNC_THEME, Settings};
use rune::{AppHandle, TextEdit, Tray, Tx};

use super::command::Command;
use super::dialogs::Dialog;
use super::history::{CaptainSpot, NavStack, Place};
use super::integrations::Looked;
use super::kept::{AsOf, Kept, Made};
use super::origin::{Landing, Spotlight};
use super::popover::QuickAdd;
use super::route::{Over, Route, Sheet};
use super::sending::Sending;
use super::sidebar::SidebarState;
use super::t3_gate::{T3Gate, T3Presence};
use crate::identity::{Identity, IdentityError};
use crate::platform::menu;
use crate::screens::canvases::render::note_palette;
use crate::screens::settings::{fixtures, followed};
use crate::screens::{self, ScreenStates};
use crate::services::Running;
use crate::startup::{self, Session, StartupError};
use crate::update::{NoUpdates, Updates};

/// How far the app has come.
pub enum Phase {
    /// There are no boards yet, and nothing was made. Holds the folder until there are.
    FirstLaunch {
        locked: Option<clawban_store::lock::LockedRoot>,
        /// Why the last import didn't work.
        refused: Option<String>,
    },
    /// The Swift app's boards are here, and are being taken over as soon as there is somebody to do it.
    TakingOver(Option<clawban_store::lock::LockedRoot>),
    Importing,
    Failed(StartupError),
    Ready(Box<Session>),
}

/// Which build this is and what keeps it up to date.
pub struct Build {
    pub identity: Result<Identity, IdentityError>,
    pub updates: Result<Updates, NoUpdates>,
}

/// What the shell asks of the Mac itself, beside the engine's ports.
#[derive(Clone, Copy)]
pub struct Outside {
    /// Whether an app takes a link like this one.
    pub has_handler: fn(&str) -> bool,
    /// The task in Donzo that a ticket is linked to.
    pub donzo_task: fn(&str) -> Option<String>,
    /// Whether T3 Code is on this Mac and running. Waits on the network.
    pub t3: fn() -> T3Presence,
}

/// Starts work on a thread of its own.
pub type Background = Rc<dyn Fn(Work) -> std::io::Result<()>>;

/// What the theme was made from.
#[derive(PartialEq)]
struct Look {
    theme: String,
    mode: settings::AppearanceMode,
    zoom: f64,
    system_dark: bool,
    /// What T3 Code looks like, for a theme that follows it and for the user's own themes from there.
    t3: Option<Arc<T3Theme>>,
}

pub struct AppState {
    pub phase: Phase,
    pub place: startup::Place,
    pub outside: Outside,
    pub build: Build,

    /// The window has the keyboard, so the user is looking at it.
    pub is_in_front: bool,
    /// Some of the window can be seen. Changed by [`Self::show_window`], which tells what depends on it.
    pub is_visible: bool,
    pub selected: Option<BoardId>,
    pub card: Option<CardId>,
    pub over: Over,
    pub sheet: Option<Sheet>,
    pub sidebar_shown: bool,
    pub sidebar: SidebarState,
    pub quick_add: QuickAdd,
    pub dialog: Option<Dialog>,
    /// What is typed into the dialog that names a section.
    pub section_name: TextEdit,
    pub toasts: ToastCenter,
    pub history: NavStack,
    pub landing: Option<Landing>,
    pub spotlight: Option<Spotlight>,
    pub screens: ScreenStates,
    pub integrations: Vec<ServiceStatus>,
    /// Whether the user is asked to open T3 Code.
    pub t3_gate: T3Gate,
    pub looked: Looked,

    /// A link that came before there were boards.
    pub pending: Option<DeepLink>,
    /// `None` in tests that have no app.
    pub handle: Option<AppHandle<Self>>,
    /// What [`Self::in_background`] starts work with, once there is a `handle`.
    pub background: Background,
    pub tray: Option<Tray>,
    menu: Vec<menu::Entry>,
    /// Agents that are being opened in their own app, which can take a moment.
    pub(super) opening: HashSet<CardId>,
    pub(super) sending: HashSet<Sending>,
    look: Kept<Look, Theme>,
    /// What the Bridge has on every board.
    pub(super) waits: Kept<AsOf, Vec<Item>>,
    /// As the last frame found the Mac.
    system_dark: Cell<bool>,
}

impl AppState {
    pub fn new(place: startup::Place, phase: Phase, build: Build, outside: Outside) -> Self {
        let mut sidebar = SidebarState::default();
        if place.is_demo() {
            sidebar.sample_projects = fixtures::my_projects();
        }
        let mut state = Self {
            phase: Phase::Importing,
            place,
            outside,
            build,
            is_in_front: false,
            is_visible: true,
            selected: None,
            card: None,
            over: Over::default(),
            sheet: None,
            sidebar_shown: true,
            sidebar,
            quick_add: QuickAdd::default(),
            dialog: None,
            section_name: TextEdit::new(""),
            toasts: ToastCenter::default(),
            history: NavStack::default(),
            landing: None,
            spotlight: None,
            screens: ScreenStates::new(),
            integrations: Vec::new(),
            t3_gate: T3Gate::default(),
            looked: Looked::default(),
            pending: None,
            handle: None,
            background: Rc::new(|work| rune::task::spawn("clawban-work", work).map(drop)),
            tray: None,
            menu: Vec::new(),
            opening: HashSet::new(),
            sending: HashSet::new(),
            look: Kept::default(),
            waits: Kept::default(),
            system_dark: Cell::new(false),
        };
        state.enter(phase);
        state
    }

    /// Shows what the app has come to. With boards, the first one.
    pub fn enter(&mut self, phase: Phase) {
        self.phase = phase;
        let Phase::Ready(session) = &mut self.phase else {
            return;
        };
        if let Some(why) = session.not_live.take() {
            self.dialog = Some(Dialog::NotLive(why));
        }
        if let Some(done) = &session.took_over {
            self.dialog = Some(Dialog::TookOver(super::takeover::words(done)));
        }
        self.selected = session.engine.view().boards().first().map(|b| b.id);
        let shown = self.selected;
        self.quietly(clawban_engine::command::UiCommand::CloseOtherYards { shown });
        self.refresh_integrations();
        self.watch_integrations();
        self.watch_t3();
        self.history.visit(self.here());
        self.listen();
        self.let_agents_open();
        screens::diagnostics::boards_opened(self);
    }

    /// Agents open boards and cards in this window from here on.
    fn let_agents_open(&self) {
        self.tell_agents();
        let (Some(services), Some(handle)) = (self.services(), self.handle.clone()) else {
            return;
        };
        services.window().opens_with(move |link| {
            handle.open();
            handle.update(move |app, tx| app.open_for_agent(link, tx));
        });
    }

    /// Opens what an agent wants the user to see, and points at a card on its board.
    pub fn open_for_agent(&mut self, link: DeepLink, tx: &mut Tx) {
        self.run(Command::OpenLink(link), tx);
        if let DeepLink::Card(card) = link
            && self.card == Some(card)
        {
            self.jump_to(card, tx);
        }
    }

    /// Agents can ask which board is on show.
    fn tell_agents(&self) {
        if let Some(services) = self.services() {
            services.window().shows(self.selected);
        }
    }

    fn services(&self) -> Option<&Running> {
        match &self.phase {
            Phase::Ready(session) => session.services.as_ref(),
            _ => None,
        }
    }

    /// Hears the engine's changes from here on.
    fn listen(&self) {
        let (Some(engine), Some(handle)) = (self.engine(), self.handle.clone()) else {
            return;
        };
        let events = engine.subscribe();
        // The thread ends with the engine. Without it nothing on show would move, so it has to start.
        let started = std::thread::Builder::new()
            .name("clawban-changes".to_owned())
            .spawn(move || {
                for event in events {
                    if let Event::Change(change) = event {
                        handle.update(move |app, tx| app.changed(&change, tx));
                    }
                }
            });
        if let Err(why) = started {
            eprintln!("can't follow the boards' changes: {why}");
        }
    }

    pub fn engine(&self) -> Option<&Engine> {
        match &self.phase {
            Phase::Ready(session) => Some(&session.engine),
            _ => None,
        }
    }

    pub fn view(&self) -> Option<Arc<View>> {
        self.engine().map(Engine::view)
    }

    pub fn settings(&self) -> Arc<Settings> {
        self.engine().map(Engine::settings).unwrap_or_default()
    }

    pub fn ui(&self) -> Arc<UiState> {
        self.engine().map(Engine::ui_state).unwrap_or_default()
    }

    pub fn now(&self) -> Timestamp {
        Timestamp::from(self.place.clock.now())
    }

    pub fn seen(&self) -> Seen<'static> {
        Seen::at(self.now())
    }

    /// How many cards wait on the user, on every board.
    pub fn waiting(&self) -> usize {
        let view = self.view();
        view.map_or(0, |view| view.waiting_count(self.seen()).total())
    }

    /// What the Bridge has: everything that waits on the user, from every board. Looked for again when a board changed, and
    /// once a minute.
    pub fn on_the_bridge(&self) -> Option<Made<Vec<Item>>> {
        let (view, seen) = (self.view()?, self.seen());
        let from = AsOf::of(&view, seen.now);
        Some(self.waits.get(from, |_| view.bridge(seen)))
    }

    /// Changes something and settles what follows from it. A refusal is told to the user.
    pub fn apply(&mut self, command: impl Into<EngineCommand>, tx: &mut Tx) -> Option<Outcome> {
        let outcome = self.change(command, tx);
        self.settle(tx);
        outcome
    }

    /// One step of several: [`Self::settle`] comes after the last.
    pub(super) fn change(
        &mut self,
        command: impl Into<EngineCommand>,
        tx: &mut Tx,
    ) -> Option<Outcome> {
        let command = command.into();
        debug_assert!(
            self.handle.is_none() || !command.touches_files(),
            "give this from the background, with `apply_in_background`: {command:?}"
        );
        match self.engine()?.apply(command) {
            Ok(outcome) => Some(outcome),
            Err(why) => {
                self.warn(why.to_string(), tx);
                None
            }
        }
    }

    /// Changes view state that nothing is lost with when it is refused.
    pub fn quietly(&self, command: impl Into<EngineCommand>) {
        if let Some(engine) = self.engine() {
            let _ = engine.apply(command);
        }
    }

    /// Looks after whatever runs off the UI thread. Without boards there is no engine yet, only its folder.
    pub fn care(&self) -> Arc<Care> {
        let engine = self.engine();
        engine.map_or_else(|| self.place.care(), Engine::care)
    }

    pub fn warn(&mut self, what: impl Into<String>, tx: &mut Tx) {
        let toast = Toast::new(ToastTone::Warning, what);
        self.show_toast(toast, tx);
    }

    pub fn show_toast(&mut self, toast: Toast, tx: &mut Tx) {
        self.toasts.show(toast, tx.clock());
        self.toasts.arm(tx);
    }

    /// The engine's data changed.
    pub fn changed(&mut self, change: &Change, tx: &mut Tx) {
        for screen in &screens::ALL {
            (screen.on_change)(self, change, tx);
        }
        match change {
            Change::SettingsChanged => self.integrations_follow_settings(),
            // The monitor connects by itself too, not only the user in Settings.
            Change::T3ConnectionChanged => self.refresh_integrations(),
            // Which boards there are says whether Linear is needed, and how its last sync went.
            Change::HealthChanged
            | Change::SyncChanged
            | Change::BoardsChanged
            | Change::BoardChanged(_) => self.integrations_changed(),
            _ => {}
        }
        self.settle(tx);
    }

    /// Lets go of what is gone, remembers the place, and brings the menus and the menu bar item up to date.
    pub fn settle(&mut self, tx: &mut Tx) {
        let Some(view) = self.view() else {
            self.refresh_menu();
            return;
        };
        if self.selected.is_none_or(|id| view.board(id).is_none()) {
            self.selected = view.boards().first().map(|b| b.id);
            self.card = None;
        }
        if self.card.is_some_and(|id| view.card(id).is_none()) {
            self.card = None;
        }
        self.end_closed_card(tx);
        let board = self.selected;
        if self.over != Over::Nothing || self.landing.as_ref().map(|l| l.origin.board_id) != board {
            self.landing = None;
        }
        self.tell_agents();
        self.spotlight = self.spotlight.filter(|s| Some(s.board) == board);
        self.history.visit(self.here());
        let waiting = self.waiting();
        if let Some(tray) = &self.tray {
            crate::platform::tray::say(tray, waiting);
        }
        if let Some(desk) = self.engine().and_then(Engine::services) {
            desk.show_badge();
        }
        self.refresh_menu();
        self.toasts.arm(tx);
        screens::diagnostics::timings::settled(self, tx);
    }

    fn refresh_menu(&mut self) {
        let menu = menu::entries(self);
        if menu == self.menu {
            return;
        }
        if let Some(handle) = &self.handle
            && let Err(why) = handle.set_menu(menu::items(&menu))
        {
            eprintln!("can't change the menus: {why}");
        }
        self.menu = menu;
    }

    /// Where the user is.
    pub fn here(&self) -> Place {
        let ui = self.ui();
        Place {
            board: self.selected,
            card: self.card,
            captain: self.selected.map(|board| CaptainSpot::on(&ui, board)),
            bridge: self.over == Over::Bridge,
        }
    }

    /// The screen beside the sidebar; `None` without a board to show.
    pub fn main_route(&self) -> Option<Route> {
        match self.over {
            Over::Bridge => return Some(Route::Bridge),
            Over::PullRequests => return Some(Route::Prs),
            Over::Diagnostics => return Some(Route::Diagnostics),
            Over::Nothing => {}
        }
        let view = self.view()?;
        let board = view.board(self.selected?)?;
        Some(if shows_shipping_yard(&self.ui(), board) {
            Route::Yard
        } else if board.review.as_ref().is_some_and(|r| !r.shows_kanban) {
            Route::PrReview
        } else {
            Route::Board
        })
    }

    /// Puts the keyboard on the control a screen starts with, once it shows. When a link opens the screen under a sheet, the
    /// sheet keeps the keyboard.
    pub fn start_at(&self, key: impl Into<String>, tx: &mut Tx) {
        if self.sheet.is_none() {
            tx.focus_when_shown(key, false);
        }
    }

    /// The panel at the board's edge, if one is open. A card covers the captain's.
    pub fn panel_route(&self) -> Option<Route> {
        if !matches!(self.main_route()?, Route::Board | Route::PrReview) {
            return None;
        }
        if self.card.is_some() {
            return Some(Route::Card);
        }
        let ui = self.ui();
        let panel = ui.boards.captain_panels.get(&self.selected?)?;
        // An agent's own chat stands in the captain's place, whichever mission is picked.
        let is_mission = panel.mission.is_some() && panel.agent_card.is_none();
        panel.open.then_some(match panel.tab {
            PanelTab::Chat | PanelTab::Minion if is_mission => Route::Missions,
            PanelTab::Chat | PanelTab::Minion => Route::Captain,
            PanelTab::Inbox => Route::Inbox,
            PanelTab::Canvas => Route::Canvases,
        })
    }

    /// The board on show, by itself.
    pub fn board<'v>(&self, view: &'v View) -> Option<&'v Board> {
        view.board(self.selected?)
    }

    /// The colours and sizes everything is drawn with.
    pub fn theme(&self) -> Rc<Theme> {
        self.look().share()
    }

    /// The same with its revision, for what is kept as it was drawn.
    pub fn look(&self) -> Made<Theme> {
        let settings = self.settings();
        let look = Look {
            theme: self.theme_id(&settings.appearance.theme).to_owned(),
            mode: settings.appearance.mode,
            zoom: self.ui().effective_zoom(),
            system_dark: self.system_dark.get(),
            t3: self.t3_theme(),
        };
        self.look.get(look, |look| {
            let theme = theme_of(look);
            note_palette(&theme.p);
            theme
        })
    }

    /// The theme that is shown for `picked`: Classic when it follows T3 Code and there is no T3 Code.
    pub fn theme_id<'a>(&self, picked: &'a str) -> &'a str {
        let services = self.engine().and_then(Engine::services);
        let is_missing = services.is_some_and(|desk| desk.theme.is_missing());
        if picked == SYNC_THEME && is_missing {
            CLASSIC_ID
        } else {
            picked
        }
    }

    /// T3 Code's theme, as the engine follows it.
    pub fn t3_theme(&self) -> Option<Arc<T3Theme>> {
        self.engine()?.services()?.theme.theme()
    }

    pub fn is_system_dark(&self) -> bool {
        self.system_dark.get()
    }

    /// Whether a theme has colours for light and dark. Classic is dark only.
    pub fn has_both_appearances(&self, id: &str) -> bool {
        let id = self.theme_id(id);
        let theme = definition(id, self.t3_theme().as_deref());
        id != CLASSIC_ID && theme.supports(Appearance::Light) && theme.supports(Appearance::Dark)
    }

    /// Told by the window's view, which is the first to know.
    pub fn note_system_dark(&self, dark: bool) {
        self.system_dark.set(dark);
    }
}

/// The theme the user chose. One that follows T3 Code, or is gone, is T3 Code's own.
pub fn definition(id: &str, t3: Option<&T3Theme>) -> ThemeDefinition {
    let id = if id == SYNC_THEME {
        theme::DEFAULT_ID
    } else {
        id
    };
    followed::find(t3, id)
        .or_else(|| ThemeDefinition::find(theme::DEFAULT_ID))
        .unwrap_or_else(|| {
            let mut all = ThemeDefinition::built_in();
            all.swap_remove(0)
        })
}

/// Light or dark, going by the user's choice and the Mac's.
pub fn appearance(mode: settings::AppearanceMode, system_dark: bool) -> Appearance {
    let mode = match mode {
        settings::AppearanceMode::Light => AppearanceMode::Light,
        settings::AppearanceMode::Dark => AppearanceMode::Dark,
        settings::AppearanceMode::System => AppearanceMode::System,
    };
    mode.resolve(system_dark)
}

/// A theme's colours. One that follows T3 Code is as light or dark as T3 Code; the others go by `preferred`.
pub fn palette(
    id: &str,
    t3: Option<&T3Theme>,
    preferred: Appearance,
    system_dark: bool,
) -> Palette {
    if id == CLASSIC_ID {
        return Palette::CLASSIC;
    }
    if let Some(t3) = t3.filter(|_| id == SYNC_THEME) {
        let (theme, side) = followed::followed(t3, system_dark);
        return theme.palette(side);
    }
    definition(id, t3).palette(preferred)
}

fn theme_of(look: &Look) -> Theme {
    let preferred = appearance(look.mode, look.system_dark);
    #[expect(clippy::cast_possible_truncation, reason = "between 0.7 and 1.8")]
    let zoom = Zoom::new(look.zoom as f32);
    let palette = palette(&look.theme, look.t3.as_deref(), preferred, look.system_dark);
    Theme::new(palette, Tokens::MAC.zoomed(zoom))
}
