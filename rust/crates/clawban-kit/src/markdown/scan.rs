//! Finding where a mark in inline markdown ends. Positions are bytes; every mark is ASCII.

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
