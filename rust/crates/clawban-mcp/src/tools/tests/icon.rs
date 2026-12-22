use std::path::PathBuf;

use clawban_domain::board::BoardIcon;
use clawban_domain::ids::BoardId;
use clawban_engine::command::BoardCommand;
use clawban_engine::ports::fakes::FakeLookups;

use super::*;

const PNG: &[u8] = b"\x89PNG\r\n\x1a\nsample";

fn set(rig: &Rig, args: Value) -> crate::registry::Reply {
    let mut args = args;
    args["board"] = json!("icons");
    rig.call(From::User, "clawban_set_board_icon", args)
}

fn icon(rig: &Rig, board: BoardId) -> Option<BoardIcon> {
    rig.engine.view().board(board).unwrap().icon.clone()
}

/// The image file the board uses.
fn file(rig: &Rig, board: BoardId) -> PathBuf {
    let Some(BoardIcon::Image { file_name }) = icon(rig, board) else {
        panic!("no image");
    };
    assert!(
        file_name.starts_with(&format!("{board}-")) && file_name.ends_with(".png"),
        "{file_name}"
    );
    let folder = rig.engine.root().path();
    let mut found = std::fs::read_dir(folder)
        .unwrap()
        .map(|f| f.unwrap().path().join(&file_name));
    found.find(|f| f.exists()).unwrap()
}

#[test]
fn an_emoji_is_set_and_cleared() {
    let rig = Rig::new();
    let board = rig.board("Icons");
    let answer = set(&rig, json!({"emoji": "🚀 rocket"}));
    assert!(!answer.is_error, "{}", answer.text);
    assert_eq!(icon(&rig, board), Some(BoardIcon::Emoji("🚀".to_owned())));
    assert!(answer.text.contains(&format!("clawban://board/{board}")));
    assert_eq!(data(&answer.text)["icon"]["emoji"], "🚀");
    for wrong in [
        json!({"emoji": ":tada:"}),
        json!({"emoji": "🚀", "clear": true}),
        json!({}),
    ] {
        assert!(set(&rig, wrong).is_error);
    }
    for whole in ["👩🏽‍🚀", "🇳🇱", "❤️"] {
        let answer = set(&rig, json!({"emoji": format!("{whole}🚀")}));
        assert!(!answer.is_error, "{}", answer.text);
        assert_eq!(icon(&rig, board), Some(BoardIcon::Emoji(whole.to_owned())));
    }
    assert!(!set(&rig, json!({"clear": true})).is_error);
    assert_eq!(icon(&rig, board), None);
}

#[test]
fn an_image_on_the_web_goes_through_the_guard() {
    let rig = Rig::new();
    let board = rig.board("Icons");
    let answer = set(&rig, json!({"image_url": "https://example.com/a.png"}));
    assert!(answer.text.contains("to a PNG image."), "{}", answer.text);
    assert!(file(&rig, board).exists());

    let dry = FakeLookups {
        is_picture_refused: true,
        ..FakeLookups::sample()
    };
    let rig = Rig::beside(dry);
    let board = rig.board("Icons");
    assert!(set(&rig, json!({"image_url": "https://example.com/a.png"})).is_error);
    assert_eq!(icon(&rig, board), None);
}

#[test]
fn only_a_whole_path_to_an_image_is_taken() {
    let rig = Rig::new();
    let board = rig.board("Icons");
    let dir = tempfile::tempdir().unwrap();
    let fake = dir.path().join("fake.png");
    std::fs::write(&fake, "definitely not a png").unwrap();
    let missing = dir.path().join("missing.png");
    for (path, why) in [
        (fake.to_str().unwrap(), "image"),
        (missing.to_str().unwrap(), "No image file at"),
        (dir.path().to_str().unwrap(), "No image file at"),
        ("icon.png", "image_path must be an absolute path."),
    ] {
        let answer = set(&rig, json!({"image_path": path}));
        assert!(
            answer.is_error && answer.text.contains(why),
            "{path}: {}",
            answer.text
        );
    }
    assert_eq!(icon(&rig, board), None);
}

#[test]
fn a_replaced_image_is_deleted() {
    let rig = Rig::new();
    let board = rig.board("Icons");
    let dir = tempfile::tempdir().unwrap();
    let picture = dir.path().join("picture.img");
    std::fs::write(&picture, PNG).unwrap();
    let by_path = json!({"image_path": picture.to_str().unwrap()});
    assert!(!set(&rig, by_path.clone()).is_error);
    let first = file(&rig, board);
    set(&rig, json!({"emoji": "🧹"}));
    assert!(!first.exists());
    set(&rig, by_path);
    let second = file(&rig, board);
    rig.run(BoardCommand::Delete(board));
    assert!(!second.exists(), "a deleted board takes its image along");
}
