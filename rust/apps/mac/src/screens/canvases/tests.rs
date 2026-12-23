//! Canvases in the whole app, on the demo's boards: what each control does, and what a page may do.

use std::collections::BTreeMap;

use clawban_domain::board::canvas::CanvasQuery;
use clawban_domain::board::link::DeepLink;
use clawban_domain::coordinator::Minion;
use clawban_domain::ids::{BoardId, CanvasId};
use clawban_domain::inbox::{InboxItem, InboxKind};
use clawban_domain::time::Span;
use clawban_engine::command::{
    CanvasCommand, CanvasDraft, CoordinatorCommand, InboxCommand, PanelEdit, UiCommand,
};
use clawban_kit::webview::{Asked, MessageError, PageEvent, PageMessage, Pick};
use clawban_store::settings::ui_state::PanelTab;
use rune::{Key, PhysicalInput};

use super::scenes::{self, PLAN};
use super::state::Place;
use super::web::Web;
use crate::screens::bridge::tests::{
    CMD, command_click, has, settle, tab_reaches_everything, type_text,
};
use crate::screens::captain::subject;
use crate::screens::missions::tests::{NONE, press};
use crate::shell::command::Command;
use crate::shell::state::AppState;
use crate::testing::Rig;

fn rig(scene: impl FnOnce(&mut AppState) -> Option<BoardId>) -> (Rig, BoardId) {
    let mut rig = Rig::new();
    let mut board = None;
    rig.update(|app, _| board = scene(app));
    settle(&mut rig);
    (rig, board.unwrap())
}

fn on_board(rig: &Rig, board: BoardId) -> clawban_domain::board::Board {
    rig.app().view().unwrap().board(board).unwrap().clone()
}

fn is_on(rig: &Rig, id: &str) -> bool {
    let key = format!("canvas-{id}");
    let own = rig.app().canvases().unwrap().open.get(&Place::Tab);
    let shows = matches!(own.map(|open| &open.what), Some(super::state::What::Canvas { id: on, .. }) if on.as_str() == id);
    shows && rig.rt.find(&key).is_some()
}

/// Something happens in the page at `place`.
fn page_does(rig: &mut Rig, place: &Place, event: PageEvent) {
    let load = rig.app().canvases().unwrap().open[place].load;
    rig.update(|app, tx| app.hear_page(place, load, event, tx));
}

/// What the page at `place` was answered.
fn answers(rig: &Rig, place: &Place) -> Vec<(u32, Asked)> {
    match &rig.app().canvases().unwrap().open[place].web {
        Some(Web::StandIn(web)) => web.answers.clone(),
        _ => panic!("there is no window for a real one"),
    }
}

fn asks(number: u32, name: &str) -> PageEvent {
    PageEvent::Message(PageMessage::Query {
        id: number,
        name: name.to_owned(),
        range: "1h".to_owned(),
    })
}

fn draft(rig: &Rig) -> String {
    let on = subject::on_show(rig.app()).unwrap();
    let chat = rig.app().chats().unwrap().get(on.thread()).unwrap();
    chat.draft.markdown()
}

fn choose(rig: &mut Rig, item: &str) {
    rig.rt.resolve_popup(Some(item)).unwrap();
    rig.frames();
}

#[test]
fn tab_reaches_every_control() {
    let wanted: [(&str, &[&str]); 4] = [
        (
            "canvases/page",
            &["canvas-d66c81e739", "canvas-options", "canvas-refresh"],
        ),
        ("canvases/none", &["link-canvas"]),
        ("canvases/unreadable", &["canvas-retry"]),
        (
            "canvases/delete",
            &["canvas-delete-yes", "canvas-delete-no"],
        ),
    ];
    for (name, keys) in wanted {
        let scene = scenes::ALL.iter().find(|(n, _)| *n == name).unwrap().1;
        let mut rig = Rig::new();
        rig.update(|app, _| scene(app));
        settle(&mut rig);
        let visited = tab_reaches_everything(&mut rig);
        for key in keys {
            assert!(
                visited.iter().any(|at| at == key),
                "{name}: {key} in {visited:?}"
            );
        }
    }
}

#[test]
fn a_tab_shows_its_canvas_and_favorites_come_first() {
    let (mut rig, board) = rig(scenes::page);
    assert!(is_on(&rig, PLAN));
    let ids = |rig: &Rig| -> Vec<CanvasId> {
        let view = rig.app().view().unwrap();
        let list = view.canvases(board).unwrap();
        list.canvases.iter().map(|c| c.id.clone()).collect()
    };
    let first = ids(&rig)[0].clone();
    assert_ne!(first.as_str(), PLAN);
    rig.update(|app, _| scenes::publish(app, board, first.as_str()));
    press(&mut rig, &format!("canvas-{first}"));
    assert!(is_on(&rig, first.as_str()));

    press(&mut rig, &format!("canvas-{PLAN}"));
    settle(&mut rig);
    // The favorite of two is the one that changed last.
    let (x, y) = rig.rt.find(&format!("canvas-{PLAN}")).unwrap();
    rig.rt.secondary_down(x, y);
    rig.rt.secondary_up(x, y);
    rig.frames();
    choose(&mut rig, "favorite");
    assert!(has(&rig, "Trail export plan, favorite"));
    rig.update(|app, _| scenes::publish(app, board, PLAN));
    assert_eq!(ids(&rig)[0].as_str(), PLAN);
}

#[test]
fn a_tab_is_named_in_the_chat_with_command_held() {
    let (mut rig, _) = rig(scenes::page);
    command_click(&mut rig, &format!("canvas-{PLAN}"));
    let line = format!("> About the canvas \"Trail export plan\" (v2, id `{PLAN}`)\n\n");
    assert_eq!(draft(&rig), line);
}

#[test]
fn a_canvas_goes_only_after_the_user_said_so() {
    let (mut rig, board) = rig(scenes::page);
    let has_plan = |rig: &Rig| {
        let canvases = on_board(rig, board).canvases;
        canvases.iter().any(|c| c.id.as_str() == PLAN)
    };
    for answer in ["canvas-delete-no", "canvas-delete-yes"] {
        assert!(has_plan(&rig));
        let canvas = CanvasId::new(PLAN);
        rig.update(|app, _| app.canvases_mut().deleting = Some((board, canvas)));
        press(&mut rig, answer);
        assert_eq!(rig.app().canvases().unwrap().deleting, None);
    }
    assert!(!has_plan(&rig));
    assert!(!is_on(&rig, PLAN));
}

#[test]
fn a_studio_page_is_linked_renamed_and_unlinked() {
    let (mut rig, board) = rig(scenes::page);
    let linked = |rig: &Rig| {
        let pages = on_board(rig, board).linked_canvases;
        let names = pages
            .into_iter()
            .map(|page| (page.id.to_string(), page.title));
        names.collect::<Vec<_>>()
    };
    press(&mut rig, "canvas-options");
    choose(&mut rig, "link");
    settle(&mut rig);
    type_text(&mut rig, "https://example.com/board");
    assert!(has(&rig, "That isn't a Studio canvas link or id."));
    rig.key(Key::Enter, NONE);
    assert!(linked(&rig).is_empty());

    for _ in 0.."https://example.com/board".len() {
        rig.key(Key::Backspace, NONE);
    }
    type_text(&mut rig, "https://studio.vitalize.build/c/roadmap-1");
    assert!(!has(&rig, "That isn't a Studio canvas link or id."));
    rig.key(Key::Enter, NONE);
    settle(&mut rig);
    let page = |title: &str| ("roadmap-1".to_owned(), title.to_owned());
    assert_eq!(linked(&rig), [page("Canvas")]);

    press(&mut rig, "canvas-options");
    choose(&mut rig, "rename-0");
    settle(&mut rig);
    assert!(has(&rig, "Link Canvas"));
    rig.key(Key::Tab, NONE);
    for _ in 0.."Canvas".len() {
        rig.key(Key::Backspace, NONE);
    }
    type_text(&mut rig, "Roadmap");
    rig.key(Key::Enter, NONE);
    settle(&mut rig);
    assert_eq!(linked(&rig), [page("Roadmap")]);

    press(&mut rig, "canvas-options");
    choose(&mut rig, "copy-0");
    press(&mut rig, "canvas-options");
    choose(&mut rig, "unlink-0");
    assert!(linked(&rig).is_empty());
}

/// Swift's `testCanvasRefreshSpinsOnlyWhileQueriesAreOut` has its page in the kit.
#[test]
fn a_page_gets_an_answer_to_each_query_or_why_there_is_none() {
    let (mut rig, board) = rig(scenes::page);
    let place = Place::Tab;
    page_does(&mut rig, &place, asks(1, "errors"));
    page_does(&mut rig, &place, asks(2, "secrets"));
    let own = rig.app().canvases().unwrap();
    assert!(!own.is_asking(&place), "it still says that it loads");
    let got = answers(&rig, &place);
    assert_eq!((got[0].0, got[1].0), (1, 2));
    let why = |at: usize| got[at].1.clone().unwrap_err();
    assert!(why(0).contains("Grafana"), "{}", why(0));
    assert!(why(1).starts_with("No query \"secrets\" was declared"));

    // An answer to a page that was replaced goes nowhere.
    let load = own.open[&place].load;
    rig.update(|app, _| scenes::publish(app, board, PLAN));
    rig.update(|app, tx| app.hear_page(&place, load, asks(3, "errors"), tx));
    assert!(answers(&rig, &place).is_empty());
}

#[test]
fn a_page_opens_links_and_nothing_else() {
    let (mut rig, board) = rig(scenes::page);
    let view = rig.app().view().unwrap();
    let card = view.cards_on(board).next().unwrap().id;
    let open = |link: String| PageEvent::Message(PageMessage::Open { link });
    let opened = |rig: &Rig| rig.fakes().opener.opened().len();
    for link in [
        "file:///etc/passwd",
        "javascript:alert(1)",
        "x-apple.systempreferences:",
        "clawban://nothing",
        "/a/path",
    ] {
        let click = PageEvent::NavigationRefused {
            url: link.to_owned(),
            clicked: true,
        };
        page_does(&mut rig, &Place::Tab, open(link.to_owned()));
        page_does(&mut rig, &Place::Tab, click);
    }
    for event in [
        PageEvent::NavigationRefused {
            url: "https://example.com/a".to_owned(),
            clicked: false,
        },
        PageEvent::WindowRefused {
            url: "https://example.com/a".to_owned(),
        },
        PageEvent::MessageRefused(MessageError::NotMainFrame),
        PageEvent::MessageRefused(MessageError::NoClick),
    ] {
        page_does(&mut rig, &Place::Tab, event);
    }
    assert_eq!((opened(&rig), rig.app().card), (0, None));

    page_does(
        &mut rig,
        &Place::Tab,
        open("https://example.com/a".to_owned()),
    );
    assert_eq!(opened(&rig), 1);
    let link = DeepLink::Card(card).to_string();
    page_does(&mut rig, &Place::Tab, open(link));
    assert_eq!(rig.app().card, Some(card));
}

fn picks(text: &str) -> PageEvent {
    PageEvent::Picked(Pick {
        text: text.to_owned(),
        selector: "#cards".to_owned(),
        tag: "div".to_owned(),
    })
}

#[test]
fn a_part_of_a_page_is_quoted_in_the_chat_it_is_in() {
    let (mut rig, _) = rig(scenes::page);
    page_does(&mut rig, &Place::Tab, picks("Cards 12"));
    let quote = "> On the canvas \"Trail export plan\" (v2): \"Cards 12\" (`#cards`)\n\n";
    assert_eq!(draft(&rig), quote);

    let (mut rig, _) = self::rig(scenes::chat);
    let places: Vec<_> = rig.app().canvases().unwrap().open.keys().cloned().collect();
    let chats = places
        .iter()
        .filter(|place| matches!(place, Place::Chat(..)));
    assert_eq!(chats.count(), 2);
    let is_page = |place: &&Place| {
        let open = &rig.app().canvases().unwrap().open[*place];
        matches!(open.what, super::state::What::Page(_))
    };
    let page = places.iter().find(is_page).unwrap().clone();
    page_does(&mut rig, &page, picks("GPX"));
    assert_eq!(
        draft(&rig),
        "> On the page \"GPX and FIT\": \"GPX\" (`#cards`)\n\n"
    );
}

#[test]
fn a_canvas_in_the_chat_gets_taller_and_opens_in_its_tab() {
    let (mut rig, board) = rig(scenes::chat);
    let height = |rig: &Rig| {
        let elements = rig.rt.elements();
        let card = elements
            .iter()
            .find(|e| e.label.as_deref() == Some("Canvas: Trail export plan"));
        card.unwrap().rect[3]
    };
    let before = height(&rig);
    press(&mut rig, "taller-demo-1");
    settle(&mut rig);
    assert!((height(&rig) - before - 300.0).abs() < 1.0);
    press(&mut rig, "open-canvas-demo-1");
    settle(&mut rig);
    assert!(is_on(&rig, PLAN));
    // The chat's own pages went with it.
    let own = rig.app().canvases().unwrap();
    assert_eq!(own.open.keys().collect::<Vec<_>>(), [&Place::Tab]);
    let _ = board;
}

/// Something waits for the captain since yesterday, which the bar over the tab says.
fn owe(rig: &mut Rig, board: BoardId) {
    let now = rig.app().now();
    let since = now - Span::hours(24);
    let item = InboxItem::new("ib-owed1".into(), InboxKind::Fyi, "Old", "", since);
    let item = Box::new(item);
    // The captain reviews the inbox only beside a minion.
    let minion = Some(Box::new(Minion::new("demo-minion", now)));
    rig.update(|app, _| {
        scenes::run(app, CoordinatorCommand::SetMinion(board, minion));
        scenes::run(app, InboxCommand::Add { board, item });
    });
}

/// The page is under Rune's drawing and would get what is pressed in a popover over it.
#[test]
fn a_page_under_a_popover_gets_no_clicks() {
    let (mut rig, board) = rig(scenes::page);
    owe(&mut rig, board);
    rig.update(|app, _| {
        let page = app.canvases_mut().open.get_mut(&Place::Tab).unwrap();
        let Some(Web::StandIn(web)) = &mut page.web else {
            panic!("there is no window for a real one");
        };
        web.is_beneath = true;
    });
    let is_inert = |rig: &Rig| {
        let views = rig.rt.native_views();
        assert_eq!(views.len(), 1);
        views[0].inert
    };
    assert!(!is_inert(&rig));
    rig.update(|app, _| {
        let scenes = crate::screens::board::SCREEN.scenes.iter();
        let mut pulls = scenes.filter(|(name, _)| *name == "board/prs");
        pulls.next().unwrap().1(app);
        scenes::tab(app);
    });
    assert!(rig.app().board_screen().unwrap().popover.is_some());
    assert!(is_inert(&rig));
    rig.update(|app, _| app.board_screen_mut().unwrap().popover = None);
    assert!(!is_inert(&rig));
    rig.update(|app, _| app.sidebar.integrations_open = true);
    assert!(is_inert(&rig));
    rig.update(|app, _| app.sidebar.integrations_open = false);
    assert!(!is_inert(&rig));

    // What the captain is owed is in the bar over the tab.
    press(&mut rig, "obligations-pill");
    assert!(rig.app().chats().unwrap().starts.owed_open);
    assert!(is_inert(&rig));
    rig.key(Key::Escape, NONE);
    assert!(!is_inert(&rig));
}

/// Nothing is left that could close it, so the pages would never get a click again.
#[test]
fn a_popover_closes_with_what_it_hangs_from() {
    let (mut rig, board) = rig(scenes::page);
    owe(&mut rig, board);
    press(&mut rig, "obligations-pill");
    let is_open = |rig: &Rig| rig.app().chats().unwrap().starts.owed_open;
    assert!(is_open(&rig));
    rig.update(|app, _| {
        let edit = PanelEdit::Open(false);
        scenes::run(app, UiCommand::Panel { board, edit });
    });
    settle(&mut rig);
    assert!(!is_open(&rig));

    rig.update(|app, _| app.sidebar.integrations_open = true);
    settle(&mut rig);
    rig.run(Command::ToggleSidebar);
    settle(&mut rig);
    assert!(!rig.app().sidebar.integrations_open);
}

/// As in the demo, whose canvases have no pages.
#[test]
fn tab_reaches_the_retry_wherever_a_page_cannot_be_read() {
    use crate::screens::{missions, yard};
    let all = scenes::ALL.iter().chain(yard::SCREEN.scenes);
    let all = all.chain(missions::scenes::ALL);
    // The question about deleting one keeps the keyboard to itself.
    let all = all.filter(|(name, _)| *name != "canvases/delete");
    let mut found = Vec::new();
    for (name, scene) in all {
        let mut rig = Rig::new();
        rig.update(|app, _| {
            scene(app);
            scenes::forget_pages(app);
        });
        settle(&mut rig);
        let elements = rig.rt.elements();
        if elements
            .iter()
            .any(|e| e.key.as_deref() == Some("canvas-retry"))
        {
            let visited = tab_reaches_everything(&mut rig);
            assert!(visited.iter().any(|at| at == "canvas-retry"), "{name}");
            found.push(*name);
        }
    }
    for name in ["canvases/unreadable", "yard/board", "yard/mission"] {
        assert!(found.contains(&name), "{name} isn't in {found:?}");
    }
}

#[test]
fn pages_hear_that_command_is_held() {
    let (mut rig, _) = rig(scenes::page);
    for (mods, is_down) in [(CMD, true), (NONE, false)] {
        rig.rt.physical_input(PhysicalInput::Modifiers(mods));
        rig.frames();
        assert_eq!(rig.app().canvases().unwrap().command, is_down);
    }
}

#[test]
fn a_page_hears_of_its_board_only_when_that_changed() {
    let (mut rig, board) = rig(scenes::page);
    let given = |rig: &Rig| {
        rig.app().canvases().unwrap().open[&Place::Tab]
            .board
            .clone()
    };
    let before = given(&rig);
    assert!(before.is_some());
    let change = clawban_engine::events::Change::CardsChanged(board);
    rig.update(|app, tx| app.canvases_changed(&change, tx));
    assert_eq!(given(&rig), before);
    let view = rig.app().view().unwrap();
    let card = view.cards_on(board).next().unwrap().id;
    drop(view);
    rig.update(|app, tx| {
        app.apply(clawban_engine::command::CardCommand::Delete(card), tx);
        app.canvases_changed(&change, tx);
    });
    assert_ne!(given(&rig), before);
}

#[test]
fn an_inbox_items_page_stands_in_the_item() {
    let mut rig = Rig::new();
    let board = rig.board("Trailhead");
    let mut item = InboxItem::new(
        "ib-page1".into(),
        InboxKind::Decision,
        "Which map?",
        "Two maps to choose from",
        rig.app().now(),
    );
    item.html = Some("<p>Topo or satellite</p>".to_owned());
    // The captain left it for the user.
    item.reviewed_at = Some(rig.app().now());
    let id = item.id.clone();
    rig.update(|app, _| {
        scenes::run(
            app,
            InboxCommand::Add {
                board,
                item: Box::new(item),
            },
        );
        scenes::tab(app);
        let edit = PanelEdit::OpenOn(PanelTab::Inbox);
        scenes::run(app, UiCommand::Panel { board, edit });
    });
    settle(&mut rig);
    let place = Place::Inbox(id);
    assert!(rig.app().canvases().unwrap().open.contains_key(&place));
    rig.update(|app, _| {
        app.canvases_mut().heights.insert(place.clone(), 900.0);
    });
    assert!(has(&rig, "Show all"));
    press(&mut rig, "page-more-ib-page1");
    assert!(has(&rig, "Show less"));
}

/// The board's pane in the Shipping Yard keeps its pick to itself.
#[test]
fn the_yard_shows_the_boards_canvas_and_the_missions_its_own() {
    let (mut rig, board) = rig(scenes::in_yard);
    let panel = subject::panel(rig.app(), board).canvas;
    press(&mut rig, &format!("canvas-{PLAN}"));
    assert!(is_on(&rig, PLAN));
    assert_eq!(subject::panel(rig.app(), board).canvas, panel);

    let (rig, _) = self::rig(scenes::workbench);
    let open = &rig.app().canvases().unwrap().open[&Place::Tab];
    let super::state::What::Canvas { id, .. } = &open.what else {
        panic!("not a canvas");
    };
    assert_eq!(id.as_str(), "demo-offline-plan");
    assert!(rig.rt.find("canvas-options").is_none());
}

#[test]
fn a_query_that_was_answered_is_not_asked_again_at_once() {
    let (mut rig, board) = rig(scenes::page);
    let query = CanvasQuery {
        datasource: "prom".to_owned(),
        expr: Some("up".to_owned()),
        sql: None,
        legend: None,
    };
    let canvas = CanvasDraft {
        id: Some(PLAN.to_owned()),
        html: "<p>Up</p>".to_owned(),
        queries: BTreeMap::from([("up".to_owned(), query)]),
        ..CanvasDraft::default()
    };
    rig.update(|app, _| {
        let canvas = Box::new(canvas);
        scenes::run(app, CanvasCommand::Publish { board, canvas });
        let now = app.now();
        let question = (CanvasId::new(PLAN), 3, "up".to_owned(), "1h".to_owned());
        app.canvases_mut()
            .keep_answer(question, "[1]".to_owned(), now);
    });
    page_does(&mut rig, &Place::Tab, asks(7, "up"));
    assert_eq!(answers(&rig, &Place::Tab), [(7, Ok("[1]".to_owned()))]);
}
