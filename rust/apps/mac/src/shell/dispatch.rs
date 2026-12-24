//! What each command does. The shell answers what is about the window and the sidebar; the rest goes to the screens.

use clawban_domain::agent_runtime::RuntimeKind;
use clawban_domain::board::link::DeepLink;
use clawban_domain::board::review::ReviewPreset;
use clawban_domain::ids::{BoardId, CardId, ColumnId, SectionId};
use clawban_domain::search::settings::SettingsSection;
use clawban_engine::command::{
    BoardCommand, CardCommand, Command as EngineCommand, CommandError, Made, Outcome, PanelEdit,
    SectionCommand, SettingsCommand, UiCommand,
};
use clawban_engine::ports::{Openable, Sound};
use clawban_integrations::http::status::Service;
use clawban_integrations::linear::urls;
use clawban_kit::tokens::Zoom;
use clawban_kit::ui::{Toast, ToastTone};
use clawban_store::settings::ui_state::PanelTab;
use rune::Tx;

use super::after_panic::AfterPanic;
use super::command::{Command, PrSite, ZoomStep};
use super::dialogs::Dialog;
use super::history::{CaptainSpot, Place};
use super::open;
use super::origin::{self, Landing, Spotlight, Tap};
use super::paste::{self, Pasted};
use super::route::{About, ImportSource, Over, Route, Sheet};
use super::state::{AppState, Phase};
use crate::screens;
use crate::startup::{Session, StartupError};
use crate::update::Updates;

impl AppState {
    /// Does what the user asked, wherever they asked it.
    pub fn run(&mut self, command: Command, tx: &mut Tx) {
        self.save_card_text(tx);
        self.act(command, tx);
        self.settle(tx);
    }

    fn act(&mut self, command: Command, tx: &mut Tx) {
        match command {
            Command::CheckForUpdates => {
                if self.with_updates(tx, Updates::check) {
                    self.show_updates(tx);
                }
            }
            Command::InstallUpdate => {
                if self.with_updates(tx, Updates::install) {
                    self.show_updates(tx);
                }
            }
            Command::SwitchUpdateTrack => {
                if self.with_updates(tx, |updates| updates.switch(updates.track().other())) {
                    let is_tour = self
                        .sheet
                        .as_ref()
                        .is_some_and(|sheet| sheet.route == Route::Tour);
                    if !is_tour {
                        self.show_updates(tx);
                    }
                }
            }
            Command::Settings(part) => {
                let about = part.map_or(About::Nothing, About::Service);
                self.open_sheet(Route::Settings, about);
            }
            Command::Diagnostics => self.over = Over::Diagnostics,
            Command::GettingStarted => self.open_sheet(Route::Tour, About::Nothing),
            Command::Quit => tx.quit(),
            Command::Zoom(step) => self.zoom(step),
            Command::Theme(id) => self.change_appearance(tx, |a| a.theme = id),
            Command::Appearance(mode) => self.change_appearance(tx, |a| a.mode = mode),
            Command::ToggleSidebar => self.sidebar_shown = !self.sidebar_shown,
            Command::NewBoard => {
                let open = |app: &mut Self, _: &mut Tx| {
                    app.open_sheet(Route::BoardSettings, About::NewBoard);
                };
                self.with_boards(open, tx);
            }
            Command::NewSection => {
                self.with_boards(|app, tx| app.ask_section_name(None, "", tx), tx);
            }
            Command::NewTask if self.selected.is_none() => self.act(Command::NewBoard, tx),
            Command::NewTask => self.on_board(Route::QuickTask),
            Command::ImportSession => self.import(self.session_source(), None, tx),
            Command::ImportLinearIssue => self.import(ImportSource::Linear, None, tx),
            Command::LinkCanvas => self.on_board(Route::LinkCanvas),
            Command::Back => self.step(true, tx),
            Command::Forward => self.step(false, tx),
            Command::ToggleBridge => {
                self.over = match self.over {
                    Over::Bridge => Over::Nothing,
                    _ => Over::Bridge,
                };
            }
            Command::PullRequests => self.over = Over::PullRequests,
            Command::FindAgent(text) => self.find_agent(text),
            Command::BoardSettings(board) => {
                if let Some(board) = board.or(self.selected) {
                    self.open_sheet(Route::BoardSettings, About::Board(board));
                }
            }
            Command::AddReviewBoard(preset) => self.add_review_board(preset, tx),
            Command::OpenBoard(board) => {
                self.over = Over::Nothing;
                self.select(board, tx);
            }
            Command::OpenCard(card) => {
                self.open_card(card, tx);
            }
            Command::OpenAgent(card) => {
                if !self.open_chat(card, tx) {
                    self.open_agent_app(card, tx);
                }
            }
            Command::OpenAgentApp(card) => self.open_agent_app(card, tx),
            Command::OpenPullRequest { url, on } => self.open_pull_request(&url, on, tx),
            Command::OpenLink(link) => {
                self.open_link(link, tx);
            }
            Command::ClosePanel => self.close_panel(tx),
            Command::Show(route) => self.show_route(route),
            Command::ToggleShippingYard | Command::SyncLinear | Command::NewCard => {
                self.ask_screens(&command, tx)
            }
            Command::EditCardLabels(card) => self.open_sheet(Route::CardLabels, About::Card(card)),
            Command::SwitchCardThread(card) => {
                self.open_sheet(Route::CardThread, About::Card(card))
            }
            Command::LinkLinearIssue(card) => self.open_sheet(Route::CardTicket, About::Card(card)),
        }
    }

    /// Gives a command to the first screen that takes it.
    fn ask_screens(&mut self, command: &Command, tx: &mut Tx) {
        let taken = screens::ALL
            .iter()
            .any(|screen| (screen.on_command)(self, command, tx));
        if !taken {
            let toast = Toast::new(ToastTone::Info, "This build can't do that yet");
            self.show_toast(toast.dedup("not-built"), tx);
        }
    }

    fn with_updates(&mut self, tx: &mut Tx, act: impl FnOnce(&mut Updates)) -> bool {
        match &mut self.build.updates {
            Ok(updates) => {
                act(updates);
                true
            }
            Err(why) => {
                let why = why.to_string();
                self.warn(why, tx);
                false
            }
        }
    }

    fn show_updates(&mut self, tx: &mut Tx) {
        screens::settings::show_section(self, SettingsSection::Updates, tx);
        if !self.is_visible
            && let Some(handle) = &self.handle
        {
            handle.open();
        }
    }

    fn open_sheet(&mut self, route: Route, about: About) {
        self.sheet = Some(Sheet { route, about });
    }

    /// Where the sessions of the board on show run, which is where one to import is looked for.
    pub fn session_source(&self) -> ImportSource {
        let view = self.view();
        let board = view.as_ref().and_then(|view| self.board(view));
        match self.engine().map(|e| e.runtimes().interactive(board)) {
            Some(RuntimeKind::Rex) => ImportSource::Rex,
            Some(RuntimeKind::T3) | None => ImportSource::T3,
        }
    }

    /// The card goes into `column`, or where it fits.
    pub fn import(&mut self, source: ImportSource, column: Option<ColumnId>, tx: &mut Tx) {
        let open = move |app: &mut Self, _: &mut Tx| {
            let about = About::Import {
                source,
                board: app.selected,
                column,
            };
            app.open_sheet(Route::Import, about);
        };
        self.with_boards(open, tx);
    }

    /// A new session whose card goes into this column of the board on show.
    pub fn new_session_in(&mut self, column: ColumnId) {
        if let Some(board) = self.selected {
            self.open_sheet(Route::QuickTask, About::NewSession { board, column });
        }
    }

    /// A sheet that is about the board on show.
    fn on_board(&mut self, route: Route) {
        let about = self.selected.map_or(About::Nothing, About::Board);
        self.open_sheet(route, about);
    }

    fn find_agent(&mut self, text: Option<String>) {
        match &self.sheet {
            Some(sheet) if sheet.route == Route::Search && text.is_none() => self.sheet = None,
            // It waits while another sheet is up.
            Some(_) => {}
            None => {
                let about = text.map_or(About::Nothing, About::Text);
                self.open_sheet(Route::Search, about);
            }
        }
    }

    fn zoom(&mut self, step: ZoomStep) {
        #[expect(clippy::cast_possible_truncation, reason = "between 0.7 and 1.8")]
        let now = Zoom::new(self.ui().effective_zoom() as f32);
        let next = match step {
            ZoomStep::Bigger => now.zoomed_in(),
            ZoomStep::Smaller => now.zoomed_out(),
            ZoomStep::Actual => Zoom::ACTUAL,
        };
        self.quietly(UiCommand::Zoom(f64::from(next.get())));
    }

    fn change_appearance(
        &mut self,
        tx: &mut Tx,
        change: impl FnOnce(&mut clawban_store::settings::Appearance),
    ) {
        let mut appearance = self.settings().appearance.clone();
        change(&mut appearance);
        self.change(SettingsCommand::Appearance(Box::new(appearance)), tx);
        tx.set_color_scheme(super::views::color_scheme(self));
    }

    /// Goes on with `then`, without importing when there are no boards yet: they are opened off the UI thread first, with
    /// the first launch on show until then. While there can't be any boards, nothing happens.
    pub fn with_boards(
        &mut self,
        then: impl FnOnce(&mut Self, &mut Tx) + Send + 'static,
        tx: &mut Tx,
    ) {
        if self.engine().is_some() {
            then(self, tx);
            return;
        }
        let Phase::FirstLaunch { locked, .. } = &mut self.phase else {
            return;
        };
        // Without the lock on the folder, asking again does nothing.
        let Some(locked) = locked.take() else { return };
        let place = self.place.clone();
        let started = |app: &mut Self, started: Result<Box<Session>, StartupError>, tx: &mut Tx| {
            app.enter(match started {
                Ok(session) => Phase::Ready(session),
                Err(why) => Phase::Failed(why),
            });
            app.settle(tx);
            if app.engine().is_some() {
                then(app, tx);
            }
        };
        self.in_background(move || place.start(locked).map(Box::new), started, tx);
    }

    fn add_review_board(&mut self, preset: ReviewPreset, tx: &mut Tx) {
        let made = self.change(BoardCommand::AddReviewBoard(preset), tx);
        if let Some(Made::Board(board)) = made.map(|outcome| outcome.made) {
            self.act(Command::OpenBoard(board), tx);
        }
    }

    /// Puts a board on show, without the card that was open on another one.
    pub(super) fn select(&mut self, board: BoardId, tx: &mut Tx) {
        if self.selected == Some(board) {
            return;
        }
        let (from, to) = (self.selected, Some(board));
        if self
            .change(UiCommand::BoardSelected { from, to }, tx)
            .is_some()
        {
            self.selected = to;
            self.card = None;
        }
    }

    /// Opens a card on its board; `false` when it is gone.
    fn open_card(&mut self, card: CardId, tx: &mut Tx) -> bool {
        let Some(board) = self.view().and_then(|v| Some(v.card(card)?.board_id)) else {
            return false;
        };
        self.over = Over::Nothing;
        self.select(board, tx);
        self.change(UiCommand::CardSelected(card), tx);
        self.card = Some(card);
        true
    }

    /// Opens an agent's chat in its board's captain panel; `false` when it can't chat here.
    fn open_chat(&mut self, card: CardId, tx: &mut Tx) -> bool {
        let Some(engine) = self.engine() else {
            return false;
        };
        let board = engine.view().card(card).map(|c| c.board_id);
        let (Some(board), Ok(_)) = (board, engine.apply(UiCommand::OpenAgentChat(card))) else {
            return false;
        };
        self.over = Over::Nothing;
        self.select(board, tx);
        self.card = None;
        true
    }

    /// Opens the agent in T3 or Rex, or shows its card when it has nowhere to open. A finished run is seen then.
    fn open_agent_app(&mut self, card: CardId, tx: &mut Tx) {
        let Some(view) = self.view() else { return };
        let agent = view.card(card).and_then(|c| c.agent.clone());
        let Some(agent) = agent.filter(open::can_open) else {
            self.open_card(card, tx);
            return;
        };
        if agent.has_unread_finish(self.now()) {
            self.change(CardCommand::MarkFinishRead(card), tx);
        }
        let (Some(engine), true) = (self.engine().cloned(), self.opening.insert(card)) else {
            return;
        };
        let open = move || open::agent(&agent, &engine.runtimes(), engine.ports().opener.as_ref());
        let opened = move |app: &mut Self, said: Option<String>, tx: &mut Tx| {
            app.opening.remove(&card);
            if let Some(said) = said {
                app.warn(said, tx);
            }
        };
        self.in_background(open, opened, tx);
    }

    /// Does something that may take a while off the UI thread, and gives the app what came of it. Without a running app,
    /// as in tests, it is done here. Work that panics is written down, and `done` gets a [failure](AfterPanic). `false` when
    /// it couldn't be started, and `done` never hears.
    pub fn in_background<T: AfterPanic + Send + 'static>(
        &mut self,
        work: impl FnOnce() -> T + Send + 'static,
        done: impl FnOnce(&mut Self, T, &mut Tx) + Send + 'static,
        tx: &mut Tx,
    ) -> bool {
        match self.handle.clone() {
            Some(handle) => {
                let care = self.care();
                let started = (self.background)(Box::new(move || {
                    let made = care.once("work in the background", work);
                    let made = made.unwrap_or_else(T::after_panic);
                    handle.update(move |app, tx| done(app, made, tx));
                }));
                if let Err(why) = started {
                    self.warn(format!("Can't start a thread: {why}"), tx);
                    return false;
                }
            }
            None => done(self, work(), tx),
        }
        true
    }

    /// [`Self::apply`] for a change that [touches files](clawban_engine::command::Command::touches_files).
    pub fn apply_in_background(&mut self, command: impl Into<EngineCommand>, tx: &mut Tx) {
        let Some(engine) = self.engine().cloned() else {
            return;
        };
        let command = command.into();
        let done = |app: &mut Self, made: Result<Outcome, CommandError>, tx: &mut Tx| {
            if let Err(why) = made {
                app.warn(why.to_string(), tx);
            }
            app.settle(tx);
        };
        self.in_background(move || engine.apply(command), done, tx);
    }

    fn open_pull_request(&mut self, url: &str, on: PrSite, tx: &mut Tx) {
        let leads = |app: &Self| {
            let has_handler = app.outside.has_handler;
            match on {
                PrSite::GitHub => url.to_owned(),
                PrSite::Linear => {
                    let target = open::linear_target(&app.settings().links, &has_handler);
                    open::pull_request_in_linear(url, target, &has_handler)
                }
            }
        };
        self.open_web_link(url, leads, tx);
    }

    /// Opens a pull request where the user has them open.
    pub fn open_pull_request_by_settings(&mut self, url: &str, tx: &mut Tx) {
        let leads = |app: &Self| {
            open::pull_request_for(url, &app.settings().links, &app.outside.has_handler)
        };
        self.open_web_link(url, leads, tx);
    }

    /// Opens a link in what an agent or a ticket says: Clawban's own here, a pull request and a page of Linear where the
    /// user has them open, a thread in T3's app, and the rest in the browser.
    pub fn open_named_link(&mut self, link: &str, tx: &mut Tx) {
        if let Some(link) = DeepLink::parse(link) {
            self.run(Command::OpenLink(link), tx);
        } else if urls::app_url(link).is_some() {
            self.open_in_linear(None, link, tx);
        } else if open::is_t3(link) {
            let opener = self.engine().map(|engine| engine.ports().opener.clone());
            if let Some(why) = opener.and_then(|opener| open::t3_link(link, opener.as_ref())) {
                self.warn(why, tx);
            }
        } else {
            self.open_pull_request_by_settings(link, tx);
        }
    }

    /// Opens a link from outside Clawban, if it is a web address. `leads` says where the user has such links open, which
    /// may be an app. Every such link goes through here.
    pub fn open_web_link(&mut self, link: &str, leads: impl FnOnce(&Self) -> String, tx: &mut Tx) {
        if !open::is_web(link) {
            let toast = Toast::new(ToastTone::Warning, open::NOT_WEB);
            self.show_toast(toast.dedup("not-a-web-link"), tx);
            return;
        }
        let to = Openable::Url(leads(self));
        self.open_on_mac(&to, tx);
    }

    /// Opens what a link names; `false` when it is gone. Before there are boards, it waits for them. An open sheet stays
    /// open over it: an agent or a notification can open a link while the user is typing there.
    pub fn open_link(&mut self, link: DeepLink, tx: &mut Tx) -> bool {
        let Some(view) = self.view() else {
            self.pending = Some(link);
            return false;
        };
        let panel = |app: &mut Self, board: BoardId, edits: Vec<PanelEdit>, tx: &mut Tx| {
            app.over = Over::Nothing;
            app.select(board, tx);
            app.card = None;
            for edit in edits {
                app.change(UiCommand::Panel { board, edit }, tx);
            }
        };
        if !view.has_link(link) {
            let toast = Toast::new(ToastTone::Warning, "What that link opens is gone");
            self.show_toast(toast.dedup("gone"), tx);
            return false;
        }
        match link {
            DeepLink::Board(id) => {
                self.over = Over::Nothing;
                self.select(id, tx);
            }
            DeepLink::Captain(id) => {
                let edits = [PanelEdit::Select(None), PanelEdit::OpenOn(PanelTab::Chat)];
                panel(self, id, edits.into(), tx);
            }
            DeepLink::Inbox(id) => {
                panel(self, id, vec![PanelEdit::OpenOn(PanelTab::Inbox)], tx);
            }
            DeepLink::Card(id) => {
                self.open_card(id, tx);
            }
            DeepLink::AgentChat(id) => {
                if !self.open_chat(id, tx) {
                    self.open_card(id, tx);
                }
            }
            DeepLink::Mission(id) => {
                if let Some((board, mission)) = view.mission(id) {
                    let (board, is_started) = (board.id, mission.phase.is_started());
                    // Only one under way has a tab to switch to: a proposal or a closed one doesn't become the live one.
                    let select = (!is_started).then_some(PanelEdit::Select(Some(id)));
                    let edits = select
                        .into_iter()
                        .chain([PanelEdit::OpenOn(PanelTab::Chat)]);
                    panel(self, board, edits.collect(), tx);
                    if is_started {
                        self.switch_mission(board, Some(id), tx);
                    }
                }
            }
        }
        true
    }

    /// A notification of ours was clicked: opens what it is about and says why the user is there.
    pub fn land(&mut self, tap: &Tap, tx: &mut Tx) {
        let Some(view) = self.view() else {
            self.pending = tap.link;
            return;
        };
        let Some(link) = origin::destination(tap, &view) else {
            return;
        };
        if !self.open_link(link, tx) {
            return;
        }
        self.settle(tx);
        self.landing = Landing::of(tap, link, &view, self.now());
        if let (Phase::Ready(session), Some(sent)) = (&self.phase, tap.link)
            && let Some(notifier) = &session.notifier
        {
            notifier.clear_same(sent);
        }
    }

    /// The card the board points at, if it is on show.
    pub fn pointed_card(&self) -> Option<Spotlight> {
        Spotlight::target(self.landing.as_ref(), self.spotlight)
    }

    fn close_panel(&mut self, tx: &mut Tx) {
        if self.card.take().is_none()
            && let Some(board) = self.selected
        {
            let edit = PanelEdit::Open(false);
            self.change(UiCommand::Panel { board, edit }, tx);
        }
    }

    fn step(&mut self, back: bool, tx: &mut Tx) {
        let Some(view) = self.view() else { return };
        let resolve = |place: Place| place.resolve(&view);
        let place = if back {
            self.history.back(resolve)
        } else {
            self.history.forward(resolve)
        };
        if let Some(place) = place {
            self.show(place, tx);
        }
    }

    /// Puts a place back on show. What it does isn't a new place: it ends where the history already is.
    fn show(&mut self, place: Place, tx: &mut Tx) {
        let spot = place.captain.unwrap_or_default();
        // A Shipping Yard goes along to the next board. Close it first when it wasn't open there.
        if let Some(from) = self.selected.filter(|_| !spot.shipping_yard)
            && self.selected != place.board
            && CaptainSpot::on(&self.ui(), from).shipping_yard
        {
            let edit = PanelEdit::ShippingYard(false);
            self.change(UiCommand::Panel { board: from, edit }, tx);
        }
        if let Some(board) = place.board {
            self.select(board, tx);
            let now = CaptainSpot::on(&self.ui(), board);
            for command in spot.show(board, now) {
                self.change(command, tx);
            }
        }
        self.card = place.card;
        self.over = if place.bridge {
            Over::Bridge
        } else {
            Over::Nothing
        };
        // The landing's bar was about the visit that is left.
        self.landing = None;
    }

    /// ⌘V with no field in focus. `false` when the text is no reference, or something covers the board.
    pub fn paste(&mut self, text: &str, tx: &mut Tx) -> bool {
        let (Some(view), None, None) = (self.view(), &self.sheet, &self.dialog) else {
            return false;
        };
        let target = self.settings().links.sessions;
        let command = match paste::action(text, view.all_cards().iter(), target) {
            None => return false,
            Some(Pasted::Chat(card)) => Command::OpenAgent(card),
            Some(Pasted::Agent(card)) => Command::OpenAgentApp(card),
            Some(Pasted::Card(card)) => Command::OpenCard(card),
            Some(Pasted::Search(text)) => Command::FindAgent(Some(text)),
        };
        self.run(command, tx);
        true
    }

    /// The user answered a dialog with its main button.
    pub fn confirm(&mut self, tx: &mut Tx) {
        let Some(dialog) = self.dialog.take() else {
            return;
        };
        match dialog {
            Dialog::Section(section) => {
                let name = self.section_name.text.to_string();
                self.name_section(section, &name, tx);
            }
            Dialog::DeleteBoard(board) => {
                self.apply_in_background(BoardCommand::Delete(board), tx);
            }
            Dialog::CompleteBoard { board, reopen } => {
                self.change(BoardCommand::SetCompleted(board, !reopen), tx);
            }
            Dialog::NotLive(_) | Dialog::TookOver(_) => {}
        }
        self.settle(tx);
    }

    fn name_section(&mut self, section: Option<SectionId>, name: &str, tx: &mut Tx) {
        let name = name.trim().to_owned();
        if name.is_empty() {
            return;
        }
        let command = match section {
            Some(section) => SectionCommand::Rename { section, name },
            None => SectionCommand::Add { name },
        };
        self.change(command, tx);
    }

    /// Says no with the Mac's sound.
    #[allow(dead_code, reason = "S18's board refuses drops with it")]
    pub fn refuse(&self) {
        if let Some(engine) = self.engine() {
            engine.ports().sounds.play(Sound::Refused);
        }
    }

    /// What the button beside a service does.
    pub fn fix(&mut self, service: Service, tx: &mut Tx) {
        self.sidebar.integrations_open = false;
        self.run(Command::Settings(Some(service)), tx);
    }
}
