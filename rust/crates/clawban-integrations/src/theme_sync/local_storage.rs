//! What a Chromium app keeps in Local Storage, read from a copy of its database.
//!
//! The app has the database open, and a second user could damage it. So nothing here opens it as a database: its table
//! and log files are copied to a temporary folder as plain files, and only the copies are read. `LOCK` is never opened.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::Path;

use super::leveldb::Records;

/// The names and values of one origin.
pub type Values = BTreeMap<String, String>;

/// How often to start over when the app rearranges its files during the copy.
const TRIES: usize = 3;

/// The values of `origin`, or when it has none, of the first other origin with `telltale`.
pub(super) fn read(source: &Path, origin: &str, telltale: &str) -> io::Result<Values> {
    let copy = tempfile::tempdir()?;
    copy_files(source, copy.path())?;
    let mut records = Records::default();
    for name in data_files(copy.path())? {
        let bytes = fs::read(copy.path().join(&name))?;
        if is_log(&name) {
            records.add_log(&bytes);
        } else {
            records.add_table(&bytes);
        }
    }
    let mut origins: BTreeMap<String, Values> = BTreeMap::new();
    for (key, value) in records.into_live() {
        if let (Some((origin, name)), Some(value)) = (decode_key(&key), decode_value(&value)) {
            origins.entry(origin).or_default().insert(name, value);
        }
    }
    Ok(origins
        .remove(origin)
        .or_else(|| origins.into_values().find(|v| v.contains_key(telltale)))
        .unwrap_or_default())
}

/// Copies the files that hold data. The app may merge some into a new one meanwhile, so the copy counts only when the
/// folder still lists the same files after it.
fn copy_files(source: &Path, to: &Path) -> io::Result<()> {
    let mut last = io::Error::other("the files kept changing while they were copied");
    for _ in 0..TRIES {
        let names = data_files(source)?;
        for old in data_files(to)? {
            fs::remove_file(to.join(old))?;
        }
        let copied = names.iter().try_for_each(|name| {
            // Not `fs::copy`, which would bring permissions and attributes along.
            fs::write(to.join(name), fs::read(source.join(name))?)
        });
        match copied {
            Ok(()) if data_files(source)? == names => return Ok(()),
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => last = error,
            Err(error) => return Err(error),
        }
    }
    Err(last)
}

/// The names of the table and log files in `folder`, sorted.
fn data_files(folder: &Path) -> io::Result<Vec<String>> {
    let mut names = Vec::new();
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        if let Ok(name) = entry.file_name().into_string()
            && (is_log(&name) || is_table(&name))
            && entry.file_type()?.is_file()
        {
            names.push(name);
        }
    }
    names.sort();
    Ok(names)
}

fn has_extension(name: &str, extension: &str) -> bool {
    Path::new(name).extension().is_some_and(|e| e == extension)
}

fn is_log(name: &str) -> bool {
    has_extension(name, "log")
}

fn is_table(name: &str) -> bool {
    has_extension(name, "ldb") || has_extension(name, "sst")
}

/// `_<origin>`, a zero, then the name as [`decode_text`] reads it.
pub(super) fn decode_key(key: &[u8]) -> Option<(String, String)> {
    let key = key.strip_prefix(b"_")?;
    let end = key.iter().position(|b| *b == 0)?;
    let origin = String::from_utf8(key[..end].to_vec()).ok()?;
    let name = decode_text(&key[end + 1..])?;
    (!origin.is_empty() && !name.is_empty()).then_some((origin, name))
}

pub(super) fn decode_value(value: &[u8]) -> Option<String> {
    if value.is_empty() {
        return Some(String::new());
    }
    decode_text(value).or_else(|| String::from_utf8(value.to_vec()).ok())
}

/// Text with its encoding in front: 1 for Latin-1 (some versions wrote UTF-8), 0 for UTF-16.
fn decode_text(bytes: &[u8]) -> Option<String> {
    let (encoding, text) = bytes.split_first()?;
    match encoding {
        1 => Some(match std::str::from_utf8(text) {
            Ok(text) => text.to_owned(),
            Err(_) => text.iter().copied().map(char::from).collect(),
        }),
        0 => {
            let (units, rest) = text.as_chunks::<2>();
            let units: Vec<_> = units.iter().copied().map(u16::from_le_bytes).collect();
            rest.is_empty()
                .then(|| String::from_utf16(&units).ok())
                .flatten()
        }
        _ => None,
    }
}
