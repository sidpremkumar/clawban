//! Finding where a mark in inline markdown ends. Positions are bytes; every mark is ASCII.

use std::collections::HashMap;

/// The next place that something is at, for a reader that only goes forward: what lies between two questions is looked
/// at once, however many are asked.
#[derive(Default)]
pub struct Ahead(Option<usize>);

impl Ahead {
    /// The first character from `from` on that `is_it`, or the end of the text. Always ask for the same thing.
    pub fn next(&mut self, text: &str, from: usize, is_it: impl Fn(char) -> bool) -> usize {
        match self.0 {
            Some(at) if at >= from => at,
            _ => {
                let at = text[from..].find(is_it).map_or(text.len(), |at| from + at);
                *self.0.insert(at)
            }
        }
    }
}

/// Where the code span that opens at `from` ends. A run of backticks that nothing closes is only itself.
pub fn after_code_span(text: &str, from: usize) -> usize {
    code_span(text, from).map_or_else(|| from + ticks(text, from), |(_, end)| end)
}

fn ticks(text: &str, at: usize) -> usize {
    text[at..].bytes().take_while(|b| *b == b'`').count()
}

/// The code between the backticks at `from` and the run as long that closes them, and where that ends.
pub fn code_span(text: &str, from: usize) -> Option<(&str, usize)> {
    let count = ticks(text, from);
    let start = from + count;
    let mut i = start;
    while let Some(next) = text[i..].find('`') {
        let run = ticks(text, i + next);
        i += next + run;
        if run == count {
            return Some((&text[start..i - run], i));
        }
    }
    None
}

/// What closes each `[` of a text, as [`close_bracket`] finds it, from one look at the whole.
pub fn brackets(text: &str) -> HashMap<usize, usize> {
    let bytes = text.as_bytes();
    let (mut pairs, mut open) = (HashMap::new(), Vec::new());
    let mut i = 0;
    while let Some(byte) = bytes.get(i) {
        match byte {
            b'\n' | b'\r' => open.clear(),
            b'\\' => i += 1,
            b'[' => open.push(i),
            b']' => pairs.extend(open.pop().map(|open| (open, i))),
            _ => {}
        }
        i += 1;
    }
    pairs
}

/// The `]` that closes the `[` at `open`, on the same line.
pub fn close_bracket(text: &str, open: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let (mut i, mut depth) = (open + 1, 1);
    loop {
        match bytes.get(i)? {
            b'\n' | b'\r' => return None,
            b'\\' => i += 1,
            b'[' => depth += 1,
            b']' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
        i += 1;
    }
}

/// The `)` that closes the `(` at `open`, on the same line: past `<…>`, a quoted title and brackets in pairs.
pub fn close_paren(text: &str, open: usize) -> Option<usize> {
    enum Inside {
        Nothing,
        Angle,
        Quote(u8),
    }
    let bytes = text.as_bytes();
    let (mut i, mut depth) = (open + 1, 1);
    let (mut started, mut after_space) = (false, false);
    let mut inside = Inside::Nothing;
    loop {
        let byte = *bytes.get(i)?;
        match (byte, &inside) {
            (b'\n' | b'\r', _) => return None,
            (b'\\', _) => i += 1,
            (_, Inside::Quote(quote)) if byte == *quote => inside = Inside::Nothing,
            (_, Inside::Quote(_)) => {}
            (b'>', Inside::Angle) => inside = Inside::Nothing,
            (_, Inside::Angle) => {}
            (b'<', Inside::Nothing) if !started => inside = Inside::Angle,
            (b'"' | b'\'', Inside::Nothing) if after_space => inside = Inside::Quote(byte),
            (b'(', Inside::Nothing) => depth += 1,
            (b')', Inside::Nothing) => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
        after_space = matches!(byte, b' ' | b'\t');
        started |= !after_space;
        i += 1;
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    #[test]
    fn what_lies_ahead_is_looked_at_once() {
        let looks = Cell::new(0_usize);
        let is_end = |c: char| {
            looks.set(looks.get() + 1);
            c == '>'
        };
        let text = "<".repeat(20_000);
        let mut ahead = Ahead::default();
        for from in 0..text.len() {
            assert_eq!(ahead.next(&text, from, is_end), text.len());
        }
        assert_eq!(looks.get(), text.len());

        let mut ahead = Ahead::default();
        let found: Vec<_> = (0..6)
            .map(|at| ahead.next("a>bc>d", at, |c| c == '>'))
            .collect();
        assert_eq!(found, [1, 1, 4, 4, 4, 6]);
    }

    #[test]
    fn brackets_are_the_ones_found_one_at_a_time() {
        for text in [
            "[a](b) [c [d] e] [",
            "]] [a\n b] [c\\] d]",
            "\\[a] [b\\\nc] é[ü]",
        ] {
            let pairs = brackets(text);
            for (open, _) in text.match_indices('[') {
                // One behind a backslash is never asked for.
                if !text[..open].ends_with('\\') {
                    assert_eq!(
                        pairs.get(&open).copied(),
                        close_bracket(text, open),
                        "{text}"
                    );
                }
            }
        }
    }
}
