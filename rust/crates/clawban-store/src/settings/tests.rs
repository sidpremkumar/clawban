use serde_json::{Value, json};

use super::ui_state::UiState;
use super::*;
use crate::paths::DataRoot;
use crate::testing::NOW;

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

fn read(folder: &Folder) -> Value {
    serde_json::from_slice(&std::fs::read(folder.root.settings()).unwrap()).unwrap()
}

fn copies(folder: &Folder) -> usize {
    let entries = std::fs::read_dir(folder.root.path()).unwrap();
    entries
        .filter(|e| {
            let name = e.as_ref().unwrap().file_name();
            name.to_string_lossy().contains(".unreadable-")
        })
        .count()
}

#[test]
fn settings_read_back_as_they_were() {
    let folder = folder();
    let mut saved = Saved::<Settings>::load(&folder.root, NOW).unwrap();
    assert_eq!(saved.value, Settings::default());
    saved.value.missions.max_parallel_stages = 40;
    saved.value.appearance.role_colors =
        BTreeMap::from([(RoleKey(ColumnRole::Done), HexColor::parse("#0f8").unwrap())]);
    saved.save().unwrap();
    let again = Saved::<Settings>::load(&folder.root, NOW).unwrap();
    assert_eq!(again.value, saved.value);
    assert_eq!(again.value.missions.max_parallel().get(), 12);
    assert_eq!(Settings::default().missions.max_parallel().get(), 2);

    // Clearing a map clears it on disk too.
    let mut again = again;
    again.value.appearance.role_colors.clear();
    again.save().unwrap();
    assert_eq!(read(&folder)["appearance"]["roleColors"], json!({}));
}

#[test]
fn a_newer_minors_fields_and_number_are_kept() {
    let folder = folder();
    let newer = json!({ "schema": 1, "minor": 4, "app": { "betaUpdates": true, "later": 1 }, "future": { "a": 2 } });
    std::fs::write(folder.root.settings(), newer.to_string()).unwrap();
    let mut saved = Saved::<Settings>::load(&folder.root, NOW).unwrap();
    assert!(saved.value.app.beta_updates);
    saved.value.app.beta_updates = false;
    saved.save().unwrap();
    let file = read(&folder);
    assert_eq!((&file["schema"], &file["minor"]), (&json!(1), &json!(4)));
    assert_eq!(file["app"]["later"], 1);
    assert_eq!(file["app"]["betaUpdates"], false);
    assert_eq!(file["future"], json!({ "a": 2 }));
    assert_eq!(copies(&folder), 0);
}

#[test]
fn a_newer_major_is_refused_and_left_alone() {
    let folder = folder();
    let newer = r#"{"schema":2}"#;
    std::fs::write(folder.root.settings(), newer).unwrap();
    let error = Saved::<Settings>::load(&folder.root, NOW).unwrap_err();
    assert!(matches!(error, SettingsError::Newer { found: 2, .. }));
    let left = std::fs::read_to_string(folder.root.settings()).unwrap();
    assert_eq!(left, newer);
}

#[test]
fn a_value_that_does_not_read_falls_back_alone_and_a_copy_stays() {
    let folder = folder();
    let broken = json!({ "schema": 1, "app": { "betaUpdates": "maybe", "tourSeen": true }, "grafana": { "url": "https://example.com" } });
    std::fs::write(folder.root.settings(), broken.to_string()).unwrap();
    let saved = Saved::<Settings>::load(&folder.root, NOW).unwrap();
    assert!(!saved.value.app.beta_updates && saved.value.app.tour_seen);
    assert_eq!(saved.value.grafana.url, "https://example.com");
    assert_eq!(copies(&folder), 1);

    std::fs::write(folder.root.settings(), "not json").unwrap();
    let saved = Saved::<Settings>::load(&folder.root, NOW).unwrap();
    assert_eq!(saved.value, Settings::default());
    assert_eq!(copies(&folder), 2);
}

#[test]
fn ui_state_has_a_file_of_its_own() {
    let folder = folder();
    let mut saved = Saved::<UiState>::load(&folder.root, NOW).unwrap();
    assert_eq!(saved.value.effective_zoom(), 1.0);
    assert!(saved.value.collapsed.completed_boards);
    saved.value.zoom = 9.0;
    saved.save().unwrap();
    assert!(folder.root.ui_state().exists() && !folder.root.settings().exists());
    let again = Saved::<UiState>::load(&folder.root, NOW).unwrap();
    assert_eq!(again.value.effective_zoom(), 1.8);
}
