//! What a draft's markdown looks like while it is typed, and what a new line does in it. Offsets are bytes.

use std::ops::Range;

/// A change that a new line makes: `range` becomes `text`, and the caret goes to `caret`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewLine {
    pub range: Range<usize>,
    pub text: String,
    pub caret: usize,
}

/// Something in a draft with its own look.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Look {
    /// A list item's bullet or number.
    Marker,
    /// `code` in a sentence.
    Code,
    /// A line of a code block.
    Block,
    /// The line that opens or closes one.
    Fence,
}

/// Each line with where it starts, without its line break.
fn lines(text: &str) -> impl Iterator<Item = (usize, &str)> {
    text.split('\n').scan(0, |next, line| {
        let start = *next;
        *next += line.len() + 1;
        Some((start, line))
    })
}

fn is_blank(text: &str) -> bool {
    text.trim_matches([' ', '\t']).is_empty()
}

/// "```", maybe with a language.
fn is_fence(line: &str) -> bool {
    let language = line.trim_matches([' ', '\t']).strip_prefix("```");
    language.is_some_and(|name| {
        name.chars()
            .all(|c| c.is_alphanumeric() || "_+#.-".contains(c))
    })
}

/// Where a list item's marker is in its line, and where its text starts.
fn marker(line: &str) -> Option<(Range<usize>, usize)> {
    let start = line.len() - line.trim_start_matches([' ', '\t']).len();
    let rest = &line[start..];
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    let len = match rest.chars().next()? {
        bullet @ ('-' | '*' | '•') => bullet.len_utf8(),
        _ if (1..=3).contains(&digits) && rest[digits..].starts_with(['.', ')']) => digits + 1,
        _ => return None,
    };
    let after = &rest[len..];
    let space = after.len() - after.trim_start_matches([' ', '\t']).len();
    (space > 0).then_some((start..start + len, start + len + space))
}

/// What Shift+Return does at `caret`, where it does more than start a line: it closes a code block that was just
/// opened and goes inside, and it goes on with a list, or ends it at an empty item.
pub fn smart_newline(text: &str, caret: usize) -> Option<NewLine> {
    let (head, tail) = (text.get(..caret)?, text.get(caret..)?);
    let start = head.rfind('\n').map_or(0, |at| at + 1);
    let end = caret + tail.find('\n').unwrap_or(tail.len());
    let (before, after) = (&text[start..caret], &text[caret..end]);
    let fences = lines(text)
        .take_while(|(at, _)| *at < start)
        .filter(|(_, line)| is_fence(line));
    if fences.count() % 2 == 1 {
        return None;
    }
    if is_fence(before) && is_blank(after) {
        return Some(NewLine {
            range: caret..end,
            text: "\n\n```".to_owned(),
            caret: caret + 1,
        });
    }
    let (at, words) = marker(before)?;
    if is_blank(&before[words..]) && is_blank(after) {
        return Some(NewLine {
            range: start..end,
            text: String::new(),
            caret: start,
        });
    }
    let (indent, this) = (&before[..at.start], &before[at]);
    let number = this
        .strip_suffix(['.', ')'])
        .and_then(|digits| digits.parse::<u32>().ok());
    let next = match number {
        Some(number) => format!("{}{}", number + 1, &this[this.len() - 1..]),
        None => this.to_owned(),
    };
    let text = format!("\n{indent}{next} ");
    Some(NewLine {
        range: caret..caret,
        caret: caret + text.len(),
        text,
    })
}

/// Each code block with both of its fences. One that isn't closed goes on to the end.
pub fn code_blocks(text: &str) -> Vec<Range<usize>> {
    let mut blocks = Vec::new();
    let mut open = None;
    for (start, line) in lines(text).filter(|(_, line)| is_fence(line)) {
        match open.take() {
            Some(from) => blocks.push(from..start + line.len()),
            None => open = Some(start),
        }
    }
    blocks.extend(open.map(|from| from..text.len()));
    blocks
}

/// The parts of a draft that have a look of their own, in order.
pub(super) fn looks(text: &str) -> Vec<(Range<usize>, Look)> {
    let mut looks = Vec::new();
    let mut inside = false;
    for (start, line) in lines(text) {
        let whole = start..start + line.len();
        if is_fence(line) {
            inside = !inside;
            looks.push((whole, Look::Fence));
        } else if inside {
            looks.push((whole, Look::Block));
        } else {
            if let Some((at, _)) = marker(line) {
                looks.push((start + at.start..start + at.end, Look::Marker));
            }
            looks.extend(code_spans(line).map(|at| (start + at.start..start + at.end, Look::Code)));
        }
    }
    looks.retain(|(at, _)| !at.is_empty());
    looks
}

/// Text between two backticks on one line, with the backticks.
fn code_spans(line: &str) -> impl Iterator<Item = Range<usize>> {
    let mut from = 0;
    std::iter::from_fn(move || {
        loop {
            let open = from + line[from..].find('`')?;
            let len = line[open + 1..].find('`')?;
            if len == 0 {
                from = open + 1;
                continue;
            }
            from = open + len + 2;
            return Some(open..from);
        }
    })
}
