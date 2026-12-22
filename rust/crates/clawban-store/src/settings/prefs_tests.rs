use std::collections::HashSet;

use clawban_domain::ids::BoardId;
use serde_json::Value as Json;

use super::*;
use crate::paths::DataRoot;
use crate::testing::NOW;

const SEED: Seed = Seed::fixed([7; 16]);
const DOC: &str = include_str!("../../../../docs/settings-keys.md");

fn exported(name: &str) -> ExportedFile {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    ExportedFile(folder.join(name))
}

fn all() -> ImportedPrefs {
    dry_run(&exported("prefs-all.plist"), SEED).unwrap()
}

fn json<T: serde::Serialize>(value: &T) -> Json {
    serde_json::to_value(value).unwrap()
}

/// The field at `a.b.c`; `None` for a choice that isn't made.
fn at<'j>(json: &'j Json, path: &str) -> Option<&'j Json> {
    json.pointer(&format!("/{}", path.replace('.', "/")))
}

/// The fixture sets every preference to something other than its default.
#[test]
fn every_preference_reaches_the_field_it_is_listed_with() {
    let imported = all();
    let (settings, ui) = (json(&imported.settings), json(&imported.ui_state));
    let (no_settings, no_ui) = (json(&Settings::default()), json(&UiState::default()));
    for (key, home) in KEYS {
        let (value, default) = match home {
            Home::Settings(path) => (at(&settings, path), at(&no_settings, path)),
            Home::UiState(path) => (at(&ui, path), at(&no_ui, path)),
            Home::Dropped(why) => {
                assert_eq!(imported.report.dropped.get(key), Some(why));
                continue;
            }
        };
        assert!(value.is_some(), "{key}");
        assert_ne!(value, default, "{key}");
        assert!(imported.report.imported.contains(key), "{key}");
    }
    assert!(imported.report.unreadable.is_empty());
    assert_eq!(imported.report.framework, 3);
    let unknown: Vec<_> = imported.report.unrecognised.iter().collect();
    assert_eq!(unknown, ["someFutureKey"]);
}

#[test]
fn the_document_lists_every_preference_and_its_home() {
    let rows: Vec<Vec<&str>> = DOC
        .lines()
        .filter(|line| line.starts_with("| `"))
        .map(|line| line.trim_matches('|').split('|').map(str::trim).collect())
        .collect();
    let mut listed: Vec<(&str, String)> = rows
        .iter()
        .map(|row| (row[0].trim_matches('`'), row[4].to_owned()))
        .collect();
    listed.sort();
    let mut known: Vec<(&str, String)> = KEYS
        .iter()
        .map(|(key, home)| {
            let home = match home {
                Home::Settings(path) => format!("`settings.json` `{path}`"),
                Home::UiState(path) => format!("`ui-state.json` `{path}`"),
                Home::Dropped(why) => format!("dropped: {why}"),
            };
            (*key, home)
        })
        .collect();
    known.sort();
    assert_eq!(listed, known);
    let homes: HashSet<_> = KEYS.iter().map(|(key, _)| key).collect();
    assert_eq!(homes.len(), KEYS.len());
}

#[test]
fn values_keep_their_meaning() {
    let ImportedPrefs {
        settings, ui_state, ..
    } = all();
    assert!(!settings.due_today.start_captain);
    assert_eq!(settings.captain.instructions, "Be brief.");
    assert_eq!(settings.missions.max_parallel().get(), 3);
    assert_eq!(settings.review.bots, ["claude", "cursor"]);
    let actions = settings.review.actions.unwrap();
    assert_eq!(actions[0].command, "gh pr checkout $PR_NUMBER");
    assert!(!actions[1].id.is_empty(), "an id is made for one without");
    let model = settings.t3.models.captain.unwrap();
    assert_eq!(
        (model.provider.as_str(), model.model.as_str()),
        ("openRouter", "a/b")
    );
    let repo = &settings.rex.local_repos[0];
    assert!(repo.uses_clove && repo.path == "/Users/example/garden");
    let done = settings.appearance.role_colors[&RoleKey(ColumnRole::Done)];
    assert_eq!(done.to_string(), "#00FF88");

    let board: BoardId = "0A000000-0000-4000-8000-000000000001".parse().unwrap();
    assert_eq!(ui_state.boards.scroll_x[&board], 120.5);
    let panel = &ui_state.boards.captain_panels[&board];
    assert!(panel.open && panel.shipping_yard && panel.crew_open);
    assert_eq!((panel.tab, panel.width), (PanelTab::Inbox, Some(512.0)));
}

#[test]
fn no_preferences_are_the_defaults() {
    let imported = dry_run(&exported("prefs-none.plist"), SEED).unwrap();
    assert_eq!(imported.settings, Settings::default());
    assert_eq!(imported.ui_state, UiState::default());
    assert_eq!(imported.report, PrefsReport::default());
}

#[test]
fn a_value_that_does_not_read_is_named_and_the_rest_comes_across() {
    let mut prefs = Dictionary::new();
    prefs.insert("uiZoom".into(), "a private word".into());
    prefs.insert("review.mergeMethod".into(), "octopus".into());
    prefs.insert("quickAddBoard".into(), "".into());
    prefs.insert("statusColors".into(), 1.into());
    let mut scroll = Dictionary::new();
    scroll.insert("not a board".into(), 4.0.into());
    scroll.insert("0A000000-0000-4000-8000-000000000001".into(), 8.0.into());
    prefs.insert("boardScrollX".into(), Value::Dictionary(scroll));
    let imported = Reader::new(prefs, SEED).read();
    let bad: Vec<_> = imported.report.unreadable.iter().copied().collect();
    assert_eq!(bad, ["boardScrollX", "review.mergeMethod", "uiZoom"]);
    assert_eq!(imported.ui_state.boards.scroll_x.len(), 1);
    assert_eq!(imported.settings.app.quick_add_board, None);
    assert!(imported.settings.appearance.status_colors);
    let text = imported.report.to_string();
    assert!(!text.contains("private") && !text.contains("octopus"));
}

#[test]
fn preferences_are_imported_once() {
    let dir = tempfile::tempdir().unwrap();
    let root = DataRoot::new(dir.path().join("data")).unwrap();
    let locked = LockedRoot::acquire(root).unwrap();
    let broken = dir.path().join("broken.plist");
    std::fs::write(&broken, "not a list").unwrap();
    let error = import(&locked, &ExportedFile(broken), NOW, SEED).unwrap_err();
    assert!(matches!(error, PrefsError::Unreadable));

    let imported = import(&locked, &exported("prefs-all.plist"), NOW, SEED).unwrap();
    let settings = Saved::<Settings>::load(locked.root(), NOW).unwrap().value;
    assert_eq!(settings, imported.settings);
    let ui_state = Saved::<UiState>::load(locked.root(), NOW).unwrap().value;
    assert_eq!(ui_state, imported.ui_state);
    let again = import(&locked, &exported("prefs-none.plist"), NOW, SEED).unwrap_err();
    assert!(matches!(again, PrefsError::AlreadyThere));
}
