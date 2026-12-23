use clawban_domain::board::column::Column;
use clawban_domain::board::{Board, PERSONAL_COLUMNS};
use clawban_domain::card::{Card, Priority};
use clawban_domain::ids::{CardId, ColumnId};
use clawban_domain::time::Timestamp;
use proptest::prelude::*;
use serde_json::{Value, json};

use super::*;
use crate::migrate::{Context, Schema};
use crate::paths::DataRoot;
use crate::seed::Seed;
use crate::testing::{NOW, fixture};
use crate::workspace::file::{LoadError, load, save};
use crate::workspace::linear::AgreedIssue;

struct Folder {
    _dir: tempfile::TempDir,
    root: DataRoot,
}

fn folder() -> Folder {
    let dir = tempfile::tempdir().unwrap();
    let root = DataRoot::new(dir.path().join("data")).unwrap();
    root.create().unwrap();
    Folder { _dir: dir, root }
}

impl Folder {
    fn write(&self, file: &Value) {
        std::fs::write(self.root.workspace(), file.to_string()).unwrap();
    }

    fn json(&self) -> Value {
        serde_json::from_slice(&std::fs::read(self.root.workspace()).unwrap()).unwrap()
    }

    fn load(&self) -> Result<Option<file::Loaded>, LoadError> {
        load(&self.root, Context::new(NOW, Seed::fixed([1; 16])))
    }

    fn open(&self) -> Workspace {
        self.load().unwrap().unwrap().workspace
    }

    fn names(&self) -> Vec<String> {
        let entries = std::fs::read_dir(self.root.path()).unwrap();
        let mut names: Vec<String> = entries
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }
}

fn board(n: u8) -> Board {
    let columns = PERSONAL_COLUMNS.iter().zip(1..);
    let columns = columns.map(|((name, role), i)| {
        let id = ColumnId::from_bytes([n + i; 16]);
        serde_json::from_value::<Column>(json!({ "id": id, "name": name, "role": role })).unwrap()
    });
    Board::new(
        BoardId::from_bytes([n; 16]),
        format!("Board {n}"),
        columns.collect(),
        NOW,
    )
}

fn card(n: u8, on: &Board) -> Card {
    Card::new(
        CardId::from_bytes([n; 16]),
        on.id,
        on.columns[0].id,
        format!("Card {n}"),
        NOW,
    )
}

fn sample() -> Workspace {
    let boards = vec![board(10), board(20)];
    let mission = Mission::new(
        clawban_domain::ids::MissionId::from_bytes([3; 16]),
        "Ship",
        "Ship it",
        NOW,
    );
    Workspace {
        cards: vec![card(1, &boards[0]), card(2, &boards[1])].into(),
        missions: BTreeMap::from([(boards[0].id, vec![mission].into())]),
        boards: boards.into(),
        ..Workspace::default()
    }
}

/// A saved file with keys no build knows, as a newer build would have written them.
fn with_future_keys(folder: &Folder) {
    save(&folder.root, &sample()).unwrap();
    let mut file = folder.json();
    file["minor"] = 7.into();
    file["futureTopLevel"] = 42.into();
    file["boards"][0]["futureShelf"] = json!([{ "title": "Ship it" }]);
    file["cards"][0]["futureCardField"] = "keep me".into();
    let board = file["boards"][0]["id"].as_str().unwrap().to_owned();
    file["missions"][board][0]["futureMissionField"] = json!({ "a": [1, null] });
    folder.write(&file);
}

#[test]
fn what_linear_agreed_on_is_saved_and_a_damaged_part_is_named() {
    let folder = folder();
    let mut workspace = sample();
    let agreed = AgreedIssue {
        title: "Ship it".into(),
        description: String::new(),
        priority: Priority::High,
        due: Some("2026-02-03".into()),
        state: Some("state-1".into()),
    };
    let issues = BTreeMap::from([("issue-1".into(), agreed)]);
    workspace
        .linear_sync
        .insert(workspace.boards[0].id, issues.into());
    save(&folder.root, &workspace).unwrap();
    assert_eq!(folder.open(), workspace);

    let mut file = folder.json();
    file["linearSync"] = "gone".into();
    folder.write(&file);
    let error = folder.load().unwrap_err();
    assert!(error.to_string().contains("(linearSync)"), "{error}");
}

// UnknownStoreFieldsTests
#[test]
fn saving_keeps_keys_this_build_does_not_know() {
    let folder = folder();
    with_future_keys(&folder);
    let before = folder.json();
    save(&folder.root, &folder.open()).unwrap();
    assert_eq!(folder.json(), before);
}

#[test]
fn kept_keys_survive_repeated_saves() {
    let folder = folder();
    with_future_keys(&folder);
    let before = folder.json();
    for _ in 0..3 {
        save(&folder.root, &folder.open()).unwrap();
    }
    assert_eq!(folder.json(), before);
}

#[test]
fn the_store_still_reads_what_it_writes() {
    let folder = folder();
    with_future_keys(&folder);
    let first = folder.open();
    save(&folder.root, &first).unwrap();
    assert_eq!(folder.open(), first);
}

#[test]
fn nothing_unknown_leaves_the_encoding_untouched() {
    let folder = folder();
    save(&folder.root, &sample()).unwrap();
    let written = std::fs::read(folder.root.workspace()).unwrap();
    let read = folder.open();
    assert!(read.unknown().is_empty());
    save(&folder.root, &read).unwrap();
    assert_eq!(std::fs::read(folder.root.workspace()).unwrap(), written);
}

#[test]
fn a_known_key_is_never_overwritten() {
    let folder = folder();
    with_future_keys(&folder);
    let mut workspace = folder.open();
    let first = workspace.boards[0].id;
    workspace.boards.get_mut(first).unwrap().name = "New".into();
    // As if this build had learnt the field since.
    let kept = workspace.unknown.edit().boards.get_mut(&first).unwrap();
    kept.insert("name".into(), "Old".into());
    workspace
        .unknown
        .edit()
        .top
        .insert("boards".into(), json!([]));
    save(&folder.root, &workspace).unwrap();
    let file = folder.json();
    assert_eq!(file["boards"][0]["name"], "New");
    assert_eq!(file["boards"].as_array().unwrap().len(), 2);
    assert_eq!(file["futureTopLevel"], 42);
}

#[test]
fn a_deleted_board_takes_its_unknown_keys_with_it() {
    let folder = folder();
    save(&folder.root, &sample()).unwrap();
    let mut file = folder.json();
    file["boards"][0]["extra"] = 1.into();
    file["boards"][1]["extra"] = 2.into();
    folder.write(&file);
    let mut workspace = folder.open();
    workspace.boards.remove(workspace.boards[0].id);
    save(&folder.root, &workspace).unwrap();
    let file = folder.json();
    assert_eq!(file["boards"].as_array().unwrap().len(), 1);
    assert_eq!(file["boards"][0]["extra"], 2);
}

#[test]
fn a_newer_major_is_refused_and_left_alone() {
    let folder = folder();
    let newer = br#"{"schema":4,"boards":"whatever comes next"}"#;
    std::fs::write(folder.root.workspace(), newer).unwrap();
    let error = folder.load().unwrap_err();
    assert!(matches!(error, LoadError::Newer { found: 4 }), "{error}");
    assert_eq!(std::fs::read(folder.root.workspace()).unwrap(), newer);
    assert_eq!(folder.names(), ["workspace.json"]);
}

#[test]
fn an_undecodable_file_is_copied_once_and_never_overwritten() {
    let secret = "a private title";
    for broken in [
        "{ not json".to_owned(),
        "[]".to_owned(),
        r#"{"boards":[],"cards":[]}"#.to_owned(),
        r#"{"schema":3,"cards":[]}"#.to_owned(),
        format!(r#"{{"schema":3,"boards":[{{"id":"{secret}"}}],"cards":[]}}"#),
    ] {
        let folder = folder();
        std::fs::write(folder.root.workspace(), &broken).unwrap();
        for _ in 0..2 {
            let error = folder.load().unwrap_err();
            assert!(!error.to_string().contains(secret), "{error}");
            let LoadError::Unreadable { copy, .. } = error else {
                panic!("{error}")
            };
            assert_eq!(std::fs::read_to_string(copy).unwrap(), broken);
        }
        let left = std::fs::read_to_string(folder.root.workspace()).unwrap();
        assert_eq!(left, broken);
        assert_eq!(
            folder.names(),
            [
                "workspace.json",
                "workspace.unreadable-20260101T000000Z.json"
            ]
        );
    }
}

#[test]
fn an_older_file_is_migrated_and_a_copy_stays() {
    let folder = folder();
    let old = fixture("migrate/1-before.json");
    std::fs::write(folder.root.workspace(), &old).unwrap();
    let loaded = folder.load().unwrap().unwrap();
    assert_eq!(loaded.migrated_from, Some(Schema { major: 1, minor: 0 }));
    assert_eq!(loaded.workspace.boards.len(), 2);
    let copy = folder
        .root
        .path()
        .join("workspace.schema1-20260101T000000Z.json");
    assert_eq!(std::fs::read(copy).unwrap(), old);

    save(&folder.root, &loaded.workspace).unwrap();
    let again = folder.load().unwrap().unwrap();
    assert_eq!(again.migrated_from, None);
    assert_eq!(again.workspace, loaded.workspace);
}

#[test]
fn no_file_is_no_workspace() {
    let folder = folder();
    assert!(folder.load().unwrap().is_none());
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]
    #[test]
    fn any_workspace_reads_back_as_it_was(
        titles in proptest::collection::vec(".{0,40}", 1..6),
        // Halves and quarters: serde_json reads other fractions to within the last bit.
        orders in proptest::collection::vec(-4000i32..4000, 6),
        millis in 0i64..4_000_000_000_000,
    ) {
        let folder = folder();
        let mut workspace = sample();
        let on = workspace.boards[1].clone();
        for (i, title) in titles.iter().enumerate() {
            let mut new = card(100 + u8::try_from(i).unwrap(), &on);
            new.title = title.clone();
            new.sort_order = f64::from(orders[i]) / 4.0;
            new.due_date = Some(Timestamp::from_unix_millis(millis));
            workspace.cards.push(new);
        }
        save(&folder.root, &workspace).unwrap();
        prop_assert_eq!(folder.open(), workspace);
    }
}

#[test]
fn the_origin_is_saved_only_when_the_boards_are_real() {
    let folder = folder();
    save(&folder.root, &sample()).unwrap();
    assert!(folder.json().get("origin").is_none());
    assert_eq!(folder.open().origin, Origin::Own);

    let imported = Workspace {
        origin: Origin::ImportedFromReal,
        ..sample()
    };
    save(&folder.root, &imported).unwrap();
    assert_eq!(folder.json()["origin"], "importedFromReal");
    assert_eq!(folder.open(), imported);

    // Guessing here could let the app act on real boards.
    let mut file = folder.json();
    file["origin"] = "elsewhere".into();
    folder.write(&file);
    let error = folder.load().unwrap_err();
    assert!(matches!(error, LoadError::Unreadable { part, .. } if part == "origin"));
}
