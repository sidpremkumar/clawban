//! The user's own review commands: shell text with placeholders for the pull request's values.
//!
//! The values go to the shell as environment variables, and each placeholder becomes a quoted reference to one.

use crate::pr::ids::PrId;

/// The pull request a command is for. Branches and title are empty until its details were read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Context {
    pub pr: PrId,
    pub head: String,
    pub base: String,
    pub title: String,
}

/// Before each variable's name, so a login profile's own `REPO` can't replace one.
const PREFIX: &str = "CLAWBAN_";

/// One value a command can mention.
struct Placeholder {
    /// `url` for `{url}`.
    brace: &'static str,
    /// The variable that holds its value. Without [`PREFIX`] it is the other spelling: `$PR_URL` or `${PR_URL}`.
    variable: &'static str,
    value: fn(&Context) -> String,
}

const PLACEHOLDERS: [Placeholder; 8] = [
    Placeholder {
        brace: "url",
        variable: "CLAWBAN_PR_URL",
        value: |c| c.pr.url(),
    },
    Placeholder {
        brace: "number",
        variable: "CLAWBAN_PR_NUMBER",
        value: |c| c.pr.number.to_string(),
    },
    Placeholder {
        brace: "repo",
        variable: "CLAWBAN_REPO",
        value: |c| c.pr.repo.to_string(),
    },
    Placeholder {
        brace: "owner",
        variable: "CLAWBAN_OWNER",
        value: |c| c.pr.repo.owner().to_owned(),
    },
    Placeholder {
        brace: "name",
        variable: "CLAWBAN_REPO_NAME",
        value: |c| c.pr.repo.name().to_owned(),
    },
    Placeholder {
        brace: "head",
        variable: "CLAWBAN_HEAD_BRANCH",
        value: |c| c.head.clone(),
    },
    Placeholder {
        brace: "base",
        variable: "CLAWBAN_BASE_BRANCH",
        value: |c| c.base.clone(),
    },
    Placeholder {
        brace: "title",
        variable: "CLAWBAN_PR_TITLE",
        value: |c| c.title.clone(),
    },
];

impl Placeholder {
    /// The length of this placeholder at the start of `text`, in any of its spellings. A bare `$NAME` counts only when
    /// the next character can't continue the name, so `$REPOSITORY` isn't `$REPO`.
    fn length_in(&self, text: &str) -> Option<usize> {
        let closed =
            |inside: &str, name: &str| inside.strip_prefix(name)?.strip_prefix('}').map(str::len);
        let after = if let Some(inside) = text.strip_prefix('{') {
            closed(inside, self.brace)?
        } else {
            let name = self.variable.strip_prefix(PREFIX)?;
            let rest = text.strip_prefix('$')?;
            if let Some(inside) = rest.strip_prefix('{') {
                closed(inside, name)?
            } else {
                let after = rest.strip_prefix(name)?;
                if after.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_') {
                    return None;
                }
                after.len()
            }
        };
        Some(text.len() - after)
    }
}

/// A command ready for the shell. Only [`expand`] makes one, so its text never holds a pull request's values.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShellCommand {
    text: String,
    variables: Vec<(&'static str, String)>,
}

impl ShellCommand {
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The variables the text refers to. Whatever runs it has to set them all.
    pub fn variables(&self) -> &[(&'static str, String)] {
        &self.variables
    }
}

/// `template` with each placeholder (`{url}`, `$PR_URL` or `${PR_URL}`) as a reference to the variable that holds its
/// value, and those variables. The reference suits the quotes around it: `"${X}"` outside quotes, `${X}` inside `"…"`,
/// and `'"${X}"'` inside `'…'`.
pub fn expand(template: &str, context: &Context) -> ShellCommand {
    let text = fill(template, |placeholder, quote| {
        let variable = placeholder.variable;
        match quote {
            Quote::None => format!("\"${{{variable}}}\""),
            Quote::Double => format!("${{{variable}}}"),
            Quote::Single => format!("'\"${{{variable}}}\"'"),
        }
    });
    let variables = PLACEHOLDERS
        .iter()
        .map(|p| (p.variable, one_line(&(p.value)(context))))
        .collect();
    ShellCommand { text, variables }
}

/// `template` with the values written in, for showing to the user. Never run it: [`expand`] is for that.
pub fn preview(template: &str, context: &Context) -> String {
    fill(template, |placeholder, _| {
        quoted(&(placeholder.value)(context))
    })
}

/// The quotes the shell is inside of.
#[derive(Clone, Copy)]
enum Quote {
    None,
    Single,
    Double,
}

/// `template` with each placeholder replaced, in one pass: what is put in isn't read again.
fn fill(template: &str, replacement: impl Fn(&Placeholder, Quote) -> String) -> String {
    let mut out = String::with_capacity(template.len());
    let mut quote = Quote::None;
    let mut rest = template;
    while let Some(c) = rest.chars().next() {
        let found = PLACEHOLDERS
            .iter()
            .find_map(|p| Some((p, p.length_in(rest)?)));
        if let Some((placeholder, length)) = found {
            out.push_str(&replacement(placeholder, quote));
            rest = &rest[length..];
            continue;
        }
        out.push(c);
        rest = &rest[c.len_utf8()..];
        quote = match (quote, c) {
            (Quote::None, '\'') => Quote::Single,
            (Quote::None, '"') => Quote::Double,
            (Quote::Single, '\'') | (Quote::Double, '"') => Quote::None,
            (Quote::None | Quote::Double, '\\') => {
                // It keeps the next character as typed, such as a quote or `$`.
                if let Some(next) = rest.chars().next() {
                    out.push(next);
                    rest = &rest[next.len_utf8()..];
                }
                quote
            }
            _ => quote,
        };
    }
    out
}

/// `value` on one line: NULs dropped, since no variable can hold one, and line breaks made spaces.
fn one_line(value: &str) -> String {
    value.replace('\0', "").replace(['\n', '\r'], " ")
}

/// `value` as one single-quoted word on one line.
fn quoted(value: &str) -> String {
    format!("'{}'", one_line(value).replace('\'', "'\\''"))
}
