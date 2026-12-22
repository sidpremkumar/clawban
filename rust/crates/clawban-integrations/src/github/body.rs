//! A pull request's description or a comment: GitHub's mix of Markdown and HTML as text and pictures. Fetches nothing.

use clawban_domain::mission::proof;

/// A piece of a description.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Block {
    /// Markdown without HTML.
    Text(String),
    /// A picture, on a line of its own.
    Image { url: String, alt: String },
}

/// The description's Proof section, as missions read it.
pub fn proof(markdown: &str) -> Option<String> {
    proof::section(Some(markdown))
}

/// `markdown` as text and pictures. `html` is GitHub's rendering of the same text, or empty: the addresses in it are
/// signed, which is what lets a private repo's pictures load without a login.
pub fn blocks(markdown: &str, html: &str) -> Vec<Block> {
    let text = without_comments(markdown);
    let pictures = pictures(&text);
    let signed = signed_addresses(html);
    let is_matched = signed.len() == pictures.len();
    let mut out = Vec::new();
    let add_text = |out: &mut Vec<Block>, text: &str| {
        let clean = without_html(text);
        if !clean.trim().is_empty() {
            out.push(Block::Text(clean.trim().to_owned()));
        }
    };
    let mut from = 0;
    for (i, picture) in pictures.into_iter().enumerate() {
        add_text(&mut out, &text[from..picture.start]);
        from = picture.end;
        let url = if is_matched {
            signed[i].clone()
        } else {
            picture.url
        };
        if url.starts_with("https://") || url.starts_with("http://") {
            out.push(Block::Image {
                url,
                alt: picture.alt,
            });
        }
    }
    add_text(&mut out, &text[from..]);
    out
}

/// The addresses of the pictures in a description, in order.
pub fn image_urls(markdown: &str, html: &str) -> Vec<String> {
    blocks(markdown, html)
        .into_iter()
        .filter_map(|block| match block {
            Block::Image { url, .. } => Some(url),
            Block::Text(_) => None,
        })
        .collect()
}

/// Drops `<!-- … -->`, which pull request templates are full of.
fn without_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("<!--") {
        let Some(end) = rest[start..].find("-->") else {
            break;
        };
        out.push_str(&rest[..start]);
        rest = &rest[start + end + 3..];
    }
    out.push_str(rest);
    out
}

/// A picture, and the part of the text it takes up.
struct Picture {
    start: usize,
    end: usize,
    url: String,
    alt: String,
}

fn pictures(text: &str) -> Vec<Picture> {
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(next) = text[at..].find(['!', '[', '<']) {
        at += next;
        let rest = &text[at..];
        let found = linked_image(rest)
            .or_else(|| markdown_image(rest))
            .or_else(|| html_image(rest));
        match found {
            Some((len, url, alt)) => {
                out.push(Picture {
                    start: at,
                    end: at + len,
                    url,
                    alt,
                });
                at += len;
            }
            None => at += 1,
        }
    }
    out
}

/// `![alt](url "title")` at the start of `text`: its length, address and description.
fn markdown_image(text: &str) -> Option<(usize, String, String)> {
    let (alt, rest) = text.strip_prefix("![")?.split_once(']')?;
    let inside = rest.strip_prefix('(')?.trim_start();
    let inside = inside.strip_prefix('<').unwrap_or(inside);
    let end = inside.find(|c: char| c == ')' || c == '>' || c.is_whitespace())?;
    let after = &inside[end..];
    let close = after.find(')')?;
    let len = text.len() - after.len() + close + 1;
    (end > 0).then(|| (len, inside[..end].to_owned(), alt.to_owned()))
}

/// `[![alt](url)](link)`: a badge, or a picture that opens something. Only the picture counts.
fn linked_image(text: &str) -> Option<(usize, String, String)> {
    let (len, url, alt) = markdown_image(text.strip_prefix('[')?)?;
    let link = text[1 + len..].strip_prefix("](")?;
    let close = link.find(')')?;
    Some((1 + len + 2 + close + 1, url, alt))
}

/// `<img src="…" alt="…">`.
fn html_image(text: &str) -> Option<(usize, String, String)> {
    let tag = Tag::at_start(text).filter(|t| t.name == "img" && !t.is_closing)?;
    let url = tag.attribute("src")?;
    Some((tag.len, url, tag.attribute("alt").unwrap_or_default()))
}

/// The picture addresses in GitHub's HTML, in order. Its emoji are pictures too, and don't count.
fn signed_addresses(html: &str) -> Vec<String> {
    tags(html)
        .filter(|(_, tag)| tag.name == "img" && !tag.is_closing)
        .filter(|(_, tag)| {
            !tag.attribute("class")
                .is_some_and(|c| c.starts_with("emoji"))
        })
        .filter_map(|(_, tag)| tag.attribute("src"))
        .map(|url| decoded(&url))
        .collect()
}

/// An HTML tag.
struct Tag<'a> {
    /// In lowercase.
    name: String,
    is_closing: bool,
    /// Between the name and the `>`.
    attributes: &'a str,
    /// The bytes it takes up.
    len: usize,
}

impl<'a> Tag<'a> {
    fn at_start(text: &'a str) -> Option<Self> {
        let inside = text.strip_prefix('<')?;
        let inside = &inside[..inside.find('>')?];
        let bare = inside.strip_prefix('/').unwrap_or(inside);
        let name_len = bare
            .find(|c: char| !c.is_ascii_alphanumeric())
            .unwrap_or(bare.len());
        // `<https://…>` is a link, not a tag.
        let ends_name = bare[name_len..].is_empty()
            || bare[name_len..].starts_with(|c: char| c == '/' || c.is_whitespace());
        (name_len > 0 && ends_name).then(|| Self {
            name: bare[..name_len].to_lowercase(),
            is_closing: bare.len() < inside.len(),
            attributes: &bare[name_len..],
            len: inside.len() + 2,
        })
    }

    /// The quoted value of `name="…"`.
    fn attribute(&self, name: &str) -> Option<String> {
        let mut rest = self.attributes;
        loop {
            rest = rest.trim_start_matches(|c: char| c == '/' || c.is_whitespace());
            let end = rest.find(|c: char| c == '=' || c.is_whitespace())?;
            let (key, after) = rest.split_at(end);
            let Some(value) = after.trim_start().strip_prefix('=') else {
                rest = after;
                continue;
            };
            let value = value.trim_start();
            let quote = value.chars().next()?;
            let (found, after) = if matches!(quote, '"' | '\'') {
                value[1..].split_once(quote)?
            } else {
                value.split_at(value.find(char::is_whitespace).unwrap_or(value.len()))
            };
            if key.eq_ignore_ascii_case(name) {
                return Some(found.to_owned());
            }
            rest = after;
        }
    }
}

/// Every tag in `text`, with where it starts.
fn tags(text: &str) -> impl Iterator<Item = (usize, Tag<'_>)> {
    text.match_indices('<')
        .filter_map(|(at, _)| Some((at, Tag::at_start(&text[at..])?)))
}

fn decoded(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        // Last, so "&amp;lt;" stays the "&lt;" it stands for.
        .replace("&amp;", "&")
}

/// Tags that only lay text out. Markdown has nothing for them.
const LAYOUT: &[&str] = &[
    "details", "p", "div", "span", "picture", "source", "center", "kbd", "sub", "sup", "table",
    "thead", "tbody", "tr", "td", "th",
];

/// The HTML in Markdown as plain Markdown: headings and summaries bold, breaks as lines, layout gone. Other tags stay.
fn without_html(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut from = 0;
    for (at, tag) in tags(text) {
        let is_heading = matches!(
            tag.name.as_str(),
            "summary" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6"
        );
        let instead = match tag.name.as_str() {
            "br" => "\n",
            _ if is_heading && tag.is_closing => "**\n",
            _ if is_heading => "**",
            name if LAYOUT.contains(&name) => "",
            _ => continue,
        };
        // A tag inside another's attribute was dropped with it.
        if at < from {
            continue;
        }
        out.push_str(&text[from..at]);
        out.push_str(instead);
        from = at + tag.len;
    }
    out.push_str(&text[from..]);
    out
}
