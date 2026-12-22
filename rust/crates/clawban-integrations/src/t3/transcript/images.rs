//! The images in a user's message. T3 attaches them, or names them in the text; Clawban sends some as file paths.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use clawban_domain::chat::transcript::Image;
use clawban_domain::inbox::messages::{BUSY_NOTE_MARKER, STILL_OPEN_MARKER};
use clawban_domain::mission::strings::notes::{
    BOARD_QUESTIONS_MARKER, CONTINUES_MARKER, QUESTIONS_MARKER,
};

use crate::t3::json::Object;

const IMAGE_PATH: &str = "[Attached image, sent as a file path. Open it to view it: ";
const FILE_PATH: &str = "[Attached file, sent as a file path. Open it to read it: ";
/// How the notes start that Clawban adds to what the user writes to a coordinator. They aren't for the user's bubble.
const NOTES: [&str; 5] = [
    BUSY_NOTE_MARKER,
    STILL_OPEN_MARKER,
    QUESTIONS_MARKER,
    BOARD_QUESTIONS_MARKER,
    CONTINUES_MARKER,
];
/// T3 names an image in the text as `![name](t3-context://v1/image/<id>)`.
const CONTEXT_LINK: &str = "](t3-context://v1/image/";

/// The line that sends an image to an agent as a path. The transcript shows it as the image.
pub fn image_marker(path: &Path) -> String {
    format!("{IMAGE_PATH}{}]", path.display())
}

/// The line that sends any other file to an agent as a path.
pub fn file_marker(path: &Path) -> String {
    format!("{FILE_PATH}{}]", path.display())
}

/// The user's own words, and the message's images: attached ones, those T3 names in the text, then those sent as paths.
pub(super) fn extract(text: &str, payload: Object<'_>, attachments: &Path) -> (String, Vec<Image>) {
    let (text, sent_as_paths) = path_images(&without_notes(text));
    let attached = payload.objects("attachments").filter_map(|attachment| {
        let is_image = attachment.text("type") == Some("image");
        let id = attachment.text("id").filter(|_| is_image)?;
        Some((id, stored_image(id, attachment, None, attachments)?))
    });
    let (ids, mut images): (HashSet<_>, Vec<_>) = attached.unzip();
    let (text, named) = context_images(&text, payload, &ids, attachments);
    images.extend(named);
    images.extend(sent_as_paths);
    (text, images)
}

/// `text` without the notes Clawban added. Images named after them stay.
fn without_notes(text: &str) -> String {
    let start = NOTES
        .iter()
        .filter_map(|note| text.find(&format!("\n\n{note}")))
        .min();
    let Some(start) = start else {
        return text.to_owned();
    };
    let (kept, notes) = text.split_at(start);
    let images = notes.lines().filter(|line| line.starts_with(IMAGE_PATH));
    [kept]
        .into_iter()
        .chain(images)
        .collect::<Vec<_>>()
        .join("\n")
}

/// Takes the lines that name an image's path out of `text`.
fn path_images(text: &str) -> (String, Vec<Image>) {
    if !text.contains(IMAGE_PATH) {
        return (text.to_owned(), Vec::new());
    }
    let mut kept = Vec::new();
    let mut images = Vec::new();
    for line in text.split('\n') {
        let path = line.trim().strip_prefix(IMAGE_PATH);
        match path.and_then(|path| path.strip_suffix(']')) {
            Some(path) => images.push(Image {
                name: path.rsplit('/').next().unwrap_or(path).to_owned(),
                path: path.to_owned(),
                sent_as_path: true,
            }),
            None => kept.push(line),
        }
    }
    (kept.join("\n").trim().to_owned(), images)
}

/// Takes the images T3 names out of `text`. Those in `attached` are in the message already.
fn context_images(
    text: &str,
    payload: Object<'_>,
    attached: &HashSet<&str>,
    attachments: &Path,
) -> (String, Vec<Image>) {
    if !text.contains(CONTEXT_LINK) {
        return (text.to_owned(), Vec::new());
    }
    let records = payload.object("context");
    let records = records.into_iter().flat_map(|c| c.objects("records"));
    let known: HashMap<_, _> = records
        .filter(|record| record.text("kind") == Some("image"))
        .filter_map(|record| {
            let id = record.text("attachmentId").filter(|id| !id.is_empty())?;
            let image = stored_image(id, record, record.text("label"), attachments)?;
            Some((record.text("contextId")?, (id, image)))
        })
        .collect();

    let mut seen = attached.clone();
    let mut images = Vec::new();
    let mut out = String::new();
    let mut rest = text;
    while let Some((before, id, after)) = next_context_link(rest) {
        let link = &rest[before.len()..rest.len() - after.len()];
        out.push_str(before);
        match known.get(id) {
            Some((attachment, image)) => {
                if seen.insert(attachment) {
                    images.push(image.clone());
                }
            }
            // Probably one of those attached; without any, the user should see that something is missing.
            None if attached.is_empty() => out.push_str(link),
            None => {}
        }
        rest = after;
    }
    out.push_str(rest);
    (tidied(&out), images)
}

/// The next image T3 names in `text`: what comes before it, its id, and what follows.
fn next_context_link(text: &str) -> Option<(&str, &str, &str)> {
    let mut from = 0;
    while let Some(at) = text[from..].find(CONTEXT_LINK).map(|at| from + at) {
        let after = &text[at + CONTEXT_LINK.len()..];
        let name = text[..at].rfind("![");
        let name = name.filter(|start| !text[start + 2..at].contains(']'));
        if let (Some(start), Some((id, rest))) = (name, after.split_once(')'))
            && !id.is_empty()
            && !id.contains(char::is_whitespace)
        {
            return Some((&text[..start], id, rest));
        }
        from = at + CONTEXT_LINK.len();
    }
    None
}

/// `text` without the empty lines that taking an image out left.
fn tidied(text: &str) -> String {
    let mut lines: Vec<&str> = Vec::new();
    for line in text.lines() {
        let line = if line.trim().is_empty() { "" } else { line };
        if line.is_empty() && lines.last() == Some(&"") {
            continue;
        }
        lines.push(line);
    }
    lines.join("\n").trim().to_owned()
}

/// Whether `id` could be one of T3's, and not a way out of its folder.
fn is_plain(id: &str) -> bool {
    let is_plain = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    !id.is_empty() && id.chars().all(is_plain)
}

/// Where T3 keeps a page that an agent drew in the chat. `None` for an id that isn't one of T3's.
pub fn stored_page(folder: &Path, id: &str) -> Option<PathBuf> {
    is_plain(id).then(|| folder.join(format!("{id}.html")))
}

/// An image in T3's folder. `None` for an id that isn't one of T3's, so a message can't name a file elsewhere.
fn stored_image(id: &str, record: Object<'_>, label: Option<&str>, folder: &Path) -> Option<Image> {
    if !is_plain(id) {
        return None;
    }
    let name = record.text("name").or(label).unwrap_or("image");
    let path = stored_path(folder, id, name, record.text("mimeType"));
    Some(Image {
        name: name.to_owned(),
        path: path.to_string_lossy().into_owned(),
        sent_as_path: false,
    })
}

/// T3 names a file `<id>.<ext>`. The extension comes from the name or type, or else from what is in the folder.
fn stored_path(folder: &Path, id: &str, name: &str, mime: Option<&str>) -> PathBuf {
    let plain = |ext: &str| ext.chars().all(|c| c.is_ascii_alphanumeric()) && !ext.is_empty();
    let of_name = Path::new(name).extension().and_then(|ext| ext.to_str());
    let of_type = mime.and_then(|mime| mime.rsplit('/').next());
    let ext = of_name.or(of_type).filter(|ext| plain(ext));
    let ext = match ext.map(str::to_ascii_lowercase) {
        Some(ext) if ext == "jpeg" => "jpg".to_owned(),
        Some(ext) => ext,
        None => "png".to_owned(),
    };
    let expected = folder.join(format!("{id}.{ext}"));
    if expected.exists() {
        return expected;
    }
    let start = format!("{id}.");
    let files = fs::read_dir(folder).into_iter().flatten().flatten();
    let is_it = |file: &fs::DirEntry| file.file_name().to_string_lossy().starts_with(&start);
    let found = files.into_iter().find(is_it).map(|file| file.path());
    found.unwrap_or(expected)
}
