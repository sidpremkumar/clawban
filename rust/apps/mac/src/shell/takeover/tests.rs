//! The installed app on a folder the Swift app left, always in a temporary home folder.

use std::io::{Read as _, Write as _};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use clawban_store::lock::LockedRoot;
use clawban_store::settings::prefs::ExportedFile;
use tempfile::TempDir;

use super::*;
use crate::platform::menu;
use crate::shell::dialogs::Dialog;
use crate::startup::{Found, Place, StartupError};
use crate::testing::{Rig, app_at};

const STORE: &[u8] =
    include_bytes!("../../../../../crates/clawban-store/tests/fixtures/demo-store.json");
const BOARD: &str = "0A000000-0000-4000-8000-000000000001";
/// What the Swift app gave an agent that still runs.
const AGENTS: &str = "an-agents-own-sample-token";
/// Its SHA-256, which is all the list has.
const AGENTS_HASH: &str = "cd35578d7a59e561282828496c6aa4e67ee52d538d3a3e55287c0d7e1356493c";

/// A home folder the Swift app has worked in.
fn home() -> TempDir {
    let home = tempfile::tempdir().unwrap();
    let put = |name: &str, content: &[u8]| {
        let path = folder(&home).join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    };
    put("store.json", STORE);
    put("canvases/ab12cd34ef.html", b"<p>Plan</p>");
    put(
        "outbox.json",
        br#"{"pending":{},"retrying":[],"deadLetters":[]}"#,
    );
    put("t3-token", b"sample-t3-token\n");
    let registry = format!(
        r#"[{{"agentID":"cb_1_a","blockID":"block-1","boardID":"{BOARD}","createdAt":806976000.25,"role":"mate","status":"active","tokenHash":"{AGENTS_HASH}"}}]"#
    );
    put("tokens/registry.json", registry.as_bytes());
    put("tokens/cb_1_a.token", AGENTS.as_bytes());
    home
}

fn folder(home: &TempDir) -> PathBuf {
    home.path().join("Library/Application Support/Clawban")
}

/// The installed app in that home, with the fixture's preferences for the user's.
fn place(home: &TempDir) -> Place {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../crates/clawban-store/tests");
    let mut place = Place::release(home.path()).unwrap();
    place.preferences = Arc::new(ExportedFile(fixtures.join("fixtures/prefs-all.plist")));
    place
}

/// The same with nothing outside it.
fn place_with_fakes(home: &TempDir) -> Place {
    let mut place = place(home);
    place.ports = Place::demo(home.path()).unwrap().ports;
    place
}

fn rig(place: Place, home: TempDir) -> Rig {
    let phase = Phase::of(place.open());
    Rig::with(app_at(place, phase), home)
}

/// The folders the backups are in.
fn backups(data: &Path) -> Vec<PathBuf> {
    let entries = std::fs::read_dir(data).unwrap();
    let paths = entries.map(|entry| entry.unwrap().path());
    let is_one = |path: &PathBuf| path.to_string_lossy().contains("swift-backup-");
    paths.filter(is_one).collect()
}

#[test]
fn the_first_start_takes_the_boards_over_and_says_so() {
    let home = home();
    let data = folder(&home);
    let mut rig = rig(place_with_fakes(&home), home);
    assert!(matches!(rig.app().phase, Phase::TakingOver(Some(_))));
    rig.update(AppState::take_over);

    let Some(Dialog::TookOver(words)) = &rig.app().dialog else {
        panic!("it says what it did");
    };
    assert!(words.starts_with("2 boards, "), "{words}");
    assert!(words.contains("settings you had changed"), "{words}");
    // There is a backup, which nothing in the app speaks of.
    let [backup] = &backups(&data)[..] else {
        panic!("one backup");
    };
    assert_eq!(std::fs::read(backup.join("store.json")).unwrap(), STORE);
    assert!(!words.to_lowercase().contains("backup"), "{words}");
    let entries = menu::entries(rig.app());
    assert!(
        entries
            .iter()
            .all(|entry| !entry.title.to_lowercase().contains("backup"))
    );
    rig.click("dialog-confirm");
    assert!(rig.app().dialog.is_none());

    rig.update(|app, _| {
        if let Phase::Ready(session) = &mut app.phase {
            session.stop();
        }
    });
    assert_eq!(std::fs::read(data.join("store.json")).unwrap(), STORE);
}

#[test]
fn a_first_start_cut_short_starts_over() {
    let home = home();
    let data = folder(&home);
    let place = place_with_fakes(&home);
    let Ok(Found::Swift(locked)) = place.open() else {
        panic!("the Swift app's boards are there");
    };
    let mut session = place.take_over(locked).unwrap();
    session.stop();
    drop(session);
    // The boards are written last: without them it is as if the app had been killed just before.
    std::fs::remove_file(place.root.workspace()).unwrap();

    let mut rig = rig(place, home);
    assert!(matches!(rig.app().phase, Phase::TakingOver(Some(_))));
    rig.update(AppState::take_over);
    let Some(Dialog::TookOver(words)) = &rig.app().dialog else {
        panic!("it says what it did");
    };
    assert!(words.starts_with("2 boards, "), "{words}");
    assert_eq!(backups(&data).len(), 2);
    assert_eq!(std::fs::read(data.join("store.json")).unwrap(), STORE);
}

#[test]
fn values_that_couldnt_be_read_are_counted() {
    let home = home();
    let mut store: serde_json::Value = serde_json::from_slice(STORE).unwrap();
    store["cards"][0]["agent"] = serde_json::json!("not an agent");
    std::fs::write(folder(&home).join("store.json"), store.to_string()).unwrap();
    let mut rig = rig(place_with_fakes(&home), home);
    rig.update(AppState::take_over);
    let Some(Dialog::TookOver(words)) = &rig.app().dialog else {
        panic!("it says what it did");
    };
    assert!(words.ends_with(". 1 value couldn't be read."), "{words}");
}

#[test]
fn it_waits_for_the_earlier_app_to_quit() {
    let home = home();
    let place = place_with_fakes(&home);
    let earlier = LockedRoot::acquire(place.root.clone()).unwrap();
    let mut rig = rig(place, home);
    let Phase::Failed(StartupError::SwiftAppRuns) = &rig.app().phase else {
        panic!("it has the folder open");
    };
    assert!(!rig.app().place.root.workspace().exists());
    drop(earlier);
    rig.click("try-again");
    assert!(matches!(rig.app().phase, Phase::Ready(_)));
    assert!(matches!(rig.app().dialog, Some(Dialog::TookOver(_))));
}

#[test]
fn one_that_fails_says_why_and_leaves_the_data_alone() {
    let home = home();
    let data = folder(&home);
    let mut place = place_with_fakes(&home);
    place.preferences = Arc::new(ExportedFile("/nowhere.plist".into()));
    let mut rig = rig(place, home);
    rig.update(AppState::take_over);
    let Phase::Failed(why) = &rig.app().phase else {
        panic!("there are no preferences to back up");
    };
    assert!(why.to_string().contains("couldn't be exported"), "{why}");
    assert_eq!(std::fs::read(data.join("store.json")).unwrap(), STORE);
    assert!(!data.join("workspace.json").exists());
}

/// A request as the Swift app's bridge makes it.
fn ask(port: u64, token: &str, request: &str, body: &str) -> String {
    let mut stream = TcpStream::connect(("127.0.0.1", u16::try_from(port).unwrap())).unwrap();
    let length = body.len();
    let head = format!(
        "{request} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {token}\r\nContent-Length: {length}\r\n\r\n"
    );
    stream.write_all((head + body).as_bytes()).unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    answer
}

#[test]
fn agents_set_up_for_the_swift_app_reach_this_one() {
    let home = home();
    let place = place(&home);
    let Ok(Found::Swift(locked)) = place.open() else {
        panic!("the Swift app's boards are there");
    };
    let mut session = place.take_over(locked).unwrap();
    assert!(session.services.as_ref().unwrap().is_live());
    assert_eq!(session.not_live, None);

    // The bridge looks in the folder it always did, and takes the port and the token from there.
    let file = folder(&home).join("mcp.json");
    let config = std::fs::read(&file).unwrap();
    let config: serde_json::Value = serde_json::from_slice(&config).unwrap();
    assert_eq!(config["profile"], "release");
    assert_eq!(config["bundle"], "com.sidpremkumar.clawban");
    let bridge = config["bridge"].as_str().unwrap();
    assert!(bridge.ends_with("/clawban-mcp"), "{bridge}");
    let port = config["port"].as_u64().unwrap();
    assert_ne!(port, 47821, "a test never takes the installed app's");
    let token = config["token"].as_str().unwrap();
    let call = r#"{"name":"clawban_list_boards","arguments":{},"context":{}}"#;
    let answer = ask(port, token, "POST /call", call);
    assert!(answer.contains("Trailhead"), "{answer}");
    // An agent the Swift app started has a token of its own, which still counts.
    let health = ask(port, AGENTS, "GET /health", "");
    assert!(health.starts_with("HTTP/1.1 200"), "{health}");

    session.stop();
    // The bridge can tell that the app it may launch isn't running.
    let config = std::fs::read(&file).unwrap();
    let config: serde_json::Value = serde_json::from_slice(&config).unwrap();
    assert_eq!(config["profile"], "release");
    assert!(config.get("token").is_none() && config.get("port").is_none());
}

#[test]
fn the_next_start_opens_what_is_there_now() {
    let home = home();
    let place = place_with_fakes(&home);
    let Ok(Found::Swift(locked)) = place.open() else {
        panic!("the Swift app's boards are there");
    };
    let mut session = place.take_over(locked).unwrap();
    session.stop();
    drop(session);
    let Ok(Found::Boards(session)) = place.open() else {
        panic!("they are this app's boards now");
    };
    assert!(session.took_over.is_none());
}

#[test]
fn a_dev_build_takes_nothing_over() {
    let home = home();
    let place = Place::real(None, home.path(), false).unwrap();
    assert!(!place.root.path().starts_with(folder(&home)));
    assert!(matches!(place.open(), Ok(Found::Nothing(_))));
    assert!(!folder(&home).join("workspace.json").exists());
}
