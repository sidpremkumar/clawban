//! The app as a whole on the demo's boards: links, menus, history, the sidebar by keyboard, and what it writes.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use clawban_domain::agent_runtime::{RuntimeKind, SettleRequest};
use clawban_domain::board::link::DeepLink;
use clawban_domain::board::review::ReviewPreset;
use clawban_domain::card::agent::{AgentStatus, CardAgent};
use clawban_domain::ids::{CardId, MissionId, ThreadId};
use clawban_engine::command::{BoardCommand, Made, PanelEdit, SettingsCommand, UiCommand};
use clawban_engine::outbound::live::ShippedApp;
use clawban_engine::ports::Openable;
use clawban_store::lock::LockError;
use clawban_store::settings::ui_state::PanelTab;
use clawban_store::store::Store;
use clawban_store::workspace::Origin;
use rune::{Key, Mods, Shortcut};

use super::command::{Command, PrSite, ZoomStep};
use super::dialogs::Dialog;
use super::history::{self, CaptainSpot};
use super::origin::Tap;
use super::route::{About, ImportSource, Over, Route};
use super::state::{AppState, Phase};
use crate::platform::links;
use crate::platform::menu::{Does, Entry, entries};
use crate::screens::bridge::tests::{focus, settle, type_text};
use crate::startup::{Found, ImportRefused, Place, Session, StartupError};
use crate::testing::{Rig, app_at};

const NONE: Mods = Mods {
    shift: false,
    cmd: false,
    alt: false,
    ctrl: false,
    logo: false,
};

fn card_that(rig: &Rig, fits: impl Fn(&clawban_domain::card::Card) -> bool) -> CardId {
    let view = rig.app().view().unwrap();
    let card = view.all_cards().iter().find(|card| fits(card));
    card.expect("the demo has such a card").id
}

fn open(rig: &mut Rig, link: &str) {
    let link = links::parse(link).unwrap_or_else(|| panic!("{link} names nothing"));
    rig.run(Command::OpenLink(link));
}

// Links

#[test]
fn each_form_of_link_opens_its_place() {
    let mut rig = Rig::new();
    let board = rig.board("Trailhead");
    let view = rig.app().view().unwrap();
    let mission = view.missions_on(board).first().unwrap().id;
    let chatting = card_that(&rig, |c| c.agent.as_ref().is_some_and(|a| a.can_chat()));
    let chores = rig.board("Chores");
    let card = view.cards_on(chores).next().unwrap().id;

    let forms = [
        (format!("board/{chores}"), chores, None),
        (format!("board/{board}/mate"), board, Some(Route::Captain)),
        (format!("board/{board}/inbox"), board, Some(Route::Inbox)),
        (format!("board/{board}/master"), board, Some(Route::Captain)),
        (format!("card/{card}"), chores, Some(Route::Card)),
        (format!("mission/{mission}"), board, Some(Route::Missions)),
        (format!("card/{chatting}/chat"), board, Some(Route::Captain)),
    ];
    for (path, on, panel) in forms {
        rig.run(Command::ToggleBridge);
        open(&mut rig, &format!("clawban://{path}"));
        let app = rig.app();
        assert_eq!(app.over, Over::Nothing, "{path}");
        assert_eq!(app.selected, Some(on), "{path}");
        assert_eq!(app.panel_route(), panel, "{path}");
    }
    let ui = rig.app().ui();
    let panel = &ui.boards.captain_panels[&board];
    assert_eq!(
        (panel.agent_card, panel.tab),
        (Some(chatting), PanelTab::Chat)
    );
}

#[test]
fn a_link_to_what_is_gone_says_so_and_stays() {
    let mut rig = Rig::new();
    let before = rig.app().here();
    open(
        &mut rig,
        "clawban://card/0B5E4C0A-7C3B-4B52-9A59-6B1C6B1F3A11",
    );
    assert_eq!(rig.app().here(), before);
    assert!(rig.says("What that link opens is gone"));
}

#[test]
fn a_link_before_there_are_boards_waits_for_them() {
    let folder = tempfile::tempdir().unwrap();
    let place = Place::demo(folder.path()).unwrap();
    let app = app_at(place, Phase::Importing);
    let mut rig = Rig::with(app, folder);
    let other = Rig::new();
    let link = DeepLink::Captain(other.board("Trailhead"));
    rig.run(Command::OpenLink(link));
    assert_eq!(rig.app().pending, Some(link));
    rig.update(AppState::open_again);
    assert_eq!(rig.app().selected, Some(rig.board("Trailhead")));
    assert_eq!(rig.app().panel_route(), Some(Route::Captain));
}

#[test]
fn a_clicked_notification_lands_with_a_bar_that_says_why() {
    let mut rig = Rig::new();
    let board = rig.board("Trailhead");
    let tap = Tap {
        title: "Captain has news".to_owned(),
        link: Some(DeepLink::Captain(board)),
        card: None,
    };
    rig.update(|app, tx| app.land(&tap, tx));
    assert_eq!(rig.app().selected, Some(board));
    assert!(rig.app().landing.is_some());
    rig.click("landing-dismiss");
    assert!(rig.app().landing.is_none());
}

#[test]
fn an_open_session_sheet_keeps_its_draft_under_every_kind_of_link() {
    let mut rig = Rig::new();
    let trailhead = rig.board("Trailhead");
    let chores = rig.board("Chores");
    let view = rig.app().view().unwrap();
    let card = view.cards_on(chores).next().unwrap().id;
    let mission = view.missions_on(trailhead).first().unwrap().id;
    let own = tempfile::tempdir().unwrap();
    let report = own.path().join("report.txt");
    std::fs::write(&report, "snow").unwrap();
    let add = BoardCommand::AddReviewBoard(ReviewPreset::Mine);
    let mut review = None;
    rig.update(|app, tx| review = app.apply(add, tx).map(|outcome| outcome.made));
    let Some(Made::Board(review)) = review else {
        panic!("no board was made");
    };
    rig.run(Command::OpenBoard(trailhead));
    rig.run(Command::ToggleBridge);
    rig.run(Command::NewTask);
    settle(&mut rig);
    type_text(&mut rig, "Show the");
    rig.update(|app, tx| app.attach_files(vec![report], tx));
    let sheet = rig.app().sheet.clone();
    let copy = rig.app().new_session().unwrap().files[0].path.clone();

    let is_kept = |rig: &mut Rig, how: &str| {
        // What left the window has let go of what it had by now.
        settle(rig);
        assert_eq!(rig.app().sheet, sheet, "{how}");
        assert_eq!(rig.app().new_session().unwrap().files.len(), 1, "{how}");
        assert_eq!(std::fs::read_to_string(&copy).unwrap(), "snow", "{how}");
        assert_eq!(focus(rig), "composer", "{how}: typing goes on in the sheet");
    };
    // `clawban_open`, which every agent has.
    rig.update(|app, tx| app.open_for_agent(DeepLink::Card(card), tx));
    is_kept(&mut rig, "an agent's card");
    assert_eq!(rig.app().selected, Some(chores));
    assert_eq!(rig.app().card, Some(card));

    let links = [
        format!("board/{review}"),
        format!("board/{trailhead}"),
        format!("board/{trailhead}/mate"),
        format!("board/{trailhead}/inbox"),
        format!("mission/{mission}"),
        format!("card/{card}"),
        format!("card/{card}/chat"),
    ];
    for path in links {
        let link = format!("clawban://{path}");
        rig.update(|app, tx| crate::app::open_url(app, &link, tx));
        is_kept(&mut rig, &link);
    }

    let tap = Tap {
        title: "Captain has news".to_owned(),
        link: Some(DeepLink::Captain(trailhead)),
        card: None,
    };
    rig.update(|app, tx| app.land(&tap, tx));
    is_kept(&mut rig, "a notification");
    assert_eq!(rig.app().selected, Some(trailhead));
    assert!(rig.app().landing.is_some());

    type_text(&mut rig, " snow depth");
    let new = rig.app().new_session().unwrap();
    assert_eq!(new.draft.markdown(), "Show the snow depth");
    assert_eq!(new.board, Some(trailhead), "the board it was opened for");
}

#[test]
fn only_a_sheet_with_something_in_it_has_a_draft() {
    let mut rig = Rig::new();
    let has_draft = |rig: &Rig| rig.app().has_open_draft();
    assert!(!has_draft(&rig));
    for sheet in [
        Command::NewTask,
        Command::FindAgent(None),
        Command::Settings(None),
    ] {
        let name = format!("{sheet:?}");
        rig.run(sheet);
        assert!(rig.app().sheet.is_some());
        assert!(!has_draft(&rig), "{name}");
        rig.update(|app, _| app.sheet = None);
    }
    rig.run(Command::NewTask);
    let own = tempfile::tempdir().unwrap();
    let report = own.path().join("report.txt");
    std::fs::write(&report, "snow").unwrap();
    rig.update(|app, tx| app.attach_files(vec![report], tx));
    assert!(has_draft(&rig), "a file alone is a draft too");
    rig.click("close-sheet");
    assert!(!has_draft(&rig));
    rig.run(Command::NewBoard);
    assert!(has_draft(&rig), "a board's form is saved by its button");
}

// Menus

fn listed(app: &AppState) -> Vec<(&'static str, String, Option<&'static str>)> {
    let entries = entries(app).into_iter();
    entries
        .filter(|e| e.does != Does::Separate && e.menu != Some("Screens"))
        .map(|e| (e.menu.unwrap_or("Clawban"), e.title, e.keys))
        .collect()
}

#[test]
fn the_menus_have_every_command_with_its_shortcut() {
    let rig = Rig::new();
    let expected = [
        ("Clawban", "Check for Updates…", None),
        ("Clawban", "Restart to Update", None),
        ("Clawban", "Switch Between Beta and Stable", None),
        ("Clawban", "Settings…", Some("mod+comma")),
        ("File", "New Board…", Some("shift+mod+n")),
        ("File", "New T3 Session or Board…", Some("mod+n")),
        ("File", "Import T3 Session…", Some("shift+mod+t")),
        ("File", "New Card", Some("alt+mod+n")),
        ("File", "Import Linear Issue…", Some("shift+mod+i")),
        ("View", "Make Text Bigger", Some("mod+plus")),
        ("View", "Make Text Smaller", Some("mod+minus")),
        ("View", "Actual Size", Some("mod+0")),
        ("View", "Theme", None),
        ("View", "Toggle Sidebar", Some("mod+b")),
        ("Board", "Back", Some("mod+[")),
        ("Board", "Forward", Some("mod+]")),
        ("Board", "The Bridge", Some("shift+mod+b")),
        ("Board", "Shipping Yard", Some("alt+mod+y")),
        ("Board", "Find Agent…", Some("mod+k")),
        ("Board", "Sync with Linear", Some("mod+r")),
        ("Board", "Board Settings…", Some("shift+mod+comma")),
        ("Help", "Getting Started", None),
        ("Help", "Diagnostics", None),
    ];
    let listed = listed(rig.app());
    let listed: Vec<_> = listed
        .iter()
        .map(|(m, t, k)| (*m, t.as_str(), *k))
        .collect();
    assert_eq!(listed, expected);

    let keys: Vec<_> = expected.iter().filter_map(|(_, _, keys)| *keys).collect();
    for key in &keys {
        assert!(key.parse::<Shortcut>().is_ok(), "{key}");
    }
    let different: BTreeSet<_> = keys.iter().collect();
    assert_eq!(different.len(), keys.len(), "each shortcut does one thing");
}

/// Runs a menu's item, as choosing it does.
fn choose(rig: &mut Rig, title: &str) {
    let entry = entries(rig.app()).into_iter().find(|e| e.title == title);
    let Some(Entry {
        does: Does::Run(command),
        enabled: true,
        ..
    }) = entry
    else {
        panic!("`{title}` can't be chosen");
    };
    rig.run(command);
}

#[test]
fn menu_items_open_their_screens() {
    let chores = |rig: &Rig| About::Board(rig.board("Chores"));
    let import = |source| About::Import {
        source,
        board: Rig::new().app().selected,
        column: None,
    };
    let sheets = [
        ("Settings…", Route::Settings, None),
        ("New Board…", Route::BoardSettings, Some(About::NewBoard)),
        (
            "New T3 Session or Board…",
            Route::QuickTask,
            Some(chores(&Rig::new())),
        ),
        (
            "Import T3 Session…",
            Route::Import,
            Some(import(ImportSource::T3)),
        ),
        (
            "Import Linear Issue…",
            Route::Import,
            Some(import(ImportSource::Linear)),
        ),
        ("Find Agent…", Route::Search, None),
        (
            "Board Settings…",
            Route::BoardSettings,
            Some(chores(&Rig::new())),
        ),
        ("Getting Started", Route::Tour, None),
    ];
    let mut rig = Rig::new();
    for (title, route, about) in sheets {
        choose(&mut rig, title);
        let sheet = rig.app().sheet.clone().unwrap();
        assert_eq!(sheet.route, route, "{title}");
        assert_eq!(sheet.about, about.unwrap_or_default(), "{title}");
        rig.click("close-sheet");
        assert_eq!(rig.app().sheet, None, "{title}");
    }
    choose(&mut rig, "The Bridge");
    assert_eq!(rig.app().main_route(), Some(Route::Bridge));
    choose(&mut rig, "The Bridge");
    assert_eq!(rig.app().main_route(), Some(Route::Board));
    choose(&mut rig, "Diagnostics");
    assert_eq!(rig.app().main_route(), Some(Route::Diagnostics));
    choose(&mut rig, "Toggle Sidebar");
    assert!(!rig.app().sidebar_shown);
}

#[test]
fn a_session_is_imported_from_where_the_board_runs_its_agents() {
    let mut rig = Rig::new();
    let mut rex = rig.app().settings().rex.clone();
    rex.enabled = true;
    rig.update(move |app, tx| {
        app.apply(SettingsCommand::Rex(Box::new(rex)), tx);
    });
    // Trailhead has a T3 project; Chores has nothing yet, so its first session runs in Rex.
    let sources = [
        ("Trailhead", ImportSource::T3),
        ("Chores", ImportSource::Rex),
    ];
    for (board, source) in sources {
        rig.run(Command::OpenBoard(rig.board(board)));
        choose(&mut rig, "Import Agent Session…");
        let sheet = rig.app().sheet.clone().unwrap();
        let about = About::Import {
            source,
            board: Some(rig.board(board)),
            column: None,
        };
        assert_eq!(sheet.about, about, "{board}");
        rig.click("close-sheet");
    }
}

#[test]
fn what_no_screen_answers_yet_says_so() {
    let mut rig = Rig::new();
    rig.run(Command::Diagnostics);
    rig.run(Command::NewCard);
    assert!(rig.says("This build can't do that yet"));
}

#[test]
fn the_text_grows_until_its_menu_item_is_off() {
    let mut rig = Rig::new();
    let is_on = |rig: &Rig, title: &str| {
        let entries = entries(rig.app());
        entries.iter().any(|e| e.title == title && e.enabled)
    };
    assert!(!is_on(&rig, "Actual Size"));
    for _ in 0..8 {
        choose(&mut rig, "Make Text Bigger");
    }
    assert!(!is_on(&rig, "Make Text Bigger"));
    assert!((rig.app().ui().effective_zoom() - 1.8).abs() < 0.001);
    rig.run(Command::Zoom(ZoomStep::Actual));
    assert!((rig.app().ui().effective_zoom() - 1.0).abs() < 0.001);
}

/// The themes that are checked in the menu, and whether it offers light and dark.
fn theme_menu(rig: &Rig) -> (Vec<String>, bool) {
    let menu = entries(rig.app());
    let theme = menu.iter().find(|e| e.title == "Theme").unwrap();
    let Does::Open(items) = &theme.does else {
        panic!("the themes are a submenu");
    };
    let mode = |e: &&Entry| matches!(&e.does, Does::Run(Command::Appearance(_)));
    let themes = items.iter().filter(|e| !mode(e) && e.checked == Some(true));
    let themes = themes.map(|e| e.title.clone()).collect();
    (themes, items.iter().any(|e| mode(&e)))
}

#[test]
fn a_theme_from_the_menu_colours_the_window() {
    let mut rig = Rig::new();
    let before = rig.app().theme().p.canvas;
    rig.run(Command::Theme("clawban-classic".to_owned()));
    assert_ne!(rig.app().theme().p.canvas, before);
    // Classic is dark only.
    assert_eq!(
        theme_menu(&rig),
        (vec!["Clawban Classic".to_owned()], false)
    );
    rig.run(Command::Theme("iris".to_owned()));
    assert!(theme_menu(&rig).1);
    // T3 Code says which side shows.
    rig.run(Command::Theme("sync".to_owned()));
    assert_eq!(
        theme_menu(&rig),
        (vec!["Sync with T3 Code".to_owned()], false)
    );
}

// History

#[test]
fn back_and_forward_go_through_where_the_user_was() {
    let mut rig = Rig::new();
    let (chores, trailhead) = (rig.board("Chores"), rig.board("Trailhead"));
    assert!(!rig.app().history.can_go_back());
    rig.run(Command::OpenBoard(trailhead));
    rig.run(Command::ToggleBridge);
    choose(&mut rig, "Back");
    assert_eq!(
        (rig.app().selected, rig.app().over),
        (Some(trailhead), Over::Nothing)
    );
    choose(&mut rig, "Back");
    assert_eq!(rig.app().selected, Some(chores));
    assert!(!rig.app().history.can_go_back());
    choose(&mut rig, "Forward");
    choose(&mut rig, "Forward");
    assert_eq!(rig.app().over, Over::Bridge);
    assert!(!rig.app().history.can_go_forward());
}

#[test]
fn going_back_to_a_chat_opens_it_and_leaves_an_open_one_as_it_is() {
    let rig = Rig::new();
    let board = rig.board("Trailhead");
    let spot = CaptainSpot {
        crew_open: true,
        ..CaptainSpot::default()
    };
    let on = |rig: &Rig| CaptainSpot::on(&rig.app().ui(), board);
    let show = |rig: &Rig, spot: CaptainSpot| {
        for command in spot.show(board, on(rig)) {
            rig.app().quietly(command);
        }
    };
    let is_open = |rig: &Rig| rig.app().ui().boards.captain_panels[&board].open;
    show(&rig, spot);
    assert!(
        on(&rig).crew_open && is_open(&rig),
        "a chat that wasn't on show is opened"
    );
    let edit = PanelEdit::Open(false);
    rig.app().quietly(UiCommand::Panel { board, edit });
    show(&rig, spot);
    assert!(!is_open(&rig), "the same chat leaves a closed panel closed");
    let yard = CaptainSpot {
        shipping_yard: true,
        ..CaptainSpot::default()
    };
    show(&rig, yard);
    assert_eq!(on(&rig), yard);
}

#[test]
fn a_mission_that_is_gone_comes_to_the_boards_own_chat() {
    let rig = Rig::new();
    let place = history::Place {
        board: Some(rig.board("Chores")),
        captain: Some(CaptainSpot {
            mission: Some(MissionId::from_bytes([9; 16])),
            agent_card: Some(CardId::from_bytes([9; 16])),
            shipping_yard: true,
            crew_open: false,
        }),
        ..history::Place::default()
    };
    let resolved = place.resolve(&rig.app().view().unwrap()).unwrap();
    assert_eq!(resolved.captain, Some(CaptainSpot::default()));
}

#[test]
fn back_from_a_shipping_yard_closes_it_and_forward_opens_it_again() {
    let mut rig = Rig::new();
    let (chores, trailhead) = (rig.board("Chores"), rig.board("Trailhead"));
    let has_yard = |rig: &Rig, board| CaptainSpot::on(&rig.app().ui(), board).shipping_yard;
    rig.run(Command::OpenBoard(trailhead));
    let edit = PanelEdit::ShippingYard(true);
    rig.update(|app, tx| {
        app.apply(
            UiCommand::Panel {
                board: trailhead,
                edit,
            },
            tx,
        );
    });
    assert_eq!(rig.app().main_route(), Some(Route::Yard));
    rig.run(Command::Back);
    if rig.app().selected == Some(trailhead) {
        rig.run(Command::Back);
    }
    assert_eq!(rig.app().selected, Some(chores));
    assert!(!has_yard(&rig, chores) && !has_yard(&rig, trailhead));
    while rig.app().history.can_go_forward() {
        rig.run(Command::Forward);
    }
    assert_eq!(rig.app().main_route(), Some(Route::Yard));
    assert!(!has_yard(&rig, chores));
}

// The sidebar and the toolbar

#[test]
fn a_click_on_a_board_shows_it() {
    let mut rig = Rig::new();
    let board = rig.board("Trailhead");
    rig.click(&format!("board-{board}"));
    assert_eq!(rig.app().selected, Some(board));
}

#[test]
fn a_completed_board_has_a_check_in_its_row() {
    let mut rig = Rig::new();
    let board = rig.board("Trailhead");
    let other = rig
        .app()
        .view()
        .unwrap()
        .boards()
        .iter()
        .map(|b| b.id)
        .find(|id| *id != board);
    // The title of the window has the board's icon too.
    rig.update(|app, tx| app.select(other.unwrap(), tx));
    let mut collapsed = rig.app().ui().collapsed;
    collapsed.completed_boards = false;
    rig.update(|app, tx| {
        app.apply(UiCommand::Collapsed(collapsed), tx);
    });
    for is_completed in [true, false] {
        rig.update(|app, tx| {
            app.change(BoardCommand::SetCompleted(board, is_completed), tx);
        });
        assert_eq!(rig.says("✅"), is_completed);
    }
}

#[test]
fn an_agent_to_review_opens_its_pull_request() {
    let mut rig = Rig::new();
    let card = card_that(&rig, |c| c.title.starts_with("Export button"));
    rig.click(&format!("agent-{card}"));
    let opened = rig.fakes().opener.opened();
    let [Openable::Url(url)] = &opened[..] else {
        panic!("one link opens, not {opened:?}");
    };
    assert!(url.contains("linear"), "{url}");
    let on = PrSite::GitHub;
    let url = "https://github.com/acme/widgets/pull/42".to_owned();
    rig.run(Command::OpenPullRequest {
        url: url.clone(),
        on,
    });
    assert_eq!(
        rig.fakes().opener.opened().last(),
        Some(&Openable::Url(url))
    );
}

/// Tabs through the window and returns the key of everything that had the focus, in order.
fn tab_through(rig: &mut Rig) -> Vec<String> {
    let mut visited = Vec::new();
    for _ in 0..80 {
        rig.key(Key::Tab, NONE);
        let elements = rig.rt.elements();
        let Some(focused) = elements.iter().find(|e| e.focused) else {
            continue;
        };
        let key = focused.key.clone().unwrap_or_else(|| focused.path.clone());
        if visited.contains(&key) {
            break;
        }
        visited.push(key);
    }
    visited
}

#[test]
fn everything_in_the_sidebar_and_toolbar_is_reached_with_tab() {
    let mut rig = Rig::new();
    rig.run(Command::ToggleBridge);
    let visited = tab_through(&mut rig);
    let elements = rig.rt.elements();
    let controls = elements.iter().filter(|e| e.focusable && !e.disabled);
    let group = |path: &str| path.rsplit_once('/').map(|(group, _)| group.to_owned());
    for control in controls.clone() {
        let key = control.key.as_ref().unwrap_or(&control.path);
        // Tab reaches one of a group's choices, and the arrow keys the others.
        let is_choice = ["option", "radio", "tab"].contains(&control.role);
        let is_reached = controls.clone().any(|other| {
            let is_it = other.path == control.path;
            let is_beside = is_choice
                && other.role == control.role
                && group(&other.path) == group(&control.path);
            (is_it || is_beside) && visited.contains(other.key.as_ref().unwrap_or(&other.path))
        });
        assert!(is_reached, "Tab never reaches {key}: {visited:?}");
        let name = control.accessible_name.as_deref().unwrap_or_default();
        assert!(!name.is_empty(), "VoiceOver has no name for {key}");
    }
    let board = format!("board-{}", rig.board("Trailhead"));
    for wanted in [
        "back",
        "new",
        "bridge",
        &board,
        "toggle-sidebar",
        "find-agent",
        "integrations",
    ] {
        assert!(
            visited.iter().any(|key| key == wanted),
            "no {wanted} in {visited:?}"
        );
    }
}

#[test]
fn return_opens_the_board_that_has_the_focus() {
    let mut rig = Rig::new();
    let board = rig.board("Trailhead");
    let key = format!("board-{board}");
    rig.update(move |_, tx| tx.focus(key, true));
    rig.key(Key::Enter, NONE);
    assert_eq!(rig.app().selected, Some(board));
}

#[test]
fn a_board_is_renamed_in_its_row() {
    let mut rig = Rig::new();
    let board = rig.board("Chores");
    rig.update(move |app, tx| app.rename_board(board, tx));
    for letter in "Home".chars() {
        rig.key(Key::Text(letter.to_string()), NONE);
    }
    rig.key(Key::Enter, NONE);
    let view = rig.app().view().unwrap();
    assert_eq!(view.board(board).unwrap().name, "Home");
}

#[test]
fn a_section_is_named_in_a_dialog_and_a_board_deleted_after_one() {
    let mut rig = Rig::new();
    rig.run(Command::NewSection);
    rig.update(|app, _| app.section_name = rune::TextEdit::new(" Work "));
    rig.click("dialog-confirm");
    let view = rig.app().view().unwrap();
    assert_eq!(view.sections()[0].name, "Work");

    let board = rig.board("Chores");
    rig.update(move |app, _| app.dialog = Some(Dialog::DeleteBoard(board)));
    rig.click("dialog-cancel");
    assert!(rig.app().view().unwrap().board(board).is_some());
    rig.update(move |app, _| app.dialog = Some(Dialog::DeleteBoard(board)));
    rig.click("dialog-confirm");
    assert!(rig.app().view().unwrap().board(board).is_none());
    assert_eq!(rig.app().selected, Some(rig.board("Trailhead")));
}

#[test]
fn a_card_is_added_from_the_menu_bar() {
    let mut rig = Rig::new();
    rig.update(|app, tx| {
        app.quick_add.type_title(" Water the plants ");
        app.quick_add(tx);
    });
    let card = card_that(&rig, |c| c.title == "Water the plants");
    let view = rig.app().view().unwrap();
    assert_eq!(view.card(card).unwrap().board_id, rig.board("Chores"));
}

// First launch, and what can go wrong

/// A home folder with the shipped app's own in it, which nothing may touch.
struct Home {
    folder: tempfile::TempDir,
}

const STORE: &[u8] =
    include_bytes!("../../../../crates/clawban-store/tests/fixtures/demo-store.json");

impl Home {
    fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        let home = Self { folder };
        std::fs::create_dir_all(home.shipped()).unwrap();
        std::fs::write(home.shipped().join("store.json"), STORE).unwrap();
        home
    }

    fn path(&self) -> PathBuf {
        self.folder.path().canonicalize().unwrap()
    }

    fn shipped(&self) -> PathBuf {
        self.path().join("Library/Application Support/Clawban")
    }

    fn place(&self) -> Place {
        let mut place = Place::real(None, &self.path(), false).unwrap();
        // The Mac's own agents and keys are left alone.
        place.ports = Place::demo(&self.path()).unwrap().ports;
        place
    }

    /// The same as [`Self::place`], but without the demo's boards on the first start.
    fn place_without_boards(&self) -> Place {
        Place::real(None, &self.path(), false).unwrap()
    }

    fn files(&self) -> Vec<PathBuf> {
        fn walk(folder: &Path, into: &mut Vec<PathBuf>) {
            for entry in std::fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    walk(&path, into);
                } else {
                    into.push(path);
                }
            }
        }
        let mut files = Vec::new();
        walk(&self.path(), &mut files);
        files
    }
}

#[test]
fn a_whole_run_writes_nothing_in_the_shipped_apps_folder() {
    let home = Home::new();
    let place = home.place();
    let phase = Phase::of(place.open());
    let mut rig = Rig::with(app_at(place, phase), tempfile::tempdir().unwrap());
    rig.run(Command::NewSection);
    rig.update(|app, _| app.section_name = rune::TextEdit::new("Work"));
    rig.click("dialog-confirm");
    rig.run(Command::ToggleBridge);
    rig.run(Command::Theme("clawban-classic".to_owned()));
    rig.run(Command::Zoom(ZoomStep::Bigger));
    rig.update(|app, _| {
        if let Phase::Ready(session) = &mut app.phase {
            session.stop();
        }
    });

    let dev = home
        .path()
        .join("Library/Application Support/Clawban-RuneDev");
    let store = home.shipped().join("store.json");
    let (kept, written): (Vec<_>, Vec<_>) = home
        .files()
        .into_iter()
        .partition(|path| path.starts_with(home.shipped()));
    assert_eq!(kept, std::slice::from_ref(&store));
    assert_eq!(std::fs::read(store).unwrap(), STORE);
    assert!(written.len() > 2, "the run saves: {written:?}");
    for path in written {
        assert!(
            path.starts_with(&dev),
            "{} is outside the dev folder",
            path.display()
        );
    }
}

#[test]
fn the_first_launch_imports_a_copy_and_remembers_where_it_came_from() {
    let home = Home::new();
    let place = Place::real(None, &home.path(), false).unwrap();
    let Ok(Found::Nothing(locked)) = place.open() else {
        panic!("nothing is there yet");
    };
    let original = home.shipped().join("store.json");
    let refused = place.import(&locked, &original);
    assert!(matches!(refused, Err(ImportRefused::Original)));

    let copy = home.path().join("copy.json");
    std::fs::write(&copy, STORE).unwrap();
    place.import(&locked, &copy).unwrap();
    assert_eq!(std::fs::read(&copy).unwrap(), STORE);

    let (store, _) = Store::open(locked, place.clock.as_ref()).unwrap();
    let workspace = store.snapshot();
    assert_eq!(workspace.origin, Origin::ImportedFromReal);
    assert_eq!(workspace.boards.iter().count(), 2);
}

#[test]
fn an_import_that_fails_leaves_the_first_launch_with_the_reason() {
    let home = Home::new();
    let place = home.place_without_boards();
    let phase = Phase::of(place.open());
    let mut rig = Rig::with(app_at(place, phase), tempfile::tempdir().unwrap());
    let missing = home.path().join("nothing.json");
    rig.update(move |app, tx| app.import_store(missing, tx));
    let Phase::FirstLaunch {
        locked: Some(_),
        refused: Some(why),
    } = &rig.app().phase
    else {
        panic!("it stays the first launch");
    };
    assert!(why.ends_with('.'), "{why}");
}

#[test]
fn new_board_goes_on_without_an_import() {
    let home = Home::new();
    let place = home.place_without_boards();
    let phase = Phase::of(place.open());
    let mut rig = Rig::with(app_at(place, phase), tempfile::tempdir().unwrap());
    assert!(matches!(rig.app().phase, Phase::FirstLaunch { .. }));
    rig.click("new-board");
    assert_eq!(
        rig.app().sheet.as_ref().map(|s| s.route),
        Some(Route::BoardSettings)
    );
    assert!(rig.app().view().unwrap().boards().is_empty());
}

#[test]
fn a_second_copy_finds_the_first_one() {
    let folder = tempfile::tempdir().unwrap();
    let place = Place::demo(folder.path()).unwrap();
    let first = place.open().unwrap();
    let Err(StartupError::Lock(LockError::Held { pid })) = place.open() else {
        panic!("one copy at a time");
    };
    assert_eq!(pid, Some(std::process::id()));
    drop(first);
    assert!(place.open().is_ok());
}

#[test]
fn boards_from_a_newer_clawban_are_left_alone_until_they_can_be_read() {
    let folder = tempfile::tempdir().unwrap();
    let place = Place::demo(folder.path()).unwrap();
    let file = place.root.workspace();
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    let newer = br#"{"schema": 99}"#;
    std::fs::write(&file, newer).unwrap();
    let phase = Phase::of(place.open());
    let mut rig = Rig::with(app_at(place, phase), folder);
    let Phase::Failed(why) = &rig.app().phase else {
        panic!("it can't be read");
    };
    assert!(why.to_string().contains("newer Clawban"), "{why}");
    assert_eq!(std::fs::read(&file).unwrap(), newer);

    std::fs::remove_file(&file).unwrap();
    rig.click("try-again");
    assert_eq!(rig.app().selected, Some(rig.board("Chores")));
}

/// The installed app, open or not.
struct Installed(Arc<AtomicBool>);

impl ShippedApp for Installed {
    fn holds_its_lock(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }

    fn is_running(&self) -> bool {
        self.holds_its_lock()
    }
}

/// Imported boards opened with `--live`, and the switch for whether the installed app is open.
fn live_on_imported(is_open: bool) -> (Home, Session, Arc<AtomicBool>) {
    let home = Home::new();
    let open = Arc::new(is_open.into());
    let mut place = home.place_without_boards();
    place.live = true;
    place.shipped = Arc::new(Installed(Arc::clone(&open)));
    let Ok(Found::Nothing(locked)) = place.open() else {
        panic!("nothing is there yet");
    };
    let copy = home.path().join("copy.json");
    std::fs::write(&copy, STORE).unwrap();
    place.import(&locked, &copy).unwrap();
    let session = place.start(locked).unwrap();
    (home, session, open)
}

#[test]
fn imported_boards_are_never_live_beside_the_installed_app() {
    let (_home, mut session, _) = live_on_imported(true);
    assert!(!session.services.as_ref().unwrap().is_live());
    let why = session.not_live.take().unwrap();
    assert!(why.contains("Quit it first"), "{why}");
}

#[test]
fn a_live_copy_stops_acting_once_the_installed_app_opens() {
    let (_home, session, open) = live_on_imported(false);
    assert!(session.services.as_ref().unwrap().is_live());
    assert_eq!(session.not_live, None);

    open.store(true, Ordering::Relaxed);
    let runtimes = session.engine.runtimes();
    let t3 = runtimes.registered(RuntimeKind::T3).unwrap();
    let agent = CardAgent::new(
        ThreadId::new("none"),
        AgentStatus::Unknown,
        clawban_engine::demo::NOW,
    );
    let refused = t3
        .settle(
            &agent,
            SettleRequest {
                settled: true,
                remove_worktree: false,
            },
        )
        .unwrap_err();
    assert!(refused.to_string().contains("Quit it first"), "{refused}");
}

#[test]
fn a_broken_secrets_file_is_said_and_left_as_it_is() {
    const BROKEN: &[u8] = b"{\"linear-api-key\": \"lin_api_1\",}";
    let home = Home::new();
    let place = home.place_without_boards();
    let Ok(Found::Nothing(locked)) = place.open() else {
        panic!("nothing is there yet");
    };
    let copy = home.path().join("copy.json");
    std::fs::write(&copy, STORE).unwrap();
    place.import(&locked, &copy).unwrap();
    drop(locked);
    let secrets = place.root.secrets();
    std::fs::write(&secrets, BROKEN).unwrap();

    let phase = Phase::of(place.open());
    let mut rig = Rig::with(app_at(place, phase), tempfile::tempdir().unwrap());
    assert!(rig.says("Your saved keys couldn't be read"));
    let Phase::Failed(why) = &rig.app().phase else {
        panic!("the app started as if there were no keys");
    };
    assert!(!why.to_string().contains("lin_api_1"), "{why}");
    assert_eq!(std::fs::read(&secrets).unwrap(), BROKEN);

    std::fs::write(&secrets, "{}").unwrap();
    rig.click("try-again");
    assert!(matches!(rig.app().phase, Phase::Ready(_)));
}
