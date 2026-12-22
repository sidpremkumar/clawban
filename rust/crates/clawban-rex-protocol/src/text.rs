//! Cutting text by the characters a reader sees (grapheme clusters), as the Swift hook does: a family emoji or a letter
//! with its accents counts once and is never cut in two. Covers the scripts and emoji agents write in, not all of
//! Unicode's rules, which would take a table larger than the rest of the hook.

/// The first `most` characters of `text`.
pub fn first_characters(text: &str, most: usize) -> &str {
    // Every character takes at least a byte.
    if text.len() <= most {
        return text;
    }
    let mut count = 0;
    let mut cluster = Cluster::default();
    for (at, c) in text.char_indices() {
        if cluster.breaks_before(c) {
            if count == most {
                return &text[..at];
            }
            count += 1;
        }
        cluster.push(c);
    }
    text
}

/// What the rules need to know about the character so far.
#[derive(Default)]
struct Cluster {
    last: Option<char>,
    /// It is an emoji with nothing but accents and joiners after it.
    is_emoji: bool,
    /// It ends in an odd number of flag letters.
    is_half_flag: bool,
    /// It is an Indian consonant with a joining sign, so the next consonant belongs to it.
    joins_consonant: bool,
}

impl Cluster {
    fn breaks_before(&self, next: char) -> bool {
        let Some(last) = self.last else {
            return true;
        };
        if last == '\r' && next == '\n' {
            return false;
        }
        if last.is_control() || next.is_control() {
            return true;
        }
        let joins = extends(next)
            || is_spacing_mark(next)
            || joins_hangul(last, next)
            || (last == JOINER && self.is_emoji && is_emoji(next))
            || (self.is_half_flag && is_flag_letter(next))
            || (self.joins_consonant && is_indic_consonant(next));
        !joins
    }

    fn push(&mut self, c: char) {
        let continues = !self.breaks_before(c);
        if !(continues && extends(c)) {
            self.is_emoji = is_emoji(c);
            self.joins_consonant = false;
        } else if is_indic_joiner(c) {
            self.joins_consonant = self
                .last
                .is_some_and(|last| is_indic_consonant(last) || extends(last));
        }
        self.is_half_flag = is_flag_letter(c) && !(continues && self.is_half_flag);
        self.last = Some(c);
    }
}

const JOINER: char = '\u{200D}';

/// Accents, variation selectors, joiners and skin tones: they belong to what they follow.
fn extends(c: char) -> bool {
    if c.is_ascii() {
        return false;
    }
    if matches!(c, '\u{200C}' | JOINER | '\u{FE00}'..='\u{FE0F}' | '\u{1F3FB}'..='\u{1F3FF}'
        | '\u{E0020}'..='\u{E007F}' | '\u{E0100}'..='\u{E01EF}')
    {
        return true;
    }
    // The standard library knows the rest but shows it only here: such a character is escaped when it starts a text
    // and left alone after another one.
    let is_escaped = |mut text: std::str::EscapeDebug<'_>| text.any(|c| c == '\\');
    let mut buffer = [b'a'; 5];
    let after_a = 1 + c.encode_utf8(&mut buffer[1..]).len();
    let after_a = std::str::from_utf8(&buffer[..after_a]).unwrap_or_default();
    is_escaped(after_a[1..].escape_debug()) && !is_escaped(after_a.escape_debug())
}

fn is_flag_letter(c: char) -> bool {
    matches!(c, '\u{1F1E6}'..='\u{1F1FF}')
}

fn is_emoji(c: char) -> bool {
    matches!(c, '\u{A9}' | '\u{AE}' | '\u{203C}' | '\u{2049}' | '\u{2122}' | '\u{2139}' | '\u{2194}'..='\u{21AA}'
        | '\u{231A}'..='\u{23FF}' | '\u{24C2}' | '\u{25AA}'..='\u{27BF}' | '\u{2934}' | '\u{2935}'
        | '\u{2B05}'..='\u{2B55}' | '\u{3030}' | '\u{303D}' | '\u{3297}' | '\u{3299}' | '\u{1F000}'..='\u{1FAFF}')
        && !is_flag_letter(c)
}

/// A Korean syllable written as its letters: lead, vowel, tail.
fn joins_hangul(last: char, next: char) -> bool {
    let is_lead = |c| matches!(c, '\u{1100}'..='\u{115F}' | '\u{A960}'..='\u{A97C}');
    let is_vowel = |c| matches!(c, '\u{1160}'..='\u{11A7}' | '\u{D7B0}'..='\u{D7C6}');
    let is_tail = |c| matches!(c, '\u{11A8}'..='\u{11FF}' | '\u{D7CB}'..='\u{D7FB}');
    let is_syllable = |c| matches!(c, '\u{AC00}'..='\u{D7A3}');
    // Every 28th syllable has no tail yet.
    let is_open = |c| is_syllable(c) && (u32::from(c) - 0xAC00).is_multiple_of(28);
    (is_lead(last) && (is_lead(next) || is_vowel(next) || is_syllable(next)))
        || ((is_vowel(last) || is_open(last)) && (is_vowel(next) || is_tail(next)))
        || ((is_tail(last) || is_syllable(last)) && is_tail(next))
}

/// Where `c` is in its block, for the Indian scripts that share one layout and join consonants.
fn indic_offset(c: char) -> Option<u32> {
    let code = u32::from(c);
    matches!(
        code & !0x7F,
        0x0900 | 0x0980 | 0x0A80 | 0x0B00 | 0x0C00 | 0x0D00
    )
    .then_some(code & 0x7F)
}

fn is_indic_consonant(c: char) -> bool {
    indic_offset(c).is_some_and(|at| matches!(at, 0x15..=0x39 | 0x58..=0x5F))
}

fn is_indic_joiner(c: char) -> bool {
    indic_offset(c) == Some(0x4D)
}

/// Vowel signs that take up space of their own.
fn is_spacing_mark(c: char) -> bool {
    let code = u32::from(c);
    if code < 0x0900 {
        return false;
    }
    SPACING_MARKS
        .binary_search_by(|(first, last)| {
            if *last < code {
                std::cmp::Ordering::Less
            } else if *first > code {
                std::cmp::Ordering::Greater
            } else {
                std::cmp::Ordering::Equal
            }
        })
        .is_ok()
}

#[rustfmt::skip]
const SPACING_MARKS: &[(u32, u32)] = &[
    (0x0903, 0x0903), (0x093B, 0x093B), (0x093E, 0x094F), (0x0982, 0x0983), (0x09BE, 0x09CC),
    (0x09D7, 0x09D7), (0x0A03, 0x0A03), (0x0A3E, 0x0A40), (0x0A83, 0x0A83), (0x0ABE, 0x0ACC),
    (0x0B02, 0x0B03), (0x0B3E, 0x0B57), (0x0BBE, 0x0BCC), (0x0BD7, 0x0BD7), (0x0C01, 0x0C03),
    (0x0C41, 0x0C44), (0x0C82, 0x0C83), (0x0CBE, 0x0CD6), (0x0CF3, 0x0D03), (0x0D3E, 0x0D4C),
    (0x0D57, 0x0D57), (0x0D82, 0x0D83), (0x0DCF, 0x0DDF), (0x0DF2, 0x0DF3), (0x0E33, 0x0E33),
    (0x0EB3, 0x0EB3), (0x0F3E, 0x0F3F), (0x0F7F, 0x0F7F), (0x1031, 0x1031), (0x103B, 0x103C),
    (0x1056, 0x1057), (0x1084, 0x1084), (0x1715, 0x1715), (0x1734, 0x1734), (0x17B6, 0x17C8),
    (0x1923, 0x1938), (0x1A19, 0x1A1A), (0x1A55, 0x1A57), (0x1A6D, 0x1A72), (0x1B04, 0x1B04),
    (0x1B35, 0x1B44), (0x1B82, 0x1B82), (0x1BA1, 0x1BAA), (0x1BE7, 0x1BF3), (0x1C24, 0x1C35),
    (0x1CE1, 0x1CE1), (0x1CF7, 0x1CF7), (0x302E, 0x302F), (0xA823, 0xA827), (0xA880, 0xA881),
    (0xA8B4, 0xA8C3), (0xA952, 0xA953), (0xA983, 0xA983), (0xA9B4, 0xA9C0), (0xAA2F, 0xAA34),
    (0xAA4D, 0xAA4D), (0xAAEB, 0xAAEF), (0xAAF5, 0xAAF5), (0xABE3, 0xABEA), (0xABEC, 0xABEC),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_reader_sees_as_one_character_counts_once() {
        for one in [
            "a",
            "é",
            "e\u{301}",
            "\r\n",
            "👍🏽",
            "👨‍👩‍👧",
            "🇫🇷",
            "1\u{FE0F}\u{20E3}",
            "\u{1112}\u{1161}\u{11AB}",
            "한",
            "क्षि",
            "กำ",
            "❤️‍🔥",
            "ก็",
        ] {
            let many = one.repeat(410);
            assert_eq!(first_characters(&many, 400), one.repeat(400), "{one:?}");
        }
        assert_eq!(first_characters("ab\ncd", 3), "ab\n");
        assert_eq!(first_characters("👍👍👍", 2), "👍👍");
        assert_eq!(first_characters("한국어", 2), "한국");
        assert_eq!(first_characters("कख", 1), "क");
        assert_eq!(first_characters("\n\u{301}x", 1), "\n");
        assert_eq!(first_characters("short", 400), "short");
    }
}
