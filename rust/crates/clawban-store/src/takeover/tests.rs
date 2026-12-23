use std::collections::BTreeMap;
use std::os::unix::fs::PermissionsExt as _;
use std::path::PathBuf;

use clawban_domain::time::SystemClock;

use super::*;
use crate::store::Store;
use crate::testing::{NOW, fixture};
use crate::workspace::Origin;

const SEEDS: [Seed; 2] = [Seed::fixed([7; 16]), Seed::fixed([8; 16])];
const LATER: Timestamp = Timestamp::from_unix_millis(NOW.unix_millis() + 60_000);

/// A home folder as the Swift app left it.
struct Home(tempfile::TempDir);

impl Home {
    fn new() -> Self {
        let home = Self(tempfile::tempdir().unwrap());
        home.put("store.json", &fixture("v0.1.147-store.json"));
        home.put("canvases/ab12cd34ef.html", b"<p>Plan</p>");
        home.put("icons/chores.png", b"png");
        home.put(
            "digests/0A000000-0000-4000-8000-000000000001.md",
            b"# Digest",
        );
        home.put(
            "outbox.json",
            br#"{"pending":{},"retrying":[],"deadLetters":[]}"#,
        );
        home.put("secrets.json", br#"{"linear-api-key":"sample"}"#);
        home.put("t3-token", b"sample-t3\n");
        home.put("tokens/registry.json", b"[]");
        home.put("attachments/a.txt", b"a");
        home
    }

    fn root(&self) -> DataRoot {
        DataRoot::of_the_shipped_app(self.0.path()).unwrap()
    }

    fn put(&self, path: &str, content: &[u8]) {
        let path = self.root().path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    }

    fn locked(&self) -> LockedRoot {
        LockedRoot::acquire(self.root()).unwrap()
    }

    /// The folders the backups are in, oldest first.
    fn backups(&self) -> Vec<PathBuf> {
        let entries = std::fs::read_dir(self.root().path()).unwrap();
        let paths = entries.map(|entry| entry.unwrap().path());
        let is_one = |path: &PathBuf| {
            let name = path.file_name().unwrap().to_str().unwrap();
            name.starts_with(BACKUP)
        };
        let mut backups: Vec<_> = paths.filter(is_one).collect();
        backups.sort();
        backups
    }

    /// Every file and what is in it.
    fn files(&self) -> BTreeMap<PathBuf, Vec<u8>> {
        below(self.root().path())
    }
}

fn below(folder: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut files = BTreeMap::new();
    let mut left = vec![folder.to_owned()];
    while let Some(path) = left.pop() {
        if path.is_dir() {
            left.extend(std::fs::read_dir(&path).unwrap().map(|e| e.unwrap().path()));
        } else {
            let content = std::fs::read(&path).unwrap();
            files.insert(path.strip_prefix(folder).unwrap().to_owned(), content);
        }
    }
    files
}

fn preferences() -> ExportedFile {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    ExportedFile(folder.join("prefs-all.plist"))
}

/// Everything a whole backup has.
const BACKED_UP: [&str; 7] = [
    REPORT,
    "canvases/ab12cd34ef.html",
    "digests/0A000000-0000-4000-8000-000000000001.md",
    "icons/chores.png",
    "outbox.json",
    PREFERENCES,
    "store.json",
];

/// Checks that the backup in `folder` is whole and holds what the Swift app had.
fn assert_whole(folder: &Path, before: &BTreeMap<PathBuf, Vec<u8>>) {
    let kept = below(folder);
    let names: Vec<_> = kept.keys().map(|path| path.to_str().unwrap()).collect();
    assert_eq!(names, BACKED_UP);
    for (path, content) in &kept {
        if ![REPORT, PREFERENCES].contains(&path.to_str().unwrap()) {
            assert_eq!(before.get(path), Some(content), "{}", path.display());
        }
    }
}

struct Fails;

impl PrefsExporter for Fails {
    fn export(&self, _: &Path) -> std::io::Result<()> {
        Err(std::io::Error::other("no answer"))
    }
}

#[test]
fn it_backs_up_and_imports_without_changing_a_file_of_the_swift_apps() {
    let home = Home::new();
    let root = home.root();
    let before = home.files();
    assert!(is_due(&root));

    let done = run(&home.locked(), &preferences(), NOW, SEEDS).unwrap();
    assert!(!is_due(&root));
    let after = home.files();
    for (path, content) in &before {
        assert_eq!(after.get(path), Some(content), "{}", path.display());
    }

    // The backup has the boards and what belongs to them, but no key and no token.
    let [backup] = &home.backups()[..] else {
        panic!("one backup");
    };
    assert_whole(backup, &before);
    let mode = std::fs::metadata(backup).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o700);
    let report = std::fs::read_to_string(backup.join(REPORT)).unwrap();
    assert!(!report.contains("sample"));

    let boards = done.boards.boards;
    assert!(boards.imported > 0 && boards.imported == boards.found);
    assert!(!done.preferences.unwrap().imported.is_empty());
    let settings = root.settings();
    assert!(settings.is_file());
    assert_eq!(std::fs::read(root.t3_token()).unwrap(), b"sample-t3\n");
    let (store, _) = Store::open(home.locked(), &SystemClock).unwrap();
    assert_eq!(store.snapshot().boards.iter().count(), boards.imported);
    // It is the only app on them: nothing keeps it from acting.
    assert_eq!(store.snapshot().origin, Origin::Own);
}

#[test]
fn one_that_fails_changes_nothing_and_can_be_tried_again() {
    let home = Home::new();
    let root = home.root();
    let before = home.files();
    let refused = run(&home.locked(), &Fails, NOW, SEEDS).unwrap_err();
    assert!(
        matches!(refused, TakeoverError::Preferences(PrefsError::Export(_))),
        "{refused}"
    );
    assert!(is_due(&root) && !root.settings().exists());

    let done = run(&home.locked(), &preferences(), LATER, SEEDS).unwrap();
    assert!(done.boards.boards.imported > 0 && done.preferences.is_some());
    let [_, whole] = &home.backups()[..] else {
        panic!("each attempt has its own");
    };
    assert_whole(whole, &before);
}

#[test]
fn one_cut_short_before_the_boards_were_written_starts_over() {
    let home = Home::new();
    let root = home.root();
    let before = home.files();
    let first = run(&home.locked(), &preferences(), NOW, SEEDS).unwrap();
    // The boards are written last: without them it is as if the app had been killed just before.
    std::fs::remove_file(root.workspace()).unwrap();
    let settings = std::fs::read(root.settings()).unwrap();
    assert!(is_due(&root));

    let done = run(&home.locked(), &preferences(), LATER, SEEDS).unwrap();
    assert_eq!(done.boards.boards, first.boards.boards);
    assert!(done.preferences.is_none(), "they were brought over already");
    assert_eq!(std::fs::read(root.settings()).unwrap(), settings);
    let backups = home.backups();
    assert_eq!(backups.len(), 2);
    for backup in &backups {
        assert_whole(backup, &before);
    }
    let after = home.files();
    for (path, content) in &before {
        assert_eq!(after.get(path), Some(content), "{}", path.display());
    }

    let again = run(&home.locked(), &preferences(), LATER, SEEDS).unwrap_err();
    assert!(matches!(
        again,
        TakeoverError::Import(ImportError::AlreadyThere)
    ));
    assert_eq!(home.backups(), backups, "boards that are here need none");
}

#[test]
fn boards_that_cant_be_read_are_left_alone() {
    let home = Home::new();
    home.put("store.json", b"{ cut off");
    let before = home.files();
    let refused = run(&home.locked(), &preferences(), NOW, SEEDS).unwrap_err();
    assert!(matches!(refused, TakeoverError::Import(_)), "{refused}");
    let mut after = home.files();
    after.remove(Path::new("store.lock"));
    assert_eq!(after, before);
}
