use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use clawban_domain::ids::BoardId;
use clawban_engine::demo;
use clawban_engine::for_mcp::PaneRole;
use clawban_engine::ports::fakes::{FakeCanvasRenderer, FakeLookups, Fakes, Quiet};
use clawban_engine::ports::{CanvasTheme, PortError};
use tempfile::TempDir;

use super::*;
use crate::testing::{in_rex, token};

const PNG: &str = "clawban_canvas_png";

struct Set {
    rig: Rig,
    board: BoardId,
    canvas: String,
    dir: TempDir,
}

fn set_on(rig: Rig) -> Set {
    let board = rig.board("Plans");
    let args = json!({"board": "Plans", "title": "Plan", "description": "x",
                      "html": "<h1 id=a>Plan</h1>"});
    rig.ok(From::User, "clawban_canvas_publish", args);
    let canvas = rig.engine.view().board(board).unwrap().canvases[0]
        .id
        .to_string();
    Set {
        rig,
        board,
        canvas,
        dir: tempfile::tempdir().unwrap(),
    }
}

impl Set {
    fn new() -> Self {
        set_on(Rig::new())
    }

    fn drawing(edit: impl FnOnce(&mut FakeCanvasRenderer)) -> Self {
        let mut renderer = FakeCanvasRenderer::default();
        edit(&mut renderer);
        let mut fakes = Fakes::at(demo::NOW);
        fakes.canvases = Arc::new(renderer);
        set_on(Rig::of(&fakes))
    }

    fn file(&self, name: &str) -> PathBuf {
        self.dir.path().canonicalize().unwrap().join(name)
    }

    fn draw(&self, more: Value) -> crate::registry::Reply {
        let mut args = json!({"board": "Plans"});
        let more = more.as_object().unwrap().clone();
        args.as_object_mut().unwrap().extend(more);
        self.rig.call(From::User, PNG, args)
    }
}

/// The data after what was said, which can have braces in it.
#[track_caller]
fn data_of(said: &str) -> Value {
    serde_json::from_str(&said[said.rfind("\n\n{").unwrap()..]).unwrap()
}

fn is_a_picture(file: &Path) -> bool {
    std::fs::read(file).unwrap() == FakeCanvasRenderer::PNG
}

#[test]
fn a_picture_goes_where_it_was_asked_for() {
    let set = Set::new();
    let file = set.file("docs/img/plan.png");
    let said = set
        .draw(json!({"id": set.canvas, "path": file, "selector": "#a", "width": 800, "scale": 1}));
    assert!(!said.is_error, "{}", said.text);
    assert!(is_a_picture(&file));
    let data = data_of(&said.text);
    assert_eq!(data["path"], json!(file));
    assert_eq!(
        (&data["pixel_width"], &data["truncated"]),
        (&json!(800), &json!(false))
    );
    for part in [
        file.to_str().unwrap(),
        "\"#a\" of canvas \"Plan\"",
        "commit it",
    ] {
        assert!(said.text.contains(part), "{}", said.text);
    }
    let [asked] = set.rig.canvases.drawn().try_into().unwrap();
    assert_eq!(asked.html, "<h1 id=a>Plan</h1>");
    assert_eq!(
        (asked.width, asked.scale, asked.theme),
        (800, 1, CanvasTheme::App)
    );
    assert_eq!(asked.selector.as_deref(), Some("#a"));
    let board: Value = serde_json::from_str(&asked.board_json).unwrap();
    assert_eq!(board["name"], "Plans");
}

#[test]
fn a_picture_with_no_path_goes_to_clawbans_own_folder() {
    let set = Set::new();
    let said = set.draw(json!({"theme": "Dark"}));
    let data = data_of(&said.text);
    let file = PathBuf::from(data["path"].as_str().unwrap());
    let renders = set.rig.engine.root().path().join("renders");
    assert_eq!(file.parent().unwrap(), renders);
    assert!(is_a_picture(&file));
    assert_eq!(
        (&data["width"], &data["pixel_width"]),
        (&json!(1100), &json!(2200))
    );
    assert_eq!(set.rig.canvases.drawn()[0].theme, CanvasTheme::Dark);
}

#[test]
fn a_folder_that_is_there_keeps_who_may_read_it() {
    let set = Set::new();
    let mode = |path: &Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
    let folder = set.file("shots");
    std::fs::create_dir(&folder).unwrap();
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o755)).unwrap();
    let said = set.draw(json!({"path": folder.join("plan.png")}));
    assert!(!said.is_error, "{}", said.text);
    assert_eq!(mode(&folder), 0o755);
}

/// A home folder with the shipped app's in it.
fn home() -> (TempDir, PathBuf, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().canonicalize().unwrap();
    let shipped = home.join("Library/Application Support/Clawban");
    std::fs::create_dir_all(&shipped).unwrap();
    (dir, home, shipped)
}

#[test]
fn a_dev_build_writes_pictures_only_outside_the_shipped_apps_folder() {
    let (_dir, home, shipped) = home();
    let link = |name: &str, to: &Path| {
        let link = home.join(name);
        std::os::unix::fs::symlink(to, &link).unwrap();
        link
    };
    let folder = link("folder", &shipped);
    let broken = link("broken", &shipped.join("later"));
    let file = link("file.png", &shipped.join("board.png"));
    let set = set_on(Rig::new().developed(&home));
    let in_home = "~/Library/Application Support/Clawban/a.png";
    for path in [
        shipped.join("a.png"),
        shipped.join("canvases/a.png"),
        home.join("library/application support/CLAWBAN/a.png"),
        home.join("Library/Application Support/Other/../Clawban/a.png"),
        folder.join("a.png"),
        folder.join("new/a.png"),
        broken.join("a.png"),
        file,
        in_home.into(),
    ] {
        let said = set.draw(json!({ "path": path }));
        let why = "only outside the shipped app's folder";
        assert!(said.is_error && said.text.contains(why), "{}", said.text);
    }
    assert!(set.rig.canvases.drawn().is_empty(), "refused at once");
    assert_eq!(std::fs::read_dir(&shipped).unwrap().count(), 0);

    // Anywhere else is fine, beside it and in the user's home folder too.
    let beside = home.join("Library/Application Support/Clawban-RuneDev/a.png");
    for (path, file) in [
        (json!(beside), beside.clone()),
        (json!("~/shots/a.png"), home.join("shots/a.png")),
    ] {
        let said = set.draw(json!({ "path": path }));
        assert!(!said.is_error, "{}", said.text);
        assert!(is_a_picture(&file));
    }
}

#[test]
fn the_shipped_app_writes_pictures_wherever_it_is_asked_to() {
    let (_dir, home, shipped) = home();
    let set = set_on(Rig::new().released(&home));
    for (path, file) in [
        ("~/Library/Application Support/Clawban/a.png", "a.png"),
        (
            "~/Library/../Library/Application Support/Clawban/b.png",
            "b.png",
        ),
    ] {
        let said = set.draw(json!({ "path": path }));
        assert!(!said.is_error, "{}", said.text);
        assert!(is_a_picture(&shipped.join(file)));
    }
    for (path, why) in [("a.png", "absolute"), ("~/a.jpg", ".png")] {
        let said = set.draw(json!({ "path": path }));
        assert!(said.is_error && said.text.contains(why), "{}", said.text);
    }
}

#[test]
fn what_cant_be_drawn_is_refused_before_anything_is() {
    let set = Set::new();
    let jpg = set.file("x.jpg");
    for (args, why) in [
        (json!({"path": "relative.png"}), "absolute"),
        (json!({"path": "../up.png"}), "absolute"),
        (json!({"path": jpg}), ".png"),
        (json!({"width": 100}), "320"),
        (json!({"scale": 9}), "1, 2 or 3"),
        (json!({"pr": "just words"}), "`pr` must be"),
        (json!({"pr": "r#7"}), "`pr` must be"),
        (json!({"placement": "pin"}), "comment"),
        (json!({"id": "nope"}), "clawban_canvas_list"),
    ] {
        let said = set.draw(args);
        assert!(
            said.is_error && said.text.contains(why),
            "{why}: {}",
            said.text
        );
    }
    assert!(set.rig.canvases.drawn().is_empty());
    assert!(!jpg.exists());
}

#[test]
fn a_page_that_cant_be_drawn_or_is_too_long_says_so() {
    let set = Set::drawing(|r| r.failure = Some(PortError("Nothing matches #nope.".to_owned())));
    let file = set.file("a.png");
    let said = set.draw(json!({"selector": "#nope", "path": file}));
    assert!(
        said.is_error && said.text.contains("#nope"),
        "{}",
        said.text
    );
    assert!(!file.exists());

    let set = Set::drawing(|r| r.is_cut_off = true);
    let said = set.draw(json!({})).text;
    assert!(said.contains("the bottom is cut off"), "{said}");
    assert_eq!(data_of(&said)["truncated"], true);
}

#[test]
fn a_picture_is_put_on_a_pull_request_once() {
    let set = set_on(Rig::live(FakeLookups::default()));
    set.rig.hands.take();
    let file = set.file("a.png");
    let said = set.draw(json!({"pr": "o/r#5", "caption": "Status", "path": file}));
    assert!(!said.is_error, "{}", said.text);
    for part in ["Put it on o/r#5 as a new comment", "![Plan]("] {
        assert!(said.text.contains(part), "{}", said.text);
    }
    let posted = &data_of(&said.text)["posted"];
    assert_eq!(
        (&posted["pr"], &posted["placement"]),
        (&json!("o/r#5"), &json!("comment"))
    );
    assert_eq!(set.rig.hands.take().len(), 1);
    assert!(is_a_picture(&file));

    let said = set.draw(json!({"pr": "https://github.com/o/r/pull/5", "placement": "description"}));
    assert!(
        said.text.contains("as part of the description"),
        "{}",
        said.text
    );
}

#[test]
fn a_dry_run_keeps_the_picture_and_puts_it_nowhere() {
    let set = set_on(Rig::dry_run(Quiet::default()));
    let file = set.file("a.png");
    let said = set.draw(json!({"pr": "o/r#5", "path": file}));
    assert!(!said.is_error, "{}", said.text);
    assert!(said.text.contains("This is a dry run"), "{}", said.text);
    assert!(data_of(&said.text)["posted"].is_null());
    assert!(is_a_picture(&file));
}

#[test]
fn a_picture_that_couldnt_be_posted_is_kept() {
    let set = set_on(Rig::live(FakeLookups::default()));
    *set.rig.hands.github_failure.lock().unwrap() = Some("run gh auth login".to_owned());
    let file = set.file("a.png");
    let said = set.draw(json!({"pr": "o/r#5", "path": file}));
    assert!(!said.is_error, "the picture was made: {}", said.text);
    assert!(said.text.contains("NOT put on o/r#5"), "{}", said.text);
    let data = data_of(&said.text);
    assert!(
        data["post_error"]
            .as_str()
            .unwrap()
            .contains("gh auth login")
    );
    assert!(is_a_picture(&file));
}

#[test]
fn every_role_draws_its_own_boards_canvases_only() {
    let set = Set::new();
    let (rig, board) = (&set.rig, set.board);
    rig.board("Other");
    let card = rig.card(board, "C", "");
    rig.agent(card, |agent| agent.rex = Some(crate::testing::pane("card")));
    rig.captain(board, in_rex("captain"));
    rig.minion(board, in_rex("minion"));
    for (role, card, block) in [
        (PaneRole::Captain, None, "captain"),
        (PaneRole::Minion, None, "minion"),
        (PaneRole::Card, Some(card), "card"),
    ] {
        let caller = token(role, board, card, block);
        let from = From::Token(&caller);
        let args = json!({"id": set.canvas, "path": set.file(&format!("{block}.png"))});
        rig.ok(from, PNG, args);
        let said = rig.refused(from, PNG, json!({"board": "Other"}));
        assert!(said.contains("Access denied"), "{block}: {said}");
    }
    // A card agent finds the canvas, but neither reads nor changes its page.
    let caller = token(PaneRole::Card, board, Some(card), "card");
    let from = From::Token(&caller);
    rig.ok(from, "clawban_canvas_list", json!({}));
    for tool in ["canvas_publish", "canvas_delete", "canvas_get"] {
        let said = rig.refused(from, &format!("clawban_{tool}"), json!({"html": "x"}));
        assert!(said.contains("not allowed"), "{tool}: {said}");
    }
}
