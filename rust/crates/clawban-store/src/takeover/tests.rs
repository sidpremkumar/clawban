use std::collections::BTreeMap;
use std::os::unix::fs::PermissionsExt as _;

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
    assert_eq!(backup(&root), None);

    let done = run(&home.locked(), &preferences(), NOW, SEEDS).unwrap();
    assert!(!is_due(&root));
    let after = home.files();
    for (path, content) in &before {
        assert_eq!(after.get(path), Some(content), "{}", path.display());
    }

    // The backup has the boards and what belongs to them, but no key and no token.
    let kept = below(&done.backup);
    let names: Vec<_> = kept.keys().map(|path| path.to_str().unwrap()).collect();
    assert_eq!(
        names,
        [
            WAY_BACK,
            REPORT,
            "canvases/ab12cd34ef.html",
            "digests/0A000000-0000-4000-8000-000000000001.md",
            "icons/chores.png",
            "outbox.json",
            PREFERENCES,
            "store.json",
        ]
    );
    let mode = std::fs::metadata(&done.backup)
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o700);
    assert_eq!(backup(&root), Some(done.backup.clone()));
    assert!(!String::from_utf8_lossy(&kept[Path::new(REPORT)]).contains("sample"));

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
fn the_written_way_back_gives_the_swift_app_what_it_had() {
    let home = Home::new();
    let root = home.root();
    let before = home.files();
    let done = run(&home.locked(), &preferences(), NOW, SEEDS).unwrap();
    // What this app may do to the files both apps use.
    home.put("outbox.json", br#"{"version":2,"pending":{},"batches":[]}"#);
    home.put("canvases/ab12cd34ef.html", b"<p>Newer</p>");
    std::fs::remove_file(root.path().join("icons/chores.png")).unwrap();

    let text = std::fs::read_to_string(done.backup.join(WAY_BACK)).unwrap();
    for name in MADE_HERE {
        assert!(text.contains(name), "{name}");
        std::fs::remove_file(root.path().join(name)).unwrap();
    }
    for (path, content) in below(&done.backup) {
        let first = path.components().next().unwrap().as_os_str();
        let first = first.to_str().unwrap();
        if ![WAY_BACK, REPORT, PREFERENCES].contains(&first) {
            assert!(text.contains(first), "{first}");
            home.put(path.to_str().unwrap(), &content);
        }
    }
    let after = home.files();
    for (path, content) in &before {
        assert_eq!(after.get(path), Some(content), "{}", path.display());
    }
    // What is left of this app is nothing the Swift app looks at.
    let own = done.backup.file_name().unwrap();
    let left = after.keys().filter(|path| !before.contains_key(*path));
    let left: Vec<_> = left.filter(|path| !path.starts_with(own)).collect();
    assert_eq!(
        left,
        [Path::new("store.lock"), Path::new("tokens/t3-server")]
    );

    // A later update imports again, with a backup of its own.
    assert!(is_due(&root));
    let again = run(&home.locked(), &preferences(), LATER, SEEDS).unwrap();
    assert_ne!(again.backup, done.backup);
    assert_eq!(backup(&root), Some(again.backup));
}

#[test]
fn one_that_fails_changes_nothing_and_can_be_tried_again() {
    let home = Home::new();
    let root = home.root();
    let refused = run(&home.locked(), &Fails, NOW, SEEDS).unwrap_err();
    assert!(
        matches!(refused, TakeoverError::Preferences(PrefsError::Export(_))),
        "{refused}"
    );
    assert!(is_due(&root) && !root.settings().exists());
    assert_eq!(backup(&root), None, "it isn't a whole one");

    // It stopped just before the boards were written: the settings are there already.
    run(&home.locked(), &preferences(), NOW, SEEDS).unwrap();
    std::fs::remove_file(root.workspace()).unwrap();
    let done = run(&home.locked(), &preferences(), LATER, SEEDS).unwrap();
    assert!(done.preferences.is_none());

    let again = run(&home.locked(), &preferences(), LATER, SEEDS).unwrap_err();
    assert!(matches!(
        again,
        TakeoverError::Import(ImportError::AlreadyThere)
    ));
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
