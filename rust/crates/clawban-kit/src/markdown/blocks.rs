//! The blocks of a chat message: headings, paragraphs, lists, fenced code, quotes, rules, pictures and videos.
//!
//! Small and forgiving: it goes line by line, so text that is still arriving reads as something sensible (a fence
//! that isn't closed is a code block), and it never fails. Tables are taken out first, by [`super::segments`].

use super::media::{Media, Piece, split_media};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Marker {
    Bullet,
    Number(u32),
}

/// An item of a list. `level` is how deep it is nested, 0 outermost.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListItem {
    pub level: usize,
    pub marker: Marker,
    pub text: String,
}

/// A block. Its text is still inline markdown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Block {
    Heading {
        level: usize,
        text: String,
    },
    Paragraph(String),
    Media(Media),
    List(Vec<ListItem>),
    Code {
        language: Option<String>,
        code: String,
    },
    Quote(String),
    Rule,
}

/// Lists nested deeper than this are drawn at this depth.
const DEEPEST: usize = 8;

#[derive(Default)]
struct Parser {
    blocks: Vec<Block>,
    paragraph: Vec<String>,
    items: Vec<ListItem>,
    /// The indents of the open list levels.
    indents: Vec<usize>,
    blank_in_list: bool,
}

impl Parser {
    fn end_paragraph(&mut self) {
        if self.paragraph.is_empty() {
            return;
        }
        let joined = std::mem::take(&mut self.paragraph).join("\n");
        self.blocks
            .extend(split_media(&joined).into_iter().map(|piece| match piece {
                Piece::Text(text) => Block::Paragraph(text),
                Piece::Media(media) => Block::Media(media),
            }));
    }

    fn end_list(&mut self) {
        if !self.items.is_empty() {
            self.blocks
                .push(Block::List(std::mem::take(&mut self.items)));
        }
        self.indents.clear();
        self.blank_in_list = false;
    }

    fn push(&mut self, block: Block) {
        self.end_paragraph();
        self.end_list();
        self.blocks.push(block);
    }

    fn item(&mut self, indent: usize, marker: Marker, text: String) {
        self.end_paragraph();
        let level = nest(indent, &mut self.indents);
        self.items.push(ListItem {
            level,
            marker,
            text,
        });
        self.blank_in_list = false;
    }

    /// A line that starts nothing: it goes on with the last list item (straight after it, or indented after a blank
    /// line), else with a paragraph.
    fn plain(&mut self, line: &str) {
        let goes_on = !self.blank_in_list || indent_width(line) >= 2;
        if goes_on && let Some(last) = self.items.last_mut() {
            if !last.text.is_empty() {
                last.text
                    .push_str(if self.blank_in_list { "\n\n" } else { "\n" });
            }
            last.text.push_str(line.trim());
            self.blank_in_list = false;
            return;
        }
        self.end_list();
        self.paragraph.push(line.trim().to_owned());
    }
}

/// The blocks of `text`.
pub fn parse_blocks(text: &str) -> Vec<Block> {
    let lines: Vec<&str> = text
        .split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
        .collect();
    let mut parser = Parser::default();
    let mut i = 0;
    while let Some(&line) = lines.get(i) {
        i += 1;
        if line.trim().is_empty() {
            parser.end_paragraph();
            parser.blank_in_list = !parser.items.is_empty();
        } else if let Some(fence) = Fence::open(line) {
            let rest = &lines[i..];
            let body = rest
                .iter()
                .position(|line| fence.closes(line))
                .unwrap_or(rest.len());
            let code: Vec<&str> = rest[..body]
                .iter()
                .map(|line| strip_indent(line, fence.indent))
                .collect();
            parser.push(Block::Code {
                language: fence.language,
                code: code.join("\n"),
            });
            i += body + 1;
        } else if is_rule(line) {
            parser.push(Block::Rule);
        } else if let Some((level, text)) = heading(line) {
            parser.push(Block::Heading { level, text });
        } else if quote_line(line).is_some() {
            let quoted: Vec<&str> = lines[i - 1..].iter().map_while(|l| quote_line(l)).collect();
            i += quoted.len() - 1;
            let quoted: Vec<&str> = quoted.into_iter().map(str::trim).collect();
            parser.push(Block::Quote(quoted.join("\n").trim_end().to_owned()));
        } else if let Some((marker, text)) = list_item(line) {
            parser.item(indent_width(line), marker, text.to_owned());
        } else {
            parser.plain(line);
        }
    }
    parser.end_paragraph();
    parser.end_list();
    parser.blocks
}

/// How wide the white space a line starts with is; a tab counts as 4.
fn indent_width(line: &str) -> usize {
    line.chars()
        .map_while(|c| match c {
            ' ' => Some(1),
            '\t' => Some(4),
            _ => None,
        })
        .sum()
}

fn strip_indent(line: &str, width: usize) -> &str {
    let (mut rest, mut left) = (line, width);
    while left > 0 {
        let Some((after, wide)) = rest
            .strip_prefix(' ')
            .map(|after| (after, 1))
            .or_else(|| rest.strip_prefix('\t').map(|after| (after, 4)))
        else {
            break;
        };
        rest = after;
        left = left.saturating_sub(wide);
    }
    rest
}

/// The run of `c` that `text` starts with.
fn run(text: &str, c: char) -> usize {
    text.chars().take_while(|each| *each == c).count()
}

struct Fence {
    mark: char,
    count: usize,
    language: Option<String>,
    indent: usize,
}

impl Fence {
    fn open(line: &str) -> Option<Self> {
        let text = line.trim();
        let mark = text.chars().next().filter(|c| matches!(c, '`' | '~'))?;
        let count = run(text, mark);
        let info = &text[count..];
        // ```inline``` on one line isn't a fence.
        if count < 3 || mark == '`' && info.contains('`') {
            return None;
        }
        Some(Self {
            mark,
            count,
            language: info.split_whitespace().next().map(str::to_owned),
            indent: indent_width(line),
        })
    }

    fn closes(&self, line: &str) -> bool {
        let text = line.trim();
        let count = run(text, self.mark);
        count >= self.count && count == text.len()
    }
}

/// `---`, `***` or `___`: three or more, with spaces between them or not.
fn is_rule(line: &str) -> bool {
    let mut marks = line.chars().filter(|c| !c.is_whitespace());
    let Some(first) = marks.next().filter(|c| matches!(c, '-' | '*' | '_')) else {
        return false;
    };
    let rest: Vec<char> = marks.collect();
    indent_width(line) < 4 && rest.len() >= 2 && rest.iter().all(|c| *c == first)
}

fn heading(line: &str) -> Option<(usize, String)> {
    let text = line.trim();
    let level = run(text, '#');
    let rest = &text[level..];
    if indent_width(line) >= 4
        || !(1..=6).contains(&level)
        || !rest.starts_with([' ', '\t']) && !rest.is_empty()
    {
        return None;
    }
    let text = rest.trim();
    // `## Title ##`: the closing marks aren't part of it.
    let open = text.trim_end_matches('#');
    let text = if open.is_empty() || open.ends_with(char::is_whitespace) {
        open.trim_end()
    } else {
        text
    };
    Some((level, text.to_owned()))
}

/// What follows `>` on a quoted line.
fn quote_line(line: &str) -> Option<&str> {
    let rest = line.trim_start_matches([' ', '\t']).strip_prefix('>')?;
    Some(rest.strip_prefix(' ').unwrap_or(rest))
}

fn list_item(line: &str) -> Option<(Marker, &str)> {
    let text = line.trim_start_matches([' ', '\t']);
    let (marker, rest) = if let Some(rest) = text.strip_prefix(['-', '*', '+']) {
        (Marker::Bullet, rest)
    } else {
        let digits = text.bytes().take_while(u8::is_ascii_digit).count();
        if !(1..=9).contains(&digits) {
            return None;
        }
        let number = text[..digits].parse().unwrap_or(1);
        (
            Marker::Number(number),
            text[digits..].strip_prefix(['.', ')'])?,
        )
    };
    rest.starts_with([' ', '\t']).then(|| (marker, rest.trim()))
}

/// The level of an item at `indent`: two or more columns past the current level opens another one, and fewer goes
/// back to the closest level around it.
fn nest(indent: usize, indents: &mut Vec<usize>) -> usize {
    while indents.len() > 1 && indents.last().is_some_and(|last| indent + 1 < *last) {
        indents.pop();
    }
    if indents.last().is_none_or(|last| indent >= last + 2) {
        indents.push(indent);
    }
    (indents.len() - 1).min(DEEPEST)
}
