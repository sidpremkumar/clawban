//! A pull request named in a message: its state after the link, and its title in place of a bare number.

use crate::markdown::PullRequestUrl;

/// The longest a title gets as the words of a link. Its tooltip has all of it.
const TITLE_LIMIT: usize = 36;

/// The pull requests some markdown names, each once, in order.
pub fn pull_request_urls(markdown: &str) -> Vec<String> {
    const START: &str = "https://github.com/";
    let mut urls: Vec<String> = Vec::new();
    for (at, _) in markdown.match_indices(START) {
        let rest = &markdown[at..];
        let end = rest.find(|c: char| c.is_whitespace() || "<>()[]".contains(c));
        let whole = &rest[..end.unwrap_or(rest.len())];
        let Some((repository, number)) = whole.split_once("/pull/") else {
            continue;
        };
        let digits = number.bytes().take_while(u8::is_ascii_digit).count();
        let url = &whole[..repository.len() + "/pull/".len() + digits];
        if digits > 0 && repository.len() > START.len() && urls.iter().all(|each| each != url) {
            urls.push(url.to_owned());
        }
    }
    urls
}

/// The start of a title, cut at a word when it is long.
pub fn short_title(title: &str) -> String {
    let title = title.trim();
    let Some((limit, _)) = title.char_indices().nth(TITLE_LIMIT) else {
        return title.to_owned();
    };
    let start = &title[..limit];
    let word = start.rfind(' ').map(|at| &start[..at]);
    let kept = word
        .filter(|word| word.chars().count() >= TITLE_LIMIT / 2)
        .unwrap_or(start);
    format!("{}…", kept.trim())
}

/// Whether a link's words only name the pull request (`#12`, `repo#12`, its address), so that a title can stand in
/// for them. Words someone chose ("the fix") stay.
pub fn is_bare_reference(words: &str) -> bool {
    let is_name = |c: char| c.is_alphanumeric() || matches!(c, '_' | '.' | '/' | '-');
    words.starts_with("https://")
        || words.rsplit_once('#').is_some_and(|(repository, number)| {
            !number.is_empty()
                && number.bytes().all(|b| b.is_ascii_digit())
                && repository.chars().all(is_name)
        })
}

/// What is said of a pull request under the pointer: "acme/shop#12 · Merged · Its title".
pub(super) fn help(url: &PullRequestUrl, state: &str, title: Option<&str>) -> String {
    let name = format!("{}#{} · {state}", url.repository(), url.number);
    match title {
        Some(title) => format!("{name} · {title}"),
        None => name,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_each_pull_request_once_in_order() {
        let text = "See [#12](https://github.com/o/r/pull/12) and https://github.com/o/r/pull/34, again \
                    https://github.com/o/r/pull/12.";
        let expected = [
            "https://github.com/o/r/pull/12",
            "https://github.com/o/r/pull/34",
        ];
        assert_eq!(pull_request_urls(text), expected);
    }

    #[test]
    fn ignores_other_links() {
        let text = "https://github.com/o/r/issues/5 and https://linear.app/x/issue/ABC-1";
        assert!(pull_request_urls(text).is_empty());
    }

    #[test]
    fn a_short_title_stays() {
        assert_eq!(short_title("Fix the login bug"), "Fix the login bug");
    }

    #[test]
    fn a_long_title_is_cut_at_a_word() {
        let title = "Batch GraphQL PR discovery for Rex worktrees and more";
        assert_eq!(short_title(title), "Batch GraphQL PR discovery for Rex…");
    }

    #[test]
    fn a_title_without_words_is_cut_anyway() {
        assert_eq!(
            short_title(&"x".repeat(80)),
            format!("{}…", "x".repeat(TITLE_LIMIT))
        );
    }

    #[test]
    fn bare_references_can_be_replaced() {
        for text in [
            "#27269",
            "repo#12",
            "owner/repo#12",
            "https://github.com/o/r/pull/1",
        ] {
            assert!(is_bare_reference(text), "{text}");
        }
    }

    #[test]
    fn words_someone_wrote_stay() {
        for text in ["the fix", "PR #12", "see #12"] {
            assert!(!is_bare_reference(text), "{text}");
        }
    }
}
