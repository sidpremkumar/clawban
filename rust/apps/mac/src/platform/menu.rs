//! The menu bar: every menu, item and shortcut as data, so a test can list them, and as Rune's menus.

use clawban_domain::yard;
use clawban_integrations::http::status::{Level, Service};
use clawban_kit::theme::{CLASSIC_ID, ThemeDefinition};
use clawban_kit::tokens::Zoom;
use clawban_store::settings::{AppearanceMode, SYNC_THEME};
use rune::{MenuItem, Shortcut, Tx};

use crate::screens;
use crate::shell::command::{Command, ZoomStep};
use crate::shell::state::{self, AppState};

/// One line of a menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// `None`: Clawban's own menu.
    pub menu: Option<&'static str>,
    pub title: String,
    pub keys: Option<&'static str>,
    pub enabled: bool,
    pub checked: Option<bool>,
    pub does: Does,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Does {
    Run(Command),
    Separate,
    Open(Vec<Entry>),
}

impl Entry {
    fn new(menu: &'static str, title: impl Into<String>, does: Does) -> Self {
        Self {
            menu: Some(menu),
            title: title.into(),
            keys: None,
            enabled: true,
            checked: None,
            does,
        }
    }

    fn run(menu: &'static str, title: impl Into<String>, command: Command) -> Self {
        Self::new(menu, title, Does::Run(command))
    }

    fn separator(menu: &'static str) -> Self {
        Self::new(menu, "", Does::Separate)
    }

    const fn app(mut self) -> Self {
        self.menu = None;
        self
    }

    const fn keys(mut self, keys: &'static str) -> Self {
        self.keys = Some(keys);
        self
    }

    const fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    const fn checked(mut self, checked: bool) -> Self {
        self.checked = Some(checked);
        self
    }

    fn item(&self) -> MenuItem<AppState> {
        let item = match &self.does {
            Does::Separate => MenuItem::separator(),
            Does::Open(entries) => MenuItem::submenu(&self.title, entries.iter().map(Self::item)),
            Does::Run(command) => {
                let command = command.clone();
                MenuItem::with_action(&self.title, move |app: &mut AppState, tx: &mut Tx| {
                    app.run(command.clone(), tx);
                })
            }
        };
        let mut item = item.id(self.id()).enabled(self.enabled);
        if let Some(checked) = self.checked {
            item = item.checked(checked);
        }
        // A test reads every shortcut.
        if let Some(keys) = self.keys.and_then(|keys| keys.parse::<Shortcut>().ok()) {
            item = item.key_equivalent(keys);
        }
        item
    }

    fn id(&self) -> String {
        format!("{}/{}", self.menu.unwrap_or("Clawban"), self.title)
    }
}

/// The menus as Rune takes them.
pub fn items(entries: &[Entry]) -> Vec<MenuItem<AppState>> {
    let placed = entries.iter().enumerate().map(|(n, entry)| {
        let mut item = entry.item();
        if entry.does == Does::Separate {
            item = item.id(format!("{}/{n}", entry.menu.unwrap_or("Clawban")));
        }
        match entry.menu {
            Some(menu) => item.menu(menu),
            None => item,
        }
    });
    placed.collect()
}

pub fn entries(app: &AppState) -> Vec<Entry> {
    let mut entries = Vec::from(clawban(app));
    entries.extend(file(app));
    entries.extend(view(app));
    entries.extend(board(app));
    if app.place.is_demo() {
        entries.extend(
            screens::ALL
                .iter()
                .map(|screen| Entry::run("Screens", screen.title, Command::Show(screen.route))),
        );
    }
    entries.push(Entry::run(HELP, "Getting Started", Command::GettingStarted));
    entries.push(Entry::run(HELP, "Diagnostics", Command::Diagnostics));
    entries
}

const FILE: &str = "File";
const VIEW: &str = "View";
const BOARD: &str = "Board";
const HELP: &str = "Help";

fn clawban(app: &AppState) -> [Entry; 5] {
    let can_update = app.build.updates.is_ok();
    let run = |title: &str, command| Entry::run("", title, command).app();
    [
        run("Check for Updates…", Command::CheckForUpdates).enabled(can_update),
        run("Restart to Update", Command::InstallUpdate).enabled(can_update),
        run("Switch Between Beta and Stable", Command::SwitchUpdateTrack).enabled(can_update),
        Entry::separator("").app(),
        run("Settings…", Command::Settings(None)).keys("mod+comma"),
    ]
}

fn file(app: &AppState) -> [Entry; 5] {
    let has_rex = app
        .engine()
        .is_some_and(|engine| engine.runtimes().rex_enabled);
    let (new, import) = if has_rex {
        ("New Agent Session or Board…", "Import Agent Session…")
    } else {
        ("New T3 Session or Board…", "Import T3 Session…")
    };
    [
        Entry::run(FILE, "New Board…", Command::NewBoard).keys("shift+mod+n"),
        Entry::run(FILE, new, Command::NewTask).keys("mod+n"),
        Entry::run(FILE, import, Command::ImportSession).keys("shift+mod+t"),
        Entry::run(FILE, "New Card", Command::NewCard).keys("alt+mod+n"),
        Entry::run(FILE, "Import Linear Issue…", Command::ImportLinearIssue).keys("shift+mod+i"),
    ]
}

fn view(app: &AppState) -> [Entry; 7] {
    #[expect(clippy::cast_possible_truncation, reason = "between 0.7 and 1.8")]
    let zoom = Zoom::new(app.ui().effective_zoom() as f32);
    let run = |title: &str, step| Entry::run(VIEW, title, Command::Zoom(step));
    [
        run("Make Text Bigger", ZoomStep::Bigger)
            .keys("mod+plus")
            .enabled(zoom.zoomed_in() != zoom),
        run("Make Text Smaller", ZoomStep::Smaller)
            .keys("mod+minus")
            .enabled(zoom.zoomed_out() != zoom),
        run("Actual Size", ZoomStep::Actual)
            .keys("mod+0")
            .enabled(zoom != Zoom::ACTUAL),
        Entry::separator(VIEW),
        Entry::new(VIEW, "Theme", Does::Open(themes(app))),
        Entry::separator(VIEW),
        Entry::run(VIEW, "Toggle Sidebar", Command::ToggleSidebar).keys("mod+b"),
    ]
}

fn themes(app: &AppState) -> Vec<Entry> {
    let settings = app.settings();
    let chosen = &settings.appearance.theme;
    let theme = |id: &str, name: &str| {
        Entry::run(VIEW, name, Command::Theme(id.to_owned())).checked(chosen == id)
    };
    let mut entries = vec![
        theme(SYNC_THEME, "Sync with T3 Code"),
        Entry::separator(VIEW),
        theme(CLASSIC_ID, "Clawban Classic"),
    ];
    let built_in = ThemeDefinition::built_in();
    entries.extend(built_in.iter().map(|t| theme(&t.id, &t.name)));
    if state::has_both_appearances(chosen) {
        entries.push(Entry::separator(VIEW));
        let modes = [
            (AppearanceMode::System, "System"),
            (AppearanceMode::Dark, "Dark"),
            (AppearanceMode::Light, "Light"),
        ];
        entries.extend(modes.map(|(mode, name)| {
            let is_chosen = settings.appearance.mode == mode;
            Entry::run(VIEW, name, Command::Appearance(mode)).checked(is_chosen)
        }));
    }
    entries
}

fn board(app: &AppState) -> [Entry; 9] {
    let linear = app
        .integrations
        .iter()
        .find(|s| s.service == Service::Linear);
    let has_linear = linear.is_some_and(|s| !matches!(s.level, Level::Off | Level::NeedsSetup));
    let run = |title: &str, command| Entry::run(BOARD, title, command);
    [
        run("Back", Command::Back).keys("mod+["),
        run("Forward", Command::Forward).keys("mod+]"),
        Entry::separator(BOARD),
        run("The Bridge", Command::ToggleBridge).keys("shift+mod+b"),
        run(yard::TITLE, Command::ToggleShippingYard)
            .keys("alt+mod+y")
            .enabled(app.yard_board().is_some()),
        run("Find Agent…", Command::FindAgent(None)).keys("mod+k"),
        Entry::separator(BOARD),
        run("Sync with Linear", Command::SyncLinear)
            .keys("mod+r")
            .enabled(has_linear),
        run("Board Settings…", Command::BoardSettings(None)).keys("shift+mod+comma"),
    ]
}
