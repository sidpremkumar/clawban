//! Pictures and videos inside a message, and the text around them.
//!
//! The kit reads no files: a path stays as it was written, `~` included, and the app loads it.

use std::collections::HashMap;
use std::ops::Range;

use url::Url;

use super::scan::{Links, after_code_span};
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

/// In bytes, for what may turn out to be no destination once it is read: links in each other's destinations would each
/// read all of it. No path is longer.
const LONGEST: usize = 8192;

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
    let mut reader = Reader::new(text);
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
                let picture = reader.linked_image(i);
                if picture.is_none()
                    && let Some((video, end)) = reader.video_link(i)
                {
                    if !linked.iter().any(|each| each.source == video.source) {
                        linked.push(video);
                    }
                    i = end;
                    continue;
                }
                picture
            }
            b'!' => reader.markdown_media(i),
            b'<' => reader.html_media(i),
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

/// The destination of a link: without `<…>` around it or a title after it. One without `<…>` may have any length.
pub(super) fn destination(raw: &str) -> Option<&str> {
    let raw = raw.trim_start();
    let dest = if let Some(rest) = raw.strip_prefix('<') {
        let rest = Some(rest).filter(|rest| rest.len() <= LONGEST)?;
        let (dest, tail) = rest.split_once('>')?;
        let tail = tail.trim();
        if !tail.is_empty() && !is_quoted(tail) {
            return None;
        }
        dest.trim()
    } else {
        without_title(raw.trim_end())
    };
    (!dest.is_empty()).then_some(dest)
}

/// The destination of a link that may be a picture's or a video's.
fn media_destination(raw: &str) -> Option<&str> {
    let raw = Some(raw).filter(|raw| raw.len() <= LONGEST)?;
    destination(raw)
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
    let dest = media_destination(raw)?;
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
    let dest = media_destination(raw)?;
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

/// What a reader of one text knows of what is ahead of it.
struct Reader<'t> {
    text: &'t str,
    links: Links<'t>,
    /// Where the `<img …>` or `<video …>` from each `<` ends.
    tags: Option<HashMap<usize, usize>>,
    source: Option<Sourced>,
}

/// The next `src="…"` from a place on. One in a text that has no more is at its end.
struct Sourced {
    from: usize,
    at: usize,
    end: usize,
    value: String,
}

impl<'t> Reader<'t> {
    const fn new(text: &'t str) -> Self {
        Self {
            text,
            links: Links::of(text),
            tags: None,
            source: None,
        }
    }

    /// `![alt](dest)`.
    fn markdown_media(&mut self, from: usize) -> Option<(Media, usize)> {
        if self.text.as_bytes().get(from + 1) != Some(&b'[') {
            return None;
        }
        let (alt, dest, end) = self.links.at(from + 1)?;
        media(alt, dest).map(|media| (media, end))
    }

    /// `[![alt](image)](link)`.
    fn linked_image(&mut self, from: usize) -> Option<(Media, usize)> {
        if self.text.as_bytes().get(from + 1) != Some(&b'!') {
            return None;
        }
        let (image, end) = self.markdown_media(from + 1)?;
        if image.kind != MediaKind::Image || !self.text[end..].starts_with("](") {
            return None;
        }
        Some((image, self.links.close_paren(end + 1)? + 1))
    }

    /// `[label](video)`.
    fn video_link(&mut self, from: usize) -> Option<(Media, usize)> {
        let (label, dest, end) = self.links.at(from)?;
        video_source(dest).map(|source| (video(label, source), end))
    }

    /// `<img src="…">` or `<video src="…">`.
    fn html_media(&mut self, from: usize) -> Option<(Media, usize)> {
        let text = self.text;
        let (name, is_image) = tag_name(&text[from..])?;
        let tags = self.tags.get_or_insert_with(|| tags(text));
        let end = *tags.get(&from)?;
        let source = self.source(from + name, end)?;
        let source = if is_image {
            image_source(source)?
        } else {
            video_source(source)?
        };
        let tag = &text[from..end];
        let alt = attribute("alt", tag)
            .or_else(|| attribute("title", tag))
            .unwrap_or_default();
        if is_image {
            let kind = MediaKind::Image;
            return Some((Media { kind, alt, source }, end));
        }
        let closing = "</video>";
        let closed = text[end..]
            .get(..closing.len())
            .is_some_and(|tag| tag.eq_ignore_ascii_case(closing));
        let end = if closed { end + closing.len() } else { end };
        Some((video(&alt, source), end))
    }

    /// The `src` of the tag that ends at `end`, from `from` on. Tags in tags have the same one, so it's kept.
    fn source(&mut self, from: usize, end: usize) -> Option<&str> {
        let is_known = |known: &Sourced| known.from <= from && from <= known.at;
        if !self.source.as_ref().is_some_and(is_known) {
            let text = self.text;
            let found = attribute_at("src", text, from).map(|(at, value)| Sourced {
                from,
                at,
                end: value.end,
                value: decode_entities(&text[value]),
            });
            self.source = Some(found.unwrap_or(Sourced {
                from,
                at: text.len(),
                end: text.len(),
                value: String::new(),
            }));
        }
        let known = self.source.as_ref()?;
        (known.end < end).then_some(known.value.as_str())
    }
}

/// How long the `<img` or `<video` is that `text` starts with, and whether it is a picture's.
fn tag_name(text: &str) -> Option<(usize, bool)> {
    let is = |tag: &str| {
        let start = text.get(..tag.len());
        start.is_some_and(|start| start.eq_ignore_ascii_case(tag))
    };
    let is_image = is("<img");
    let name = match (is_image, is("<video")) {
        (true, _) => 4,
        (_, true) => 6,
        _ => return None,
    };
    let after = text[name..].chars().next()?;
    (after.is_whitespace() || after == '/' || !is_image && after == '>').then_some((name, is_image))
}

/// Where each tag of a picture or a video ends, by its `<`: after the next `>` that isn't in quotes. Read from the end,
/// so that one look at the whole is enough.
fn tags(text: &str) -> HashMap<usize, usize> {
    let mut found = HashMap::new();
    let bytes = text.as_bytes();
    // What ends a tag from here on: outside of quotes, in double and in single ones. The last few of the first.
    let (mut outside, mut double, mut single) = (None, None, None);
    let mut ahead = [None; 6];
    for (i, byte) in bytes.iter().enumerate().rev() {
        if *byte == b'<'
            && let Some((name, _)) = tag_name(&text[i..])
            && let Some(end) = ahead[name - 1]
        {
            found.insert(i, end);
        }
        match byte {
            b'>' => outside = Some(i + 1),
            b'"' => (outside, double) = (double, outside),
            b'\'' => (outside, single) = (single, outside),
            _ => {}
        }
        ahead.rotate_right(1);
        ahead[0] = outside;
    }
    found
}

/// The first attribute from `from` on with a value in either kind of quotes: where it is, and where its value is.
fn attribute_at(name: &str, text: &str, from: usize) -> Option<(usize, Range<usize>)> {
    let bytes = text.as_bytes();
    (from..bytes.len()).find_map(|at| {
        let word = bytes.get(at..at + name.len())?;
        if !word.eq_ignore_ascii_case(name.as_bytes())
            || text[..at].ends_with(|c: char| c.is_alphanumeric() || c == '_')
        {
            return None;
        }
        let rest = text[at + name.len()..].trim_start().strip_prefix('=')?;
        let rest = rest.trim_start().strip_prefix(['"', '\''])?;
        let start = text.len() - rest.len();
        let length = rest.find(['"', '\''])?;
        Some((at, start..start + length))
    })
}

/// The value of an attribute of `tag`.
fn attribute(name: &str, tag: &str) -> Option<String> {
    let (_, value) = attribute_at(name, tag, 0)?;
    Some(decode_entities(&tag[value]))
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
