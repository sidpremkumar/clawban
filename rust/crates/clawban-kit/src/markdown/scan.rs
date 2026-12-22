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

/// What closes each `[` of a text, on the same line, from one look at the whole.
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

/// No place: a text this long isn't read.
const NOWHERE: u32 = u32::MAX;

/// What a reader between a `(` and its `)` is in, with one still open. The numbers are places in a [`Closing`].
#[derive(Clone, Copy)]
enum Inside {
    /// At the start of the destination, or after spaces there.
    Start,
    StartSpace,
    /// After its first character, or after a space there.
    Dest,
    DestSpace,
    /// In `<…>`, where only a `>` counts, and in a title.
    Angle,
    Double,
    Single,
}

/// Where the `)` is, for each [`Inside`].
type Closing = [u32; 7];

/// What closes each `(` right after a `]`, on the same line: past `<…>`, a quoted title and brackets in pairs. Read
/// from the end, so that one look at the whole is enough.
pub fn parens(text: &str) -> HashMap<usize, usize> {
    use Inside::{Angle, Dest, DestSpace, Double, Single, Start, StartSpace};
    let bytes = text.as_bytes();
    let mut pairs = HashMap::new();
    // What closes one that is open at each place, in `Dest`.
    let mut in_dest = vec![NOWHERE; bytes.len() + 1];
    let (mut next, mut after_next): (Closing, Closing) = ([NOWHERE; 7], [NOWHERE; 7]);
    for (i, byte) in bytes.iter().enumerate().rev() {
        if *byte == b'(' && i > 0 && bytes[i - 1] == b']' && next[Start as usize] != NOWHERE {
            pairs.insert(i, next[Start as usize] as usize);
        }
        // Anything but what is named here is a character of the destination, or of what the reader is in.
        let to = |from: &Closing| {
            let dest = from[Dest as usize];
            let (angle, double) = (from[Angle as usize], from[Double as usize]);
            [dest, dest, dest, dest, angle, double, from[Single as usize]]
        };
        let mut here = to(&next);
        match byte {
            b'\n' | b'\r' => here = [NOWHERE; 7],
            b'\\' => here = to(&after_next),
            b' ' | b'\t' => {
                here[..2].fill(next[StartSpace as usize]);
                here[2..4].fill(next[DestSpace as usize]);
            }
            b'<' => here[..2].fill(next[Angle as usize]),
            b'>' => here[Angle as usize] = next[Dest as usize],
            b'"' | b'\'' => {
                let title = if *byte == b'"' { Double } else { Single };
                here[StartSpace as usize] = next[title as usize];
                here[DestSpace as usize] = next[title as usize];
                here[title as usize] = next[Dest as usize];
            }
            b'(' => {
                // Past the pair it opens.
                let inner = next[Dest as usize];
                let after = in_dest.get(inner as usize + 1);
                here[..4].fill(after.copied().unwrap_or(NOWHERE));
            }
            b')' => here[..4].fill(u32::try_from(i).unwrap_or(NOWHERE)),
            _ => {}
        }
        in_dest[i] = here[Dest as usize];
        (after_next, next) = (next, here);
    }
    pairs
}

/// The links of a text, `[label](dest)`, found from one look at the whole however many are asked for.
pub struct Links<'t> {
    text: &'t str,
    brackets: Option<HashMap<usize, usize>>,
    parens: Option<HashMap<usize, usize>>,
}

impl<'t> Links<'t> {
    pub const fn of(text: &'t str) -> Self {
        Self {
            text,
            brackets: None,
            parens: None,
        }
    }

    /// The one from the `[` at `from`: its label, what is in its parentheses, and where it ends.
    pub fn at(&mut self, from: usize) -> Option<(&'t str, &'t str, usize)> {
        let text = self.text;
        let pairs = self.brackets.get_or_insert_with(|| brackets(text));
        let close = *pairs.get(&from)?;
        let end = self.close_paren(close + 1)?;
        Some((&text[from + 1..close], &text[close + 2..end], end + 1))
    }

    /// What closes the `(` at `open`, right after a `]`. `None` when there is no `(` either.
    pub fn close_paren(&mut self, open: usize) -> Option<usize> {
        if self.text.as_bytes().get(open) != Some(&b'(') {
            return None;
        }
        let pairs = self.parens.get_or_insert_with(|| parens(self.text));
        pairs.get(&open).copied()
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    /// The `]` that closes the `[` at `open`, on the same line.
    fn close_bracket(text: &str, open: usize) -> Option<usize> {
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

    /// [`parens`] for one: the `)` that closes the `(` at `open`, on the same line: past `<…>`, a quoted title and brackets in pairs.
    fn close_paren(text: &str, open: usize) -> Option<usize> {
        enum In {
            Nothing,
            Angle,
            Quote(u8),
        }
        let bytes = text.as_bytes();
        let (mut i, mut depth) = (open + 1, 1);
        let (mut started, mut after_space) = (false, false);
        let mut inside = In::Nothing;
        loop {
            let byte = *bytes.get(i)?;
            match (byte, &inside) {
                (b'\n' | b'\r', _) => return None,
                (b'\\', _) => i += 1,
                (_, In::Quote(quote)) if byte == *quote => inside = In::Nothing,
                (_, In::Quote(_)) => {}
                (b'>', In::Angle) => inside = In::Nothing,
                (_, In::Angle) => {}
                (b'<', In::Nothing) if !started => inside = In::Angle,
                (b'"' | b'\'', In::Nothing) if after_space => inside = In::Quote(byte),
                (b'(', In::Nothing) => depth += 1,
                (b')', In::Nothing) => {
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
    #[test]
    fn parentheses_are_the_ones_found_one_at_a_time() {
        let parts = [
            "](", "(", ")", "<", ">", "\"", "'", " ", "\t", "\\", "\n", "a", "é",
        ];
        // Every text of five of them, after a `](`.
        for n in 0..parts.len().pow(5) {
            let each = (0..5_u32).map(|at| parts[n / parts.len().pow(at) % parts.len()]);
            let text: String = std::iter::once("](").chain(each).collect();
            let pairs = parens(&text);
            for (at, _) in text.match_indices("](") {
                let found = pairs.get(&(at + 1)).copied();
                assert_eq!(found, close_paren(&text, at + 1), "{text:?}");
            }
        }
    }
}
