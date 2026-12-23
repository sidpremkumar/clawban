//! Takes secrets and terminal codes out of text that came from an agent's terminal or transcript.

use std::collections::BTreeSet;
use std::sync::{Mutex, PoisonError};

use clawban_domain::secrets::Redacted;

const PLACEHOLDER: &str = "[REDACTED]";
/// Anything shorter would take ordinary words out too.
const SHORTEST_SECRET: usize = 8;

type Source = dyn Fn() -> Vec<Redacted<String>> + Send + Sync;

/// Knows the secrets in use, and what the well-known kinds of token look like.
#[derive(Default)]
pub struct Redactor {
    secrets: Mutex<BTreeSet<String>>,
    source: Option<Box<Source>>,
}

impl Redactor {
    /// Also takes out whatever `source` returns at the time of each call, such as the tokens in the settings.
    pub fn with_source(source: impl Fn() -> Vec<Redacted<String>> + Send + Sync + 'static) -> Self {
        Self {
            secrets: Mutex::default(),
            source: Some(Box::new(source)),
        }
    }

    /// Takes `secret` out of everything from now on.
    pub fn register(&self, secret: &str) {
        let secret = secret.trim();
        if secret.chars().count() >= SHORTEST_SECRET {
            self.secrets().insert(secret.to_owned());
        }
    }

    /// `secret` is no longer one.
    pub fn unregister(&self, secret: &str) {
        self.secrets().remove(secret.trim());
    }

    /// `text` with a placeholder for each secret, and without terminal codes.
    pub fn redact(&self, text: &str) -> String {
        let mut text = strip_terminal_codes(text);
        let mut secrets = self.secrets().clone();
        if let Some(source) = &self.source {
            secrets.extend(source().into_iter().map(Redacted::into_exposed));
        }
        let mut secrets: Vec<String> = secrets.into_iter().collect();
        secrets.retain(|secret| secret.chars().count() >= SHORTEST_SECRET);
        // A long one first, or one that is part of it would leave the rest behind.
        secrets.sort_by_key(|secret| std::cmp::Reverse(secret.len()));
        for secret in secrets {
            if text.contains(&secret) {
                text = text.replace(&secret, PLACEHOLDER);
            }
        }
        for rule in [private_key, url_login, aws_secret, token, bearer] {
            text = rewrite(&text, rule);
        }
        text
    }

    fn secrets(&self) -> std::sync::MutexGuard<'_, BTreeSet<String>> {
        self.secrets.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// `text` without colours, cursor movements and window titles, which could split a secret in two.
pub fn strip_terminal_codes(text: &str) -> String {
    rewrite(&rewrite(text, control_sequence), system_command)
}

/// Where a match that starts at a position ends, and what replaces it.
type Found = Option<(usize, String)>;

/// Replaces every match of `rule`, which is asked at each character. Matches don't overlap.
fn rewrite(text: &str, rule: fn(&str, usize) -> Found) -> String {
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    while let Some(next) = text[at..].chars().next() {
        if let Some((end, replacement)) = rule(text, at) {
            out.push_str(&replacement);
            at = end;
        } else {
            out.push(next);
            at += next.len_utf8();
        }
    }
    out
}

/// `ESC [`, parameters, then the letter that says what it does.
fn control_sequence(text: &str, at: usize) -> Found {
    let rest = text[at..].strip_prefix("\x1b[")?;
    let parameters = run(rest, |b| matches!(b, b'0'..=b'?'));
    let between = run(&rest[parameters..], |b| matches!(b, b' '..=b'/'));
    let last = parameters + between;
    matches!(rest.as_bytes().get(last)?, b'@'..=b'~').then(|| (at + 2 + last + 1, String::new()))
}

/// `ESC ]`, text, then a bell or `ESC \`.
fn system_command(text: &str, at: usize) -> Found {
    let rest = text[at..].strip_prefix("\x1b]")?;
    let length = run(rest, |b| !matches!(b, 0x07 | 0x1b));
    let closing = ["\x07", "\x1b\\"]
        .into_iter()
        .find(|closing| rest[length..].starts_with(closing))?;
    Some((at + 2 + length + closing.len(), String::new()))
}

/// A private key in PEM form. One whose end is missing is taken out up to the end of the text.
fn private_key(text: &str, at: usize) -> Found {
    let marker = |rest: &str, word: &str| {
        let kind = rest.strip_prefix("-----")?.strip_prefix(word)?;
        let kind = &kind[run(kind, |b| matches!(b, b'A'..=b'Z' | b'0'..=b'9' | b' '))..];
        let end = rest.len() - kind.len();
        (rest[..end].ends_with("PRIVATE KEY") && kind.starts_with("-----")).then_some(end + 5)
    };
    let rest = &text[at..];
    let start = marker(rest, "BEGIN ")?;
    let end = rest[start..]
        .match_indices("-----END ")
        .find_map(|(end, _)| Some(start + end + marker(&rest[start + end..], "END ")?))
        .unwrap_or(rest.len());
    Some((at + end, "[REDACTED PEM PRIVATE KEY]".to_owned()))
}

/// The name and password in `https://name:password@host`.
fn url_login(text: &str, at: usize) -> Found {
    const SCHEMES: [&str; 9] = [
        "https",
        "http",
        "wss",
        "ws",
        "postgresql",
        "postgres",
        "redis",
        "mysql",
        "ftp",
    ];
    let rest = &text[at..];
    let scheme = SCHEMES.into_iter().find(|scheme| {
        starts_with_any_case(rest, scheme) && rest[scheme.len()..].starts_with("://")
    })?;
    if !starts_word(text, at) {
        return None;
    }
    let login = &rest[scheme.len() + 3..];
    let ends = |c: char| c == '/' || c == '@' || c.is_whitespace();
    let name = login.find(|c| c == ':' || ends(c))?;
    let password = login[name..].strip_prefix(':')?;
    let length = password.find(ends)?;
    if name == 0 || length == 0 || !password[length..].starts_with('@') {
        return None;
    }
    let end = scheme.len() + 3 + name + 1 + length + 1;
    let scheme = &rest[..scheme.len()];
    Some((at + end, format!("{scheme}://{PLACEHOLDER}@")))
}

/// What `aws_secret_access_key` is set to.
fn aws_secret(text: &str, at: usize) -> Found {
    const NAME: &str = "aws_secret_access_key";
    let rest = &text[at..];
    if !starts_with_any_case(rest, NAME) {
        return None;
    }
    let value = rest[NAME.len()..].trim_start();
    let value = value.strip_prefix(['=', ':'])?.trim_start();
    let value = value.strip_prefix(['"', '\'']).unwrap_or(value);
    let start = rest.len() - value.len();
    let length = run(value, |b| {
        b.is_ascii_alphanumeric() || matches!(b, b'/' | b'+' | b'=')
    });
    (length >= 30).then(|| {
        (
            at + start + length,
            format!("{}{PLACEHOLDER}", &rest[..start]),
        )
    })
}

/// How one service's tokens look.
struct Shape {
    starts: &'static [&'static str],
    /// Besides letters and digits.
    also: &'static [u8],
    is_upper_case: bool,
    /// Characters after the start. `Ok` for exactly as many, `Err` for at least as many.
    length: Result<usize, usize>,
}

/// AWS, GitHub, Anthropic and OpenAI, Slack, Google, Linear.
const SHAPES: [Shape; 7] = [
    shape(&["AKIA", "ASIA"], b"", true, Ok(16)),
    shape(
        &["ghp_", "gho_", "ghu_", "ghs_", "ghr_"],
        b"_",
        false,
        Err(20),
    ),
    shape(&["github_pat_"], b"_", false, Err(20)),
    shape(&["sk-"], b"_-", false, Err(20)),
    shape(
        &["xoxb-", "xoxa-", "xoxp-", "xoxr-", "xoxs-"],
        b"-",
        false,
        Err(10),
    ),
    shape(&["AIza"], b"_-", false, Ok(35)),
    shape(&["lin_api_"], b"", false, Err(20)),
];

const fn shape(
    starts: &'static [&'static str],
    also: &'static [u8],
    is_upper_case: bool,
    length: Result<usize, usize>,
) -> Shape {
    Shape {
        starts,
        also,
        is_upper_case,
        length,
    }
}

/// A token of a well-known service.
fn token(text: &str, at: usize) -> Found {
    let rest = &text[at..];
    let end = SHAPES.iter().find_map(|shape| {
        let start = shape
            .starts
            .iter()
            .find(|start| rest.starts_with(**start))?;
        let length = run(&rest[start.len()..], |b| {
            b.is_ascii_digit()
                || b.is_ascii_uppercase()
                || (b.is_ascii_lowercase() && !shape.is_upper_case)
                || shape.also.contains(&b)
        });
        let fits = match shape.length {
            Ok(exactly) => length == exactly,
            Err(least) => length >= least,
        };
        fits.then_some(at + start.len() + length)
    })?;
    starts_word(text, at).then(|| (end, PLACEHOLDER.to_owned()))
}

/// The token of an `Authorization: Bearer` header.
fn bearer(text: &str, at: usize) -> Found {
    let rest = &text[at..];
    if !starts_with_any_case(rest, "bearer") {
        return None;
    }
    let value = rest["bearer".len()..].trim_start();
    let start = rest.len() - value.len();
    let length = run(value, |b| {
        b.is_ascii_alphanumeric() || b"._~+/=-".contains(&b)
    });
    (start > "bearer".len() && length >= 16).then(|| {
        (
            at + start + length,
            format!("{}{PLACEHOLDER}", &rest[..start]),
        )
    })
}

/// How many bytes `text` starts with that are `of` a kind. `of` must be the same for every byte that isn't ASCII.
fn run(text: &str, of: impl Fn(u8) -> bool) -> usize {
    text.bytes().take_while(|byte| of(*byte)).count()
}

fn starts_with_any_case(text: &str, with: &str) -> bool {
    text.get(..with.len())
        .is_some_and(|start| start.eq_ignore_ascii_case(with))
}

/// The character before `at` isn't part of the same word.
fn starts_word(text: &str, at: usize) -> bool {
    let before = text[..at].chars().next_back();
    !before.is_some_and(|c| c.is_alphanumeric() || c == '_')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secrets_keys_logins_and_terminal_codes_go() {
        let redactor = Redactor::default();
        let scoped = "f4e3d2c1b0a9f8e7d6c5b4a39281706f";
        redactor.register(scoped);
        let google = format!("AIza{}-", "SyA1234567890123456789012345678901");
        let sample = format!(
            "\x1b[32mToken:\x1b[0m {scoped}\n\
             AWS=\x1b[31mAKIAIOSFODNN7EXAMPLE\x1b[0m\n\
             GH=ghp_1234567890abcdefghijklmnopQRSTUV\n\
             ANT=sk-ant-api03-abcdefghijklmnopqrstuvwx123456\n\
             URL=https://alice:s3cr3tpass@db.example.com/path\n\
             GOOGLE={google}\n\
             -----BEGIN RSA PRIVATE KEY-----\nbody\n-----END RSA PRIVATE KEY-----\nend"
        );
        assert_eq!(
            redactor.redact(&sample),
            "Token: [REDACTED]\nAWS=[REDACTED]\nGH=[REDACTED]\nANT=[REDACTED]\n\
             URL=https://[REDACTED]@db.example.com/path\nGOOGLE=[REDACTED]\n\
             [REDACTED PEM PRIVATE KEY]\nend"
        );
        redactor.unregister(scoped);
        assert_eq!(redactor.redact(scoped), scoped);
    }

    #[test]
    fn what_only_looks_like_a_secret_stays() {
        let redactor = Redactor::default();
        redactor.register("short");
        for text in [
            "a short word",
            "task-force and risk-abcdefghijklmnopqrstuvwxyz",
            "AKIAIOSFODNN7EXAMPLE1",
            "xAKIAIOSFODNN7EXAMPLE",
            "https://example.com:443/a@b",
            "https://user@example.com",
            "bearer of news",
            "-----BEGIN CERTIFICATE-----\nabc\n-----END CERTIFICATE-----",
            "é \u{1F99E} ghp_short",
        ] {
            assert_eq!(redactor.redact(text), text);
        }
    }

    #[test]
    fn the_name_of_a_value_stays() {
        let redactor = Redactor::default();
        let secret = "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY";
        assert_eq!(
            redactor.redact(&format!("AWS_SECRET_ACCESS_KEY = \"{secret}\"")),
            "AWS_SECRET_ACCESS_KEY = \"[REDACTED]\""
        );
        assert_eq!(
            redactor.redact("authorization: Bearer abcdefghijklmnop.1"),
            "authorization: Bearer [REDACTED]"
        );
        assert_eq!(
            redactor.redact("a \x1b]0;title\x07b\x1b]8;;x\x1b\\c -----BEGIN PRIVATE KEY-----\nabc"),
            "a bc [REDACTED PEM PRIVATE KEY]"
        );
    }

    #[test]
    fn a_source_is_asked_every_time() {
        let redactor = Redactor::with_source(|| {
            vec![
                Redacted::new("lin-secret-1".into()),
                Redacted::new("lin-secret-1-long".into()),
            ]
        });
        assert_eq!(redactor.redact("x lin-secret-1-long y"), "x [REDACTED] y");
    }

    proptest::proptest! {
        #[test]
        fn any_text_is_fine(text in "(\\PC|\x1b|\\[|-----BEGIN |PRIVATE KEY|://|@|:|bearer ){0,40}") {
            Redactor::default().redact(&text);
        }
    }
}
