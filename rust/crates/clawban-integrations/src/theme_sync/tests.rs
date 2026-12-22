use std::os::unix::fs::MetadataExt;

use proptest::prelude::*;

use super::leveldb::Records;
use super::*;

const APP: &str = "t3code://app";

fn varint(mut value: usize, out: &mut Vec<u8>) {
    while value >= 0x80 {
        out.push((value & 0x7F) as u8 | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

fn sized(bytes: &[u8], out: &mut Vec<u8>) {
    varint(bytes.len(), out);
    out.extend_from_slice(bytes);
}

fn key(origin: &str, name: &str) -> Vec<u8> {
    [b"_", origin.as_bytes(), &[0, 1], name.as_bytes()].concat()
}

fn value(text: &str) -> Vec<u8> {
    [&[1], text.as_bytes()].concat()
}

/// A log's records for one write, split over blocks as LevelDB does. `None` deletes the key.
fn log(first: u64, writes: &[(&str, Option<&str>)]) -> Vec<u8> {
    let mut batch = first.to_le_bytes().to_vec();
    batch.extend(u32::try_from(writes.len()).unwrap().to_le_bytes());
    for (name, text) in writes {
        batch.push(u8::from(text.is_some()));
        sized(&key(APP, name), &mut batch);
        if let Some(text) = text {
            sized(&value(text), &mut batch);
        }
    }
    let pieces: Vec<_> = batch.chunks(32 * 1024 - 7).collect();
    let mut out = Vec::new();
    for (i, piece) in pieces.iter().enumerate() {
        let kind = match (i, i + 1 == pieces.len()) {
            (0, true) => 1,
            (0, false) => 2,
            (_, false) => 3,
            (_, true) => 4,
        };
        out.extend([0; 4]);
        out.extend(u16::try_from(piece.len()).unwrap().to_le_bytes());
        out.push(kind);
        out.extend_from_slice(piece);
    }
    out
}

/// A table with one block, packed as Snappy literals when `packed`.
fn table(entries: &[(&str, u64, &str)], packed: bool) -> Vec<u8> {
    fn block(pairs: &[(Vec<u8>, Vec<u8>)]) -> Vec<u8> {
        let mut out = Vec::new();
        for (key, value) in pairs {
            for size in [0, key.len(), value.len()] {
                varint(size, &mut out);
            }
            out.extend_from_slice(key);
            out.extend_from_slice(value);
        }
        out.extend([0, 0, 0, 0, 1, 0, 0, 0]);
        out
    }
    fn literals(block: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        varint(block.len(), &mut out);
        for piece in block.chunks(60) {
            out.push((piece.len() as u8 - 1) << 2);
            out.extend_from_slice(piece);
        }
        out
    }
    let pairs: Vec<_> = entries
        .iter()
        .map(|(name, sequence, text)| {
            let tag = (sequence << 8) | 1;
            let key = [key(APP, name), tag.to_le_bytes().to_vec()].concat();
            (key, value(text))
        })
        .collect();
    let mut data = block(&pairs);
    if packed {
        data = literals(&data);
    }
    let mut handle = Vec::new();
    varint(0, &mut handle);
    varint(data.len(), &mut handle);
    let index = block(&[(pairs.last().unwrap().0.clone(), handle)]);

    let mut file = data;
    file.extend([u8::from(packed), 0, 0, 0, 0]);
    let index_at = file.len();
    file.extend_from_slice(&index);
    file.extend([0; 5]);
    let mut footer = vec![0, 0];
    varint(index_at, &mut footer);
    varint(index.len(), &mut footer);
    footer.resize(40, 0);
    footer.extend([0x57, 0xFB, 0x80, 0x8B, 0x24, 0x75, 0x47, 0xDB]);
    file.extend(footer);
    file
}

/// A home for T3 Code's files, with an empty database.
fn home() -> (tempfile::TempDir, Paths) {
    let dir = tempfile::tempdir().unwrap();
    let at = |name: &str| dir.path().join(name);
    let paths = Paths {
        databases: vec![at("missing"), at("leveldb")],
        settings: at("settings.json"),
        themes: at("themes"),
        environment_id: at("environment-id"),
    };
    fs::create_dir(at("leveldb")).unwrap();
    fs::create_dir(at("themes")).unwrap();
    (dir, paths)
}

fn write(paths: &Paths, name: &str, bytes: &[u8]) {
    fs::write(paths.databases[1].join(name), bytes).unwrap();
}

fn stored(paths: &Paths) -> Values {
    local_storage::read(&paths.databases[1], ORIGIN, THEME).unwrap()
}

// T3ThemeTests
#[test]
fn snappy_unpacks_literals_and_back_references() {
    let packed = [9, 0x08, b'a', b'b', b'c', 0x09, 0x03];
    assert_eq!(snappy::unpack(&packed).unwrap(), b"abcabcabc");
    // The same copy with its distance in two bytes, then four.
    let two = [9, 0x08, b'a', b'b', b'c', 0x16, 3, 0];
    assert_eq!(snappy::unpack(&two).unwrap(), b"abcabcabc");
    let four = [9, 0x08, b'a', b'b', b'c', 0x17, 3, 0, 0, 0];
    assert_eq!(snappy::unpack(&four).unwrap(), b"abcabcabc");
    // A literal whose length takes a byte of its own.
    let long = [&[100, 60 << 2, 99][..], &[7; 100]].concat();
    assert_eq!(snappy::unpack(&long).unwrap(), [7; 100]);
    assert_eq!(
        snappy::unpack(&[9, 0x08, b'a', b'b', b'c', 0x09, 0x04]),
        None
    );
}

// T3ThemeTests
#[test]
fn chromiums_keys_and_values_are_decoded() {
    let theme = Some((APP.to_owned(), THEME.to_owned()));
    assert_eq!(local_storage::decode_key(&key(APP, THEME)), theme);
    let wide = |text: &str| -> Vec<u8> {
        let units = text.encode_utf16().flat_map(u16::to_le_bytes);
        [0].into_iter().chain(units).collect()
    };
    let wide_key = [b"_", APP.as_bytes(), &[0], &wide(THEME)].concat();
    assert_eq!(local_storage::decode_key(&wide_key), theme);
    let decoded = |bytes: &[u8]| local_storage::decode_value(bytes);
    assert_eq!(decoded(&wide("iris")).as_deref(), Some("iris"));
    assert_eq!(decoded(&[1, b'c', 0xE9]).as_deref(), Some("cé"));
    assert_eq!(decoded(&[]).as_deref(), Some(""));
    assert_eq!(local_storage::decode_key(b"META:t3code://app"), None);
}

// T3ThemeTests
#[test]
fn the_newest_write_wins_and_deletions_count() {
    for packed in [false, true] {
        let (_dir, paths) = home();
        let halves = "t3code:theme-halves:v1";
        let old = [(THEME, 10, "grove"), (halves, 11, r#"{"dark":"ocean"}"#)];
        write(&paths, "000001.ldb", &table(&old, packed));
        assert_eq!(stored(&paths)[THEME], "grove");
        let mode = "t3code:theme-appearance-mode";
        let new = [(THEME, Some("iris")), (halves, None), (mode, Some("dark"))];
        write(&paths, "000002.log", &log(20, &new));
        let expected = [(THEME, "iris"), (mode, "dark")];
        let expected = expected.map(|(k, v)| (k.to_owned(), v.to_owned()));
        assert_eq!(stored(&paths), Values::from(expected));
    }
}

#[test]
fn a_write_longer_than_a_log_block_is_put_together() {
    let (_dir, paths) = home();
    let long = "x".repeat(100_000);
    let writes = [("t3code:themes:v1", Some(&*long)), (THEME, Some("iris"))];
    write(&paths, "000001.log", &log(1, &writes));
    let stored = stored(&paths);
    assert_eq!(stored["t3code:themes:v1"], long);
    assert_eq!(stored[THEME], "iris");
}

// T3ThemeTests
#[test]
fn a_theme_for_each_appearance_and_the_users_own_themes_are_read() {
    let (_dir, paths) = home();
    let own = r##"{"name":"Ultraviolet","appearance":"dark","colors":{"canvas":"#140d24","accent":"#c084fc","odd":3}}"##;
    fs::write(paths.themes.join("ultraviolet.json"), own).unwrap();
    fs::write(paths.themes.join("broken.json"), "{").unwrap();
    let halves = r#"{"light":"ocean","dark":"ultraviolet"}"#;
    let list = r##"[{"id":"dawn","label":"dawn","variants":{"light":{"canvas":"#fff"},"dark":{"colors":{"canvas":"#000"}}}},7]"##;
    let writes = [
        (THEME, Some("iris")),
        ("t3code:theme-appearance-mode", Some("system")),
        ("t3code:theme-halves:v1", Some(halves)),
        ("t3code:themes:v1", Some(list)),
    ];
    write(&paths, "000001.log", &log(1, &writes));

    let theme = read(&paths).unwrap();
    assert_eq!(theme.id.as_deref(), Some("iris"));
    assert_eq!(theme.mode, Mode::System);
    assert_eq!(theme.light.as_deref(), Some("ocean"));
    assert_eq!(theme.dark.as_deref(), Some("ultraviolet"));
    let ids: Vec<_> = theme.custom.iter().map(|t| &*t.id).collect();
    assert_eq!(ids, ["dawn", "ultraviolet"]);
    let ultraviolet = &theme.custom[1];
    assert_eq!(ultraviolet.name, "Ultraviolet");
    assert_eq!(ultraviolet.appearance, Appearance::Dark);
    assert_eq!(ultraviolet.light, None);
    let dark = ultraviolet.dark.as_ref().unwrap();
    assert_eq!(dark["accent"], "#c084fc");
    assert_eq!(dark.len(), 2);
    assert!(theme.custom[0].light.is_some() && theme.custom[0].dark.is_some());
}

// T3ThemeTests
#[test]
fn a_newer_default_in_the_settings_counts_until_the_app_takes_it_over() {
    let (_dir, paths) = home();
    fs::write(&paths.environment_id, "env-123\n").unwrap();
    let at = "2026-12-14T10:00:00Z";
    let settings = format!(
        r#"{{"defaultTheme":"iris","defaultThemeSetAt":"{at}","defaultAppearance":"dark","defaultAppearanceSetAt":"{at}"}}"#
    );
    fs::write(&paths.settings, settings).unwrap();
    write(&paths, "000001.log", &log(1, &[(THEME, Some("grove"))]));
    let before = read(&paths).unwrap();
    assert_eq!(before.id.as_deref(), Some("iris"));
    assert_eq!(before.mode, Mode::Dark);

    let applied = format!("iris@{at}");
    let writes = [
        ("t3code:default-theme-applied:v2:env-123", Some(&*applied)),
        (THEME, Some("ember")),
    ];
    write(&paths, "000002.log", &log(10, &writes));
    assert_eq!(read(&paths).unwrap().id.as_deref(), Some("ember"));
}

#[test]
fn without_t3_code_there_is_no_theme() {
    let (_dir, paths) = home();
    assert_eq!(read(&paths), None);
}

/// Everything about a folder that opening its database would change.
fn state(folder: &Path) -> Vec<(String, Vec<u8>, u64, i64, i64, u32)> {
    let mut files: Vec<_> = fs::read_dir(folder)
        .unwrap()
        .map(|entry| {
            let entry = entry.unwrap();
            let meta = entry.metadata().unwrap();
            (
                entry.file_name().into_string().unwrap(),
                fs::read(entry.path()).unwrap(),
                meta.ino(),
                meta.mtime(),
                meta.mtime_nsec(),
                meta.mode(),
            )
        })
        .collect();
    files.sort();
    files
}

#[test]
fn reading_leaves_the_database_as_it_is_and_never_takes_its_lock() {
    let (_dir, paths) = home();
    let database = &paths.databases[1];
    write(&paths, "000001.ldb", &table(&[(THEME, 10, "grove")], true));
    write(&paths, "000002.log", &log(20, &[(THEME, Some("iris"))]));
    write(&paths, "CURRENT", b"MANIFEST-000001\n");
    write(&paths, "MANIFEST-000001", b"manifest");

    // Without a LOCK, reading and watching don't make one.
    let before = state(database);
    let mut watch = Watch::new(paths.clone());
    watch.has_changed();
    assert_eq!(read(&paths).unwrap().id.as_deref(), Some("iris"));
    assert_eq!(state(database), before);
    assert!(!database.join("LOCK").exists());

    // While T3 Code holds it, reading works, so it isn't waited for, taken or let go.
    let lock = fs::File::create(database.join("LOCK")).unwrap();
    let hold = rustix::fs::FlockOperation::NonBlockingLockExclusive;
    rustix::fs::flock(&lock, hold).unwrap();
    // Not even readable: opening it would fail the read.
    rustix::fs::fchmod(&lock, rustix::fs::Mode::empty()).unwrap();
    let ino = lock.metadata().unwrap().ino();
    assert_eq!(read(&paths).unwrap().id.as_deref(), Some("iris"));
    let after = fs::metadata(database.join("LOCK")).unwrap();
    assert_eq!((after.ino(), after.len()), (ino, 0));
    fs::remove_file(database.join("LOCK")).unwrap();
    assert_eq!(state(database), before);
}

#[test]
fn a_folder_that_cant_be_written_to_can_be_read() {
    let (_dir, paths) = home();
    let database = &paths.databases[1];
    write(&paths, "000001.log", &log(1, &[(THEME, Some("iris"))]));
    let set = |mode| {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(database, fs::Permissions::from_mode(mode)).unwrap();
    };
    set(0o500);
    let theme = read(&paths);
    set(0o700);
    assert_eq!(theme.unwrap().id.as_deref(), Some("iris"));
}

#[test]
fn a_change_is_noticed_once() {
    let (_dir, paths) = home();
    let mut watch = Watch::new(paths.clone());
    assert!(watch.has_changed());
    assert!(!watch.has_changed());
    write(&paths, "000001.log", &log(1, &[(THEME, Some("iris"))]));
    assert!(watch.has_changed());
    assert!(!watch.has_changed());
    fs::write(&paths.settings, "{}").unwrap();
    assert!(watch.has_changed());
    fs::remove_file(&paths.settings).unwrap();
    assert!(watch.has_changed());
}

proptest! {
    #[test]
    fn broken_files_never_panic(
        mut bytes in proptest::collection::vec(any::<u8>(), 0..400),
        flips in proptest::collection::vec((any::<usize>(), any::<u8>()), 0..6),
        cut in any::<usize>(),
    ) {
        let _ = snappy::unpack(&bytes);
        bytes.extend([0x57, 0xFB, 0x80, 0x8B, 0x24, 0x75, 0x47, 0xDB]);
        for mut file in [bytes, table(&[(THEME, 1, "iris")], true), log(1, &[(THEME, Some("iris"))])] {
            for (at, to) in &flips {
                let at = at % file.len();
                file[at] = *to;
            }
            file.truncate(cut % (file.len() + 1));
            let mut records = Records::default();
            records.add_table(&file);
            records.add_log(&file);
            records.into_live().for_each(drop);
        }
    }
}
