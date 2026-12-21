//! How well a typed query matches a text.

/// The lowest [`score`] that is a strong match: every tier but the scattered one.
pub const STRONG: i64 = 500;

/// A query, prepared once to score many texts.
#[derive(Clone, Debug)]
pub struct Query {
    text: String,
    words: Vec<String>,
}

impl Query {
    /// `None` for a blank query.
    pub fn new(raw: &str) -> Option<Self> {
        let text = normalize(raw);
        let words = text.split_whitespace().map(str::to_owned).collect();
        (!text.is_empty()).then_some(Self { text, words })
    }

    /// How many words it has.
    pub fn word_count(&self) -> usize {
        self.words.len()
    }

    /// The query as it is compared: lowercase, without accents.
    pub fn as_str(&self) -> &str {
        &self.text
    }

    /// How well it matches `text`, higher is better; `None` when it doesn't. Best first: exact, prefix, found at a word
    /// start, found elsewhere, every word found, then its letters scattered in order.
    pub fn score(&self, text: &str) -> Option<i64> {
        let text = normalize(text);
        if text.is_empty() {
            return None;
        }
        if text == self.text {
            return Some(1000);
        }
        let penalty = (length(&text) - length(&self.text)).min(50);
        if text.starts_with(&self.text) {
            return Some(900 - penalty);
        }
        if let Some(at) = text.find(&self.text) {
            return Some(if is_word_start(&text, at) { 800 } else { 700 } - penalty);
        }
        if self.words.len() > 1 && self.words.iter().all(|w| text.contains(w)) {
            let at_start = |w: &&String| {
                text.match_indices(w.as_str())
                    .any(|(at, _)| is_word_start(&text, at))
            };
            let hits = self.words.iter().filter(at_start).count();
            return Some(600 + 10 * to_i64(hits) - penalty);
        }
        self.scattered(&text)
    }

    /// Every letter appears in order. Word starts and runs count for it, gaps against. Always below [`STRONG`].
    fn scattered(&self, text: &str) -> Option<i64> {
        let mut wanted = self.text.chars().filter(|c| !c.is_whitespace()).peekable();
        let (mut bonus, mut first, mut last, mut before) = (0, None, None, None::<char>);
        for (i, ch) in text.chars().enumerate() {
            if wanted.next_if_eq(&ch).is_some() {
                first = first.or(Some(i));
                if before.is_none_or(|b| !b.is_alphanumeric()) {
                    bonus += 8;
                }
                bonus += match last {
                    Some(last) if last + 1 == i => 5,
                    Some(last) => -to_i64(i - last - 1).min(10),
                    None => 0,
                };
                last = Some(i);
            }
            before = Some(ch);
        }
        let first = first.filter(|_| wanted.peek().is_none())?;
        Some((300 + bonus - to_i64(first).min(20)).clamp(1, 499))
    }
}

/// [`Query::score`] for a query used once.
pub fn score(query: &str, text: &str) -> Option<i64> {
    Query::new(query)?.score(text)
}

fn to_i64(n: usize) -> i64 {
    i64::try_from(n).unwrap_or(i64::MAX)
}

fn length(text: &str) -> i64 {
    to_i64(text.chars().count())
}

fn is_word_start(text: &str, at: usize) -> bool {
    !text[..at].ends_with(char::is_alphanumeric)
}

/// Trimmed, lowercase, and without the accents of Latin letters.
pub(super) fn normalize(text: &str) -> String {
    let is_mark = |c: &char| ('\u{300}'..='\u{36F}').contains(c);
    text.trim()
        .chars()
        .flat_map(char::to_lowercase)
        .filter(|c| !is_mark(c))
        .map(without_accent)
        .collect()
}

const fn without_accent(c: char) -> char {
    match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' => 'a',
        'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => 'c',
        'ď' => 'd',
        'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => 'e',
        'ĝ' | 'ğ' | 'ġ' | 'ģ' => 'g',
        'ĥ' => 'h',
        'ì' | 'í' | 'î' | 'ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' => 'i',
        'ĵ' => 'j',
        'ķ' => 'k',
        'ĺ' | 'ļ' | 'ľ' => 'l',
        'ñ' | 'ń' | 'ņ' | 'ň' => 'n',
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ō' | 'ŏ' | 'ő' => 'o',
        'ŕ' | 'ŗ' | 'ř' => 'r',
        'ś' | 'ŝ' | 'ş' | 'š' | 'ș' => 's',
        'ţ' | 'ť' | 'ț' => 't',
        'ù' | 'ú' | 'û' | 'ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => 'u',
        'ŵ' => 'w',
        'ý' | 'ÿ' | 'ŷ' => 'y',
        'ź' | 'ż' | 'ž' => 'z',
        other => other,
    }
}
