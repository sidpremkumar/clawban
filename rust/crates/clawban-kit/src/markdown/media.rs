//! Pictures and videos inside a message, and the text around them.
//!
//! The kit reads no files: a path stays as it was written, `~` included, and the app loads it.

use url::Url;

use super::scan::{after_code_span, close_bracket, close_paren};
use super::urls::percent_decoded;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MediaKind {
    Image,
    Video,
}

/// Where a picture or a video is.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Source {
    /// A path on this machine. It may start with `~/`.
    Local(String),
    /// An `http` or `https` address.
    Remote(String),
}

impl Source {
    /// The path or address.
    pub fn location(&self) -> &str {
        match self {
            Self::Local(path) => path,
            Self::Remote(url) => url,
        }
    }

    /// The last part of the path, without a query.
    pub fn file_name(&self) -> &str {
        let path = self.location();
        let path = match self {
            Self::Local(_) => path,
            Self::Remote(_) => path.split(['?', '#']).next().unwrap_or(path),
        };
        path.rsplit('/').next().unwrap_or(path)
    }
}

/// A picture or a video in a message.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Media {
    pub kind: MediaKind,
    pub alt: String,
    pub source: Source,
}

impl Media {
    /// What a screen reader calls it.
    pub fn title(&self) -> &str {
        match (self.alt.as_str(), self.source.file_name(), self.kind) {
            ("", "", MediaKind::Image) => "Image",
            ("", "", MediaKind::Video) => "Video",
            ("", name, _) => name,
            (alt, ..) => alt,
        }
    }
}

/// A part of a paragraph, a list item, a quote or a table cell.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Piece {
    Text(String),
    Media(Media),
}

/// The videos a web address may name; a file can also have one of `MORE_VIDEOS`.
const VIDEOS: [&str; 6] = ["mp4", "m4v", "mov", "webm", "mkv", "avi"];
const MORE_VIDEOS: [&str; 15] = [
    "mpg", "mpeg", "mpe", "m2v", "qt", "3gp", "3gpp", "3g2", "mts", "m2ts", "flv", "wmv", "ogv",
    "vob", "dv",
];
const SOUNDS_AND_DOCUMENTS: [&str; 7] = ["mp3", "wav", "m4a", "ogg", "flac", "aac", "pdf"];
const IMAGES: [&str; 20] = [
    "png", "jpg", "jpeg", "jpe", "gif", "webp", "heic", "heif", "avif", "tiff", "tif", "bmp",
    "svg", "ico", "icns", "jp2", "jxl", "psd", "tga", "dng",
];

/// Skips the search in text that can hold neither.
pub fn may_contain_media(text: &str) -> bool {
    let has = |tag: &str| {
        let mut starts = text.as_bytes().windows(tag.len());
        starts.any(|each| each.eq_ignore_ascii_case(tag.as_bytes()))
    };
    text.contains("![")
        || has("<img")
        || has("<video")
        // A plain link to a video: `[clip](/tmp/clip.mp4)`.
        || text.contains("](") && VIDEOS.iter().any(|ext| has(&format!(".{ext}")))
}

/// Splits `text` around its pictures and videos: `![alt](dest)`, `[![alt](dest)](link)`, `<img>` and `<video>`.
///
/// Code spans and escaped marks are left alone. A plain link to a video stays in the text, and the video comes after
/// it. Anything else (sounds, relative paths, templates) stays text.
pub fn split_media(text: &str) -> Vec<Piece> {
    let whole = || vec![Piece::Text(text.to_owned())];
    if !may_contain_media(text) {
        return whole();
    }
    let bytes = text.as_bytes();
    let mut pieces = Vec::new();
    let mut linked: Vec<Media> = Vec::new();
    let mut text_from = 0;
    let mut i = 0;
    let push_text = |pieces: &mut Vec<Piece>, from: usize, to: usize| {
        let chunk = text[from..to].trim();
        if !chunk.is_empty() {
            pieces.push(Piece::Text(chunk.to_owned()));
        }
    };
    while let Some(&byte) = bytes.get(i) {
        let found = match byte {
            b'`' => {
                i = after_code_span(text, i);
                continue;
            }
            b'\\' => {
                i += 2;
                continue;
            }
            b'[' => {
                let picture = linked_image(text, i);
                if picture.is_none()
                    && let Some((video, end)) = video_link(text, i)
                {
                    if !linked.iter().any(|each| each.source == video.source) {
                        linked.push(video);
                    }
                    i = end;
                    continue;
                }
                picture
            }
            b'!' => markdown_media(text, i),
            b'<' => html_media(text, i),
            _ => None,
        };
        if let Some((media, end)) = found {
            push_text(&mut pieces, text_from, i);
            pieces.push(Piece::Media(media));
            (i, text_from) = (end, end);
        } else {
            i += 1;
        }
    }
    if pieces.is_empty() && linked.is_empty() {
        return whole();
    }
    push_text(&mut pieces, text_from, text.len());
    for video in linked {
        let shown = |piece: &Piece| matches!(piece, Piece::Media(each) if each.kind == MediaKind::Video && each.source == video.source);
        if !pieces.iter().any(shown) {
            pieces.push(Piece::Media(video));
        }
    }
    pieces
}

/// The destination of a link: without `<…>` around it or a title after it.
pub(super) fn destination(raw: &str) -> Option<&str> {
    let raw = raw.trim();
    let dest = if let Some(rest) = raw.strip_prefix('<') {
        let (dest, tail) = rest.split_once('>')?;
        let tail = tail.trim();
        if !tail.is_empty() && !is_quoted(tail) {
            return None;
        }
        dest.trim()
    } else {
        without_title(raw)
    };
    (!dest.is_empty()).then_some(dest)
}

fn is_quoted(text: &str) -> bool {
    ['"', '\''].iter().any(|quote| {
        text.strip_prefix(*quote)
            .is_some_and(|rest| rest.ends_with(*quote))
    })
}

fn without_title(text: &str) -> &str {
    let Some(quote) = text.chars().last().filter(|c| matches!(c, '"' | '\'')) else {
        return text;
    };
    let body = &text[..text.len() - 1];
    let open = body
        .rmatch_indices(quote)
        .map(|(at, _)| &body[..at])
        .find(|before| !before.ends_with('\\'));
    match open {
        Some(before) if before.ends_with([' ', '\t']) => before.trim(),
        _ => text,
    }
}

/// An `http` or `https` address with a host in it.
fn web_url(dest: &str) -> Option<Url> {
    if dest.contains(char::is_whitespace) {
        return None;
    }
    let url = Url::parse(dest).ok()?;
    let has_host = url.host_str().is_some_and(|host| !host.is_empty());
    (matches!(url.scheme(), "http" | "https") && has_host).then_some(url)
}

fn extension(path: &str) -> String {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.rsplit_once('.')
        .filter(|(stem, _)| !stem.is_empty())
        .map(|(_, extension)| extension.to_lowercase())
        .unwrap_or_default()
}

/// A `file://`, absolute or `~/` path.
fn local_path(dest: &str) -> Option<String> {
    let is_file_url = dest
        .get(..7)
        .is_some_and(|scheme| scheme.eq_ignore_ascii_case("file://"));
    let path = if is_file_url {
        &dest[dest[7..].find('/')? + 7..]
    } else {
        dest
    };
    (path.starts_with('/') || path.starts_with("~/")).then(|| percent_decoded(path))
}

/// The picture a link's destination names, if it names one.
pub fn image_source(raw: &str) -> Option<Source> {
    let dest = destination(raw)?;
    if let Some(url) = web_url(dest) {
        let extension = extension(url.path());
        let other = VIDEOS.iter().chain(&SOUNDS_AND_DOCUMENTS);
        return (!other.into_iter().any(|each| *each == extension))
            .then(|| Source::Remote(dest.to_owned()));
    }
    let path = local_path(dest)?;
    IMAGES
        .contains(&extension(&path).as_str())
        .then_some(Source::Local(path))
}

/// The video a link's destination names. The file needn't exist: the player says when it can't be opened.
pub fn video_source(raw: &str) -> Option<Source> {
    let dest = destination(raw)?;
    if let Some(url) = web_url(dest) {
        return VIDEOS
            .contains(&extension(url.path()).as_str())
            .then(|| Source::Remote(dest.to_owned()));
    }
    let path = local_path(dest)?;
    let extension = extension(&path);
    let mut known = VIDEOS.iter().chain(&MORE_VIDEOS);
    known
        .any(|each| *each == extension)
        .then_some(Source::Local(path))
}

fn video(alt: &str, source: Source) -> Media {
    Media {
        kind: MediaKind::Video,
        alt: alt.to_owned(),
        source,
    }
}

fn media(alt: &str, dest: &str) -> Option<Media> {
    image_source(dest)
        .map(|source| Media {
            kind: MediaKind::Image,
            alt: alt.to_owned(),
            source,
        })
        .or_else(|| video_source(dest).map(|source| video(alt, source)))
}

/// `[label](dest)` from its `[`: the label, the destination and where it ends.
fn link(text: &str, from: usize) -> Option<(&str, &str, usize)> {
    let close = close_bracket(text, from)?;
    let open = close + 1;
    if text.as_bytes().get(open) != Some(&b'(') {
        return None;
    }
    let end = close_paren(text, open)?;
    Some((&text[from + 1..close], &text[open + 1..end], end + 1))
}

/// `![alt](dest)`.
fn markdown_media(text: &str, from: usize) -> Option<(Media, usize)> {
    if text.as_bytes().get(from + 1) != Some(&b'[') {
        return None;
    }
    let (alt, dest, end) = link(text, from + 1)?;
    media(alt, dest).map(|media| (media, end))
}

/// `[![alt](image)](link)`.
fn linked_image(text: &str, from: usize) -> Option<(Media, usize)> {
    if text.as_bytes().get(from + 1) != Some(&b'!') {
        return None;
    }
    let (image, end) = markdown_media(text, from + 1)?;
    if image.kind != MediaKind::Image || !text[end..].starts_with("](") {
        return None;
    }
    Some((image, close_paren(text, end + 1)? + 1))
}

/// `[label](video)`.
fn video_link(text: &str, from: usize) -> Option<(Media, usize)> {
    let (label, dest, end) = link(text, from)?;
    video_source(dest).map(|source| (video(label, source), end))
}

/// `<img src="…">` or `<video src="…">`.
fn html_media(text: &str, from: usize) -> Option<(Media, usize)> {
    let rest = &text[from..];
    let is = |tag: &str| {
        rest.get(..tag.len())
            .is_some_and(|start| start.eq_ignore_ascii_case(tag))
    };
    let (is_image, is_video) = (is("<img"), is("<video"));
    let name = if is_image { 4 } else { 6 };
    let after = rest.get(name..)?.chars().next()?;
    if !(is_image || is_video)
        || !(after.is_whitespace() || after == '/' || is_video && after == '>')
    {
        return None;
    }
    let mut quote = None;
    let close = rest.char_indices().skip(name).find(|(_, c)| {
        match quote {
            Some(open) if open == *c => quote = None,
            Some(_) => return false,
            None if matches!(c, '"' | '\'') => quote = Some(*c),
            None => return *c == '>',
        }
        false
    })?;
    let tag = &rest[..=close.0];
    let source = attribute("src", tag)?;
    let alt = attribute("alt", tag)
        .or_else(|| attribute("title", tag))
        .unwrap_or_default();
    let end = from + tag.len();
    if is_image {
        let source = image_source(&source)?;
        let kind = MediaKind::Image;
        return Some((Media { kind, alt, source }, end));
    }
    let closing = "</video>";
    let closed = text[end..]
        .get(..closing.len())
        .is_some_and(|tag| tag.eq_ignore_ascii_case(closing));
    let source = video_source(&source)?;
    Some((
        video(&alt, source),
        if closed { end + closing.len() } else { end },
    ))
}

/// The value of an attribute, in either kind of quotes.
fn attribute(name: &str, tag: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    lower.match_indices(name).find_map(|(at, _)| {
        let starts_word = !lower[..at].ends_with(|c: char| c.is_alphanumeric() || c == '_');
        let rest = tag[at + name.len()..].trim_start().strip_prefix('=')?;
        let rest = rest.trim_start().strip_prefix(['"', '\''])?;
        let (value, _) = rest.split_once(['"', '\''])?;
        starts_word.then(|| decode_entities(value))
    })
}

/// The five characters HTML must escape.
pub(super) fn decode_entities(text: &str) -> String {
    [
        ("&amp;", "&"),
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&quot;", "\""),
        ("&#39;", "'"),
    ]
    .iter()
    .fold(text.to_owned(), |text, (from, to)| text.replace(from, to))
}
